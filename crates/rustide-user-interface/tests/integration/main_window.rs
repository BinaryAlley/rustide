//! Integration tests for [`MainWindow`] with a docked tool window, drawn in a headless window, for the save prompt it
//! shows in a dialog window, and for the keys and mouse buttons that navigate backward and forward.

use std::{env, fs, path::PathBuf, rc::Rc};

use gpui::{
    AnyWindowHandle, App, AppContext as _, Context, Entity, FocusHandle, Focusable, IntoElement, Modifiers, MouseButton, NavigationDirection,
    ParentElement as _, Render, Styled as _, TestAppContext, VisualTestContext, Window, div, point, px,
};
use rustide_commands::{Command, CommandArguments, CommandId};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, CLOSE_DOCUMENT, CommandDispatcher, DockSide, DockingService, DocumentEditorFactory, DocumentEntry, DocumentWell, MainWindow, OPEN_FILE,
    SolutionService, StateRegistry, StatusMessage, ToolWindowEntry, ToolWindowId, ToolbarButton, install_key_bindings, main_menus, register_docking_commands,
    register_document_editor, register_shell_commands, register_tool_window, tool_window as tool_window_registration, toolbar_separator,
};
use rustide_workspace::HostLaunchOptions;
use serde_json::{Value, json};

use crate::fake_document_view::FakeDocumentView;

/// The test tool window's identifier.
const TOOLS: ToolWindowId = ToolWindowId::new("tools");

/// A tool window whose content is one toolbar.
struct ToolbarWindow {
    /// Its focus handle.
    focus_handle: FocusHandle,
}

impl Focusable for ToolbarWindow {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for ToolbarWindow {
    fn render(&mut self, _window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_row()
            .child(ToolbarButton::new(CommandId::new("test.plain"), "collapse-all", "Plain"))
            .child(toolbar_separator(context))
            .child(ToolbarButton::new(CommandId::new("test.checked"), "file-nesting", "Checked").with_drop_down().checked(true))
    }
}

/// Opens an empty solution in a service whose language host cannot start, and waits for it to load.
fn loaded_service(context: &mut TestAppContext, path: PathBuf) -> Entity<SolutionService> {
    let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
    let service = context.update(|app| app.new(|_| SolutionService::new(options)));
    let (signal, done) = async_channel::bounded::<()>(1);
    let subscription = context.update(|app| {
        app.observe(&service, move |service, app| {
            if service.read(app).session().is_some() && !service.read(app).is_loading() {
                signal.close();
            }
        })
    });
    service.update(context, |service, service_context| service.open(path, service_context));
    context.executor().allow_parking();
    let outcome = context.foreground_executor().block_test(done.recv());
    assert!(matches!(outcome, Err(async_channel::RecvError)), "the signal is only ever closed");
    drop(subscription);
    service
}

#[test]
fn render_when_a_tool_window_is_docked_should_draw_its_frame_and_run_its_buttons() {
    // Arrange
    let mut context = TestAppContext::single();
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Sample.slnx");
    fs::write(&path, "<Solution />").expect("the solution file can be written");
    let solution = loaded_service(&mut context, path);
    context
        .update(|app| {
            let documents = app.new(|_| DocumentWell::new());
            register_shell_commands(app, &solution, &documents)?;
            CommandDispatcher::register(app, Command::new(CommandId::new("test.plain"), "Plain").not_implemented(), None)?;
            CommandDispatcher::register(app, Command::new(CommandId::new("test.checked"), "Checked").not_implemented(), None)
        })
        .expect("the ids are new");
    let tool_window = context.update(|app| app.new(|view_context| ToolbarWindow { focus_handle: view_context.focus_handle() }));
    let entry = context.update(|app| ToolWindowEntry::new("Tools", &tool_window, app));
    let metrics = Theme::dark().metrics;
    let docking = context.update(|app| app.new(|_| DockingService::new(metrics.side_pane_width_fraction)));
    context
        .update(|app| {
            register_docking_commands(app, &docking)?;
            let show = Command::new(CommandId::new("test.show-tools"), "Tools");
            register_tool_window(app, &docking, TOOLS, tool_window_registration(entry.clone(), DockSide::Right), show)
        })
        .expect("the ids are new");
    let (_main_window, window) = context.add_window_view(|window, window_context| {
        MainWindow::new(solution.clone(), docking.clone(), window_context.new(|_| DocumentWell::new()), window, window_context)
    });
    window.update(|window, app| window.focus(entry.focus_handle(), app));
    window.run_until_parked();
    let margin = metrics.frame_margin.get();
    let window_width = f32::from(window.update(|window, _| window.viewport_size().width));
    let pane_width = (window_width - 2.0 * margin - metrics.splitter_width.get()) * metrics.side_pane_width_fraction;
    let pane_left = window_width - margin - pane_width;
    let dock_top = 34.0 + 24.0 + 13.0;
    let toolbar_y = px(dock_top + 18.0 + 11.0);
    let first_button = point(px(pane_left + 14.0), toolbar_y);

    // Act
    window.simulate_mouse_move(first_button, None, Modifiers::none());
    window.run_until_parked();
    window.simulate_click(first_button, Modifiers::none());
    window.run_until_parked();
    let after_button = window.update(|_, app| StatusMessage::text(app));
    window.simulate_click(point(px(window_width - margin - 10.0), px(dock_top + 10.0)), Modifiers::none());
    window.run_until_parked();
    let is_open_after_close = context.read(|app| docking.read(app).layout().is_open(TOOLS));

    // Assert
    assert_eq!(entry.title().as_ref(), "Tools");
    assert_eq!(after_button.as_ref(), "Plain is not available in Rustide yet.");
    assert!(!is_open_after_close, "DOCK-025: the close button closes the tool window");
    assert_eq!(main_menus().len(), 13);
}

#[test]
fn render_when_close_solution_runs_should_forget_the_solution() {
    // Arrange
    let mut context = TestAppContext::single();
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Sample.slnx");
    fs::write(&path, "<Solution />").expect("the solution file can be written");
    let solution = loaded_service(&mut context, path);
    let documents = context.update(|app| app.new(|_| DocumentWell::new()));
    context.update(|app| register_shell_commands(app, &solution, &documents)).expect("the ids are new");
    let docking = context.update(|app| app.new(|_| DockingService::new(0.25)));
    let (_main_window, window) =
        context.add_window_view(|window, window_context| MainWindow::new(solution.clone(), docking, documents, window, window_context));
    window.run_until_parked();

    // Act
    window.update(|_, app| CommandDispatcher::run(CommandId::new("file.close-solution"), &CommandArguments::default(), app));
    window.run_until_parked();

    // Assert
    assert!(window.update(|_, app| solution.read(app).session().is_none()));
}

/// A main window showing one open document with unsaved changes, and what the tests look at.
struct ChangedDocumentWindow {
    /// The main window.
    window: VisualTestContext,
    /// The document's view.
    view: Entity<FakeDocumentView>,
    /// The document's path.
    path: PathBuf,
}

/// Opens a main window over a new document well with a fake editor for `.txt` files, opens `name` in it and gives it
/// unsaved changes; `None` when the shell's commands cannot be registered or the document does not open.
fn changed_document_window(context: &mut TestAppContext, name: &str) -> Option<ChangedDocumentWindow> {
    let document_path = env::temp_dir().join(name);
    let (documents, docking, solution) = context.update(|app| {
        app.set_global(ActiveTheme(Theme::dark()));
        app.set_global(StatusMessage::default());
        (app.new(|_| DocumentWell::new()), app.new(|_| DockingService::new(0.25)), app.new(|_| SolutionService::new(HostLaunchOptions::from_environment())))
    });
    context.update(|app| register_shell_commands(app, &solution, &documents)).ok()?;
    context.update(|app| {
        register_document_editor(
            app,
            DocumentEditorFactory {
                id: "fake",
                can_open: |path| path.extension().is_some_and(|extension| extension == "txt"),
                open: Rc::new(|path, open_app| {
                    let view = open_app.new(|view_context| FakeDocumentView::new(&path, view_context));
                    DocumentEntry::new(&view, open_app)
                }),
            },
        );
    });
    let (_main_window, added) = context.add_window_view(|window, window_context| MainWindow::new(solution, docking, documents.clone(), window, window_context));
    let mut window = added.clone();
    window.update(|_, app| CommandDispatcher::run(OPEN_FILE, &CommandArguments::default().with("path", document_path.to_string_lossy()), app));
    window.run_until_parked();
    let view = window.update(|_, app| documents.read(app).find(&document_path).map(|entry| entry.view().clone()))?.downcast::<FakeDocumentView>().ok()?;
    window.update(|_, app| view.update(app, |fake, _| fake.is_dirty = true));
    Some(ChangedDocumentWindow { window, view, path: document_path })
}

/// Closes the changed document, which opens the save prompt, and returns the prompt's dialog window, if it opened.
fn open_save_prompt(context: &TestAppContext, opened: &mut ChangedDocumentWindow) -> Option<VisualTestContext> {
    let main_handle = opened.window.update(|window, _| window.window_handle());
    opened.window.update(|_, app| CommandDispatcher::run(CLOSE_DOCUMENT, &CommandArguments::default(), app));
    opened.window.run_until_parked();
    let dialog: AnyWindowHandle = context.windows().into_iter().find(|handle| *handle != main_handle)?;
    let dialog = VisualTestContext::from_window(dialog, context);
    dialog.run_until_parked();
    Some(dialog)
}

/// Returns the `shell.save-prompt` state.
fn save_prompt(context: &TestAppContext) -> Value {
    context.read(|app| StateRegistry::read(app, "shell.save-prompt")).unwrap_or_default()
}

/// Returns whether the document of `opened` is still open, and how many times it was saved.
fn is_open_and_saves(context: &TestAppContext, opened: &ChangedDocumentWindow) -> (bool, usize) {
    context.read(|app| {
        let is_open = StateRegistry::read(app, "shell.documents")
            .and_then(|state| state.get("documents").and_then(Value::as_array).cloned())
            .is_some_and(|open| open.iter().any(|document| document.get("path") == Some(&json!(opened.path.to_string_lossy()))));
        (is_open, opened.view.read(app).saves)
    })
}

#[test]
fn simulate_close_when_a_document_has_unsaved_changes_should_keep_the_main_window_and_open_the_save_prompt_window() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut opened = changed_document_window(&mut context, "unsaved.txt").expect("the shell is set up and the document opens");

    // Act
    let is_closed = opened.window.simulate_close();
    opened.window.run_until_parked();

    // Assert
    assert!(!is_closed, "EDITOR-121: the save prompt decides whether the main window closes");
    let prompt = save_prompt(&context);
    assert_eq!(prompt.pointer("/items/0/path"), Some(&json!(opened.path.to_string_lossy())), "{prompt}");
    assert_eq!(context.windows().len(), 2, "the prompt shows in a window of its own");
}

#[test]
fn simulate_close_when_no_document_has_unsaved_changes_should_let_the_main_window_close() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut opened = changed_document_window(&mut context, "clean.txt").expect("the shell is set up and the document opens");
    opened.window.update(|_, app| opened.view.update(app, |fake, _| fake.is_dirty = false));

    // Act
    let is_closed = opened.window.simulate_close();

    // Assert
    assert!(is_closed, "nothing is unsaved, so Rustide quits");
    assert_eq!(save_prompt(&context), Value::Null);
}

#[test]
fn simulate_keystrokes_when_the_save_prompt_window_gets_escape_should_cancel_and_close_the_window() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut opened = changed_document_window(&mut context, "escape.txt").expect("the shell is set up and the document opens");
    let mut dialog = open_save_prompt(&context, &mut opened).expect("the save prompt opened its window");

    // Act
    dialog.simulate_keystrokes("escape");
    opened.window.run_until_parked();

    // Assert
    assert_eq!(save_prompt(&context), Value::Null, "the prompt is gone");
    assert_eq!(is_open_and_saves(&context, &opened), (true, 0), "the document stays open, unsaved");
    assert_eq!(context.windows().len(), 1, "the prompt's window closed");
}

#[test]
fn simulate_keystrokes_when_the_save_prompt_window_gets_enter_should_save_and_close_the_document() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut opened = changed_document_window(&mut context, "enter.txt").expect("the shell is set up and the document opens");
    let mut dialog = open_save_prompt(&context, &mut opened).expect("the save prompt opened its window");

    // Act
    dialog.simulate_keystrokes("enter");
    opened.window.run_until_parked();

    // Assert
    assert_eq!(save_prompt(&context), Value::Null, "the prompt is gone");
    assert_eq!(is_open_and_saves(&context, &opened), (false, 1), "Enter presses Save, the default button");
    assert_eq!(context.windows().len(), 1, "the prompt's window closed");
}

#[test]
fn simulate_close_when_the_save_prompt_window_is_closed_by_its_title_bar_should_cancel() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut opened = changed_document_window(&mut context, "title-bar.txt").expect("the shell is set up and the document opens");
    let mut dialog = open_save_prompt(&context, &mut opened).expect("the save prompt opened its window");

    // Act
    let is_closed = dialog.simulate_close();
    opened.window.run_until_parked();

    // Assert
    assert!(!is_closed, "the window closes when the prompt does, not on its own");
    assert_eq!(save_prompt(&context), Value::Null, "the close button cancels");
    assert_eq!(is_open_and_saves(&context, &opened), (true, 0), "the document stays open, unsaved");
    assert_eq!(context.windows().len(), 1, "the prompt's window closed");
}

#[test]
fn simulate_click_when_dont_save_is_clicked_in_the_save_prompt_window_should_close_the_document_unsaved() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut opened = changed_document_window(&mut context, "dont-save.txt").expect("the shell is set up and the document opens");
    let mut dialog = open_save_prompt(&context, &mut opened).expect("the save prompt opened its window");
    let save = dialog.debug_bounds("dialog-button-Save").expect("the Save button is drawn");
    let dont_save = dialog.debug_bounds("dialog-button-Don't Save").expect("the Don't Save button is drawn");
    let cancel = dialog.debug_bounds("dialog-button-Cancel").expect("the Cancel button is drawn");

    // Act
    dialog.simulate_click(dont_save.center(), Modifiers::none());
    opened.window.run_until_parked();

    // Assert
    assert!(save.right() < dont_save.left() && dont_save.right() < cancel.left(), "EDITOR-121: Save, Don't Save and Cancel, left to right");
    assert_eq!(save_prompt(&context), Value::Null, "the prompt is gone");
    assert_eq!(is_open_and_saves(&context, &opened), (false, 0), "the document closed without being saved");
    assert_eq!(context.windows().len(), 1, "the prompt's window closed");
}

/// Opens `names` in the main window of `opened`, after its own document, binds every command's shortcut, and returns
/// the paths opened.
fn open_more_with_key_bindings(opened: &mut ChangedDocumentWindow, names: &[&str]) -> Vec<PathBuf> {
    let paths: Vec<PathBuf> = names.iter().map(|name| env::temp_dir().join(name)).collect();
    for path in &paths {
        opened.window.update(|_, app| CommandDispatcher::run(OPEN_FILE, &CommandArguments::default().with("path", path.to_string_lossy()), app));
        opened.window.run_until_parked();
    }
    opened.window.update(|_, app| install_key_bindings(app));
    opened.window.run_until_parked();
    paths
}

/// Returns the path of the active document, read in `window`.
fn active_document_path(window: &mut VisualTestContext) -> Option<PathBuf> {
    let documents = window.update(|_, app| StateRegistry::read(app, "shell.documents"))?;
    documents.get("active").and_then(Value::as_str).map(PathBuf::from)
}

/// Covers NAVHIST-015: Ctrl+- runs Navigate Backward and Ctrl+Shift+- runs Navigate Forward.
#[test]
fn simulate_keystrokes_when_ctrl_minus_and_ctrl_shift_minus_are_pressed_should_navigate_backward_and_forward() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut opened = changed_document_window(&mut context, "keys-first.txt").expect("the shell is set up and the document opens");
    let more = open_more_with_key_bindings(&mut opened, &["keys-second.txt", "keys-third.txt"]);

    // Act
    opened.window.simulate_keystrokes("ctrl--");
    opened.window.run_until_parked();
    let after_backward = active_document_path(&mut opened.window);
    opened.window.simulate_keystrokes("ctrl-shift--");
    opened.window.run_until_parked();

    // Assert
    assert_eq!(after_backward.as_ref(), more.first(), "one press goes back one place");
    assert_eq!(active_document_path(&mut opened.window).as_ref(), more.get(1));
}

/// Covers NAVHIST-039: the mouse's back and forward side buttons run Navigate Backward and Navigate Forward, anywhere in
/// the main window.
#[test]
fn simulate_mouse_down_when_the_side_buttons_are_pressed_should_navigate_backward_and_forward() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut opened = changed_document_window(&mut context, "mouse-first.txt").expect("the shell is set up and the document opens");
    let more = open_more_with_key_bindings(&mut opened, &["mouse-second.txt", "mouse-third.txt"]);
    let size = opened.window.update(|window, _| window.viewport_size());
    let positions = [point(size.width / 2.0, size.height / 2.0), point(px(30.0), px(45.0))];
    let mut reached = Vec::new();

    for position in positions {
        // Act
        for direction in [NavigationDirection::Back, NavigationDirection::Forward] {
            opened.window.simulate_mouse_down(position, MouseButton::Navigate(direction), Modifiers::none());
            opened.window.simulate_mouse_up(position, MouseButton::Navigate(direction), Modifiers::none());
            opened.window.run_until_parked();
            reached.push(active_document_path(&mut opened.window));
        }
    }

    // Assert
    let second = more.first().cloned();
    let third = more.get(1).cloned();
    assert_eq!(reached, [second.clone(), third.clone(), second, third], "one press is one step, over the documents and over the toolbar row");
}
