//! Unit tests for [`SaveService`].

use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::{App, AppContext as _, Context, Entity, FocusHandle, Focusable, IntoElement, Render, SharedString, Task, TestAppContext, Window, div};
use rustide_commands::{Command, CommandId};
use rustide_workspace::HostLaunchOptions;
use serde_json::{Value, json};

use crate::{
    DockSide, DockingService, DocumentEntry, DocumentView, DocumentWell, SelectedItems, SolutionService, ToolWindowEntry, ToolWindowId, ToolWindowSaving,
    register_docking_commands, register_shell_commands, register_tool_window, save_service::SaveService, tool_window, tool_window_in_use::ToolWindowInUse,
};

/// The tool window whose items can be saved.
const FILES: ToolWindowId = ToolWindowId::new("files");

/// A document, or the content of a tool window: what a test changes and notifies about.
struct FakeView {
    /// The document's file.
    path: PathBuf,
    /// Whether the document has unsaved changes.
    is_dirty: bool,
    /// Its focus handle.
    focus_handle: FocusHandle,
}

impl Focusable for FakeView {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for FakeView {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        div()
    }
}

impl DocumentView for FakeView {
    fn path(&self) -> &Path {
        &self.path
    }

    fn title(&self) -> SharedString {
        self.path.to_string_lossy().into_owned().into()
    }

    fn is_dirty(&self) -> bool {
        self.is_dirty
    }

    fn save(&mut self, _context: &mut Context<'_, Self>) -> Task<Result<(), String>> {
        Task::ready(Ok(()))
    }

    fn state(&self, _app: &App) -> Value {
        json!({})
    }
}

/// The shell with one open document, [`FILES`], and a count of what the save service told its observers.
struct Shell {
    /// The open document.
    document: Entity<FakeView>,
    /// The tool window's content.
    files: Entity<FakeView>,
    /// What is selected in the tool window; saving it saves the open document.
    selected: Rc<RefCell<SelectedItems>>,
    /// Whether what is selected can be saved at all.
    is_savable: Rc<Cell<bool>>,
    /// How often the save service notified.
    notifications: Rc<Cell<usize>>,
}

/// Sets up a [`Shell`] with nothing selected.
fn shell(context: &TestAppContext) -> Option<Shell> {
    let selected = Rc::new(RefCell::new(SelectedItems::Nothing));
    let is_savable = Rc::new(Cell::new(true));
    let notifications = Rc::new(Cell::new(0));
    let (reader, checker, counter) = (Rc::clone(&selected), Rc::clone(&is_savable), Rc::clone(&notifications));
    context.update(|app| {
        let solution = app.new(|_| SolutionService::new(HostLaunchOptions::from_environment()));
        let documents = app.new(|_| DocumentWell::new());
        let docking = app.new(|_| DockingService::new(0.25));
        register_shell_commands(app, &solution, &documents).ok()?;
        register_docking_commands(app, &docking).ok()?;
        let [document, files] = ["Order.cs", "files"]
            .map(|name| app.new(|view_context| FakeView { path: PathBuf::from(name), is_dirty: false, focus_handle: view_context.focus_handle() }));
        let covering = Rc::clone(&reader);
        let saving = ToolWindowSaving {
            selected_items: Rc::new(move |_| reader.borrow().clone()),
            saves_file: Rc::new(move |path, _| *covering.borrow() != SelectedItems::Nothing && path == Path::new("Order.cs")),
        };
        let registered =
            tool_window(ToolWindowEntry::new("Files", &files, app), DockSide::Right).with_saving(saving).with_savable_check(Rc::new(move |_| checker.get()));
        register_tool_window(app, &docking, FILES, registered, Command::new(CommandId::new("test.show-files"), "Files")).ok()?;
        let entry = DocumentEntry::new(&document, app);
        documents.update(app, |well, well_context| well.open(entry, well_context));
        let service = SaveService::global(app)?;
        app.observe(&service, move |_, _| counter.set(counter.get() + 1)).detach();
        Some(Shell { document, files, selected, is_savable, notifications })
    })
}

/// Returns the label of Save Selected Items and whether it is enabled.
fn save_state(context: &TestAppContext) -> Option<(String, bool)> {
    context.read(|app| SaveService::global(app).map(|service| (service.read(app).label(app).to_string(), service.read(app).can_save(app))))
}

/// Covers FILECMD-037: the toolbar is drawn again when what it shows changes, and not for an edit that changes nothing in it.
#[test]
fn refresh_when_documents_and_the_selection_change_should_notify_only_when_the_toolbar_would_look_different() {
    // Arrange
    let context = TestAppContext::single();
    let shell = shell(&context).expect("the shell can be set up");
    let notify = |view: &Entity<FakeView>, is_dirty: bool| {
        context.update(|app| {
            view.update(app, |changed, view_context| {
                changed.is_dirty = is_dirty;
                view_context.notify();
            });
        });
        shell.notifications.replace(0)
    };
    let at_first = shell.notifications.replace(0);

    // Act
    let after_edits = [notify(&shell.document, true), notify(&shell.document, true)];
    context.update(|app| ToolWindowInUse::enter(app, FILES));
    let after_entering = shell.notifications.replace(0);
    let after_same_selection = notify(&shell.files, false);
    shell.selected.replace(SelectedItems::One { name: "Order.cs".into() });
    let after_selecting = notify(&shell.files, false);
    let after_saving = notify(&shell.document, false);
    context.update(ToolWindowInUse::leave);
    let after_leaving = shell.notifications.replace(0);

    // Assert
    assert_eq!(at_first, 1, "the document was opened after the service was created");
    assert_eq!(after_edits, [0, 0], "the active document can be saved, changed or not");
    assert_eq!([after_entering, after_same_selection], [1, 0]);
    assert_eq!(after_selecting, 1, "its name and whether it can be saved");
    assert_eq!(after_saving, 1, "nothing is left to save in the tool window");
    assert_eq!(after_leaving, 1, "the active document can be saved although it is unchanged");
}

/// Covers FILECMD-025: an item without changes is named, disabled or not, but one that can never be saved, such as a
/// folder, is not.
#[test]
fn label_when_the_selected_item_can_never_be_saved_should_name_nothing() {
    // Arrange
    let context = TestAppContext::single();
    let shell = shell(&context).expect("the shell can be set up");
    shell.selected.replace(SelectedItems::One { name: "docs".into() });
    context.update(|app| ToolWindowInUse::enter(app, FILES));

    // Act
    let without_changes = save_state(&context);
    shell.is_savable.set(false);
    let never_saved = save_state(&context);

    // Assert
    assert_eq!(without_changes, Some(("Save docs".to_owned(), false)));
    assert_eq!(never_saved, Some(("Save Selected Items".to_owned(), false)));
}
