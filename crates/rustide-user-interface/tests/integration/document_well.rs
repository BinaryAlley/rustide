//! Integration tests for the document well: the document commands run as automation runs them, the
//! `shell.documents` state, and the tab strip drawn in a headless window.

use std::{
    cell::RefCell,
    env,
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::{AppContext as _, Entity, Modifiers, MouseButton, TestAppContext};
use rustide_commands::{CommandArguments, CommandError, CommandId, CommandOutcome};
use rustide_theme::Theme;
use rustide_user_interface::{
    ACTIVATE_DOCUMENT, ActiveTheme, CLOSE_DOCUMENT, CommandDispatcher, DocumentEditorFactory, DocumentEntry, DocumentWell, DocumentWellView, NEXT_DOCUMENT,
    OPEN_FILE, PIN_TAB, PREVIOUS_DOCUMENT, SAVE, SAVE_ALL, SolutionService, StateRegistry, StatusMessage, register_document_editor, register_shell_commands,
};
use rustide_workspace::HostLaunchOptions;

use crate::fake_document_view::FakeDocumentView;

/// The views the fake editor created, in the order it created them.
type CreatedViews = Rc<RefCell<Vec<Entity<FakeDocumentView>>>>;

/// Sets up the shell's commands over a new document well, with a fake editor registered for `.txt` files.
fn documents(context: &TestAppContext) -> Result<(Entity<DocumentWell>, CreatedViews), CommandError> {
    let created: CreatedViews = Rc::default();
    let factory_created = Rc::clone(&created);
    let documents = context.update(|app| {
        app.set_global(ActiveTheme(Theme::dark()));
        app.set_global(StatusMessage::default());
        let solution = app.new(|_| SolutionService::new(HostLaunchOptions::from_environment()));
        let documents = app.new(|_| DocumentWell::new());
        register_shell_commands(app, &solution, &documents).map(|()| documents)
    });
    let documents = documents?;
    context.update(|app| {
        register_document_editor(
            app,
            DocumentEditorFactory {
                id: "fake",
                can_open: |path| path.extension().is_some_and(|extension| extension == "txt"),
                open: Rc::new(move |path, open_app| {
                    let view = open_app.new(|view_context| FakeDocumentView::new(&path, view_context));
                    factory_created.borrow_mut().push(view.clone());
                    DocumentEntry::new(&view, open_app)
                }),
            },
        );
    });
    Ok((documents, created))
}

/// Returns an absolute path to a file called `name`; the file need not exist.
fn file(name: &str) -> PathBuf {
    env::temp_dir().join(name)
}

/// Runs `command` with `path` as its argument, or with no argument when `path` is `None`.
fn run(context: &TestAppContext, command: CommandId, path: Option<&Path>) -> CommandOutcome {
    let arguments = path.map_or_else(CommandArguments::default, |path| CommandArguments::default().with("path", path.to_string_lossy()));
    context.update(|app| CommandDispatcher::run(command, &arguments, app))
}

/// Returns the paths of the open documents in tab order, and the active one.
fn tabs(context: &TestAppContext, documents: &Entity<DocumentWell>) -> (Vec<PathBuf>, Option<PathBuf>) {
    context.read(|app| {
        let well = documents.read(app);
        (well.documents().iter().map(|entry| entry.path().to_path_buf()).collect(), well.active().map(|entry| entry.path().to_path_buf()))
    })
}

#[test]
fn open_file_when_an_editor_can_open_the_file_should_add_a_tab_and_activate_it_once() {
    // Arrange
    let context = TestAppContext::single();
    let (documents, created) = documents(&context).expect("the commands are new");

    // Act
    let first = run(&context, OPEN_FILE, Some(&file("a.txt")));
    let second = run(&context, OPEN_FILE, Some(&file("b.txt")));
    let again = run(&context, OPEN_FILE, Some(&file("a.txt")));

    // Assert
    assert_eq!((first, second, again), (CommandOutcome::Completed, CommandOutcome::Completed, CommandOutcome::Completed));
    assert_eq!(tabs(&context, &documents), (vec![file("a.txt"), file("b.txt")], Some(file("a.txt"))), "opening an open file activates its tab");
    assert_eq!(created.borrow().len(), 2);
}

#[test]
fn open_file_when_the_path_cannot_be_opened_should_fail_and_open_nothing() {
    // Arrange
    let context = TestAppContext::single();
    let (documents, _created) = documents(&context).expect("the commands are new");
    let cases = [("no editor for the file", file("picture.png")), ("a relative path", PathBuf::from("notes.txt"))];

    for (case, path) in cases {
        // Act
        let outcome = run(&context, OPEN_FILE, Some(&path));

        // Assert
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{case}: {outcome:?}");
    }
    assert_eq!(tabs(&context, &documents), (Vec::new(), None));
    let message = context.read(StatusMessage::text);
    assert!(message.contains("notes.txt"), "the status bar says why: {message}");
}

#[test]
fn close_document_when_the_active_document_closes_should_activate_the_one_active_before() {
    // Arrange
    let context = TestAppContext::single();
    let (documents, _created) = documents(&context).expect("the commands are new");
    for name in ["a.txt", "b.txt", "c.txt"] {
        run(&context, OPEN_FILE, Some(&file(name)));
    }
    run(&context, ACTIVATE_DOCUMENT, Some(&file("a.txt")));

    // Act
    let closed_active = run(&context, CLOSE_DOCUMENT, None);
    let after_active = tabs(&context, &documents);
    let closed_other = run(&context, CLOSE_DOCUMENT, Some(&file("b.txt")));
    let closed_unknown = run(&context, CLOSE_DOCUMENT, Some(&file("missing.txt")));

    // Assert
    assert_eq!((closed_active, closed_other), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert_eq!(after_active, (vec![file("b.txt"), file("c.txt")], Some(file("c.txt"))));
    assert!(matches!(closed_unknown, CommandOutcome::Failed { .. }));
    assert_eq!(tabs(&context, &documents), (vec![file("c.txt")], Some(file("c.txt"))));
}

#[test]
fn next_and_previous_document_when_run_should_walk_the_tabs_in_order_and_wrap() {
    // Arrange
    let context = TestAppContext::single();
    let (documents, _created) = documents(&context).expect("the commands are new");
    let empty = run(&context, NEXT_DOCUMENT, None);
    for name in ["a.txt", "b.txt", "c.txt"] {
        run(&context, OPEN_FILE, Some(&file(name)));
    }

    // Act
    run(&context, NEXT_DOCUMENT, None);
    let after_next = tabs(&context, &documents).1;
    run(&context, PREVIOUS_DOCUMENT, None);
    run(&context, PREVIOUS_DOCUMENT, None);
    let after_previous = tabs(&context, &documents).1;

    // Assert
    assert!(matches!(empty, CommandOutcome::Failed { .. }), "no document is open");
    assert_eq!(after_next, Some(file("a.txt")), "after the last tab comes the first");
    assert_eq!(after_previous, Some(file("b.txt")));
}

#[test]
fn pin_tab_when_run_should_move_the_tab_before_the_unpinned_ones_and_back() {
    // Arrange
    let context = TestAppContext::single();
    let (documents, _created) = documents(&context).expect("the commands are new");
    for name in ["a.txt", "b.txt", "c.txt"] {
        run(&context, OPEN_FILE, Some(&file(name)));
    }

    // Act
    let pinned = run(&context, PIN_TAB, None);
    let after_pin = tabs(&context, &documents).0;
    let is_pinned = context.read(|app| documents.read(app).is_pinned(&file("c.txt")));
    run(&context, PIN_TAB, Some(&file("a.txt")));
    run(&context, PIN_TAB, Some(&file("c.txt")));
    let after_unpin = tabs(&context, &documents).0;

    // Assert
    assert_eq!(pinned, CommandOutcome::Completed);
    assert!(is_pinned);
    assert_eq!(after_pin, vec![file("c.txt"), file("a.txt"), file("b.txt")]);
    assert_eq!(after_unpin, vec![file("a.txt"), file("c.txt"), file("b.txt")], "unpinned, it goes first among the unpinned");
    assert!(matches!(run(&context, PIN_TAB, Some(&file("missing.txt"))), CommandOutcome::Failed { .. }));
}

#[test]
fn save_and_save_all_when_run_should_save_the_documents_and_say_so() {
    // Arrange
    let context = TestAppContext::single();
    let (_documents, created) = documents(&context).expect("the commands are new");
    let nothing_open = run(&context, SAVE, None);
    for name in ["a.txt", "b.txt", "c.txt"] {
        run(&context, OPEN_FILE, Some(&file(name)));
    }
    let views: Vec<Entity<FakeDocumentView>> = created.borrow().clone();
    context.update(|app| {
        for view in &views {
            view.update(app, |fake, _| fake.is_dirty = true);
        }
        if let Some(failing) = views.first() {
            failing.update(app, |fake, _| fake.save_outcome = Err("the disk is full".to_owned()));
        }
    });

    // Act
    let saved_active = run(&context, SAVE, None);
    context.run_until_parked();
    let after_save = context.read(|app| views.iter().map(|view| view.read(app).saves).collect::<Vec<_>>());
    let saved_all = run(&context, SAVE_ALL, None);
    context.run_until_parked();
    let after_save_all = context.read(|app| views.iter().map(|view| view.read(app).saves).collect::<Vec<_>>());
    let message = context.read(StatusMessage::text);

    // Assert
    assert!(matches!(nothing_open, CommandOutcome::Failed { .. }));
    assert_eq!((saved_active, saved_all), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert_eq!(after_save, vec![0, 0, 1], "Save saves the active document");
    assert_eq!(after_save_all, vec![1, 1, 1], "Save All saves the dirty ones only");
    assert!(message.contains("the disk is full"), "the status bar says what failed: {message}");
}

#[test]
fn read_when_documents_are_open_should_show_each_one_with_its_editor_state() {
    // Arrange
    let context = TestAppContext::single();
    let (_documents, created) = documents(&context).expect("the commands are new");
    run(&context, OPEN_FILE, Some(&file("a.txt")));
    run(&context, OPEN_FILE, Some(&file("b.txt")));
    let views = created.borrow().clone();
    context.update(|app| {
        if let Some(first) = views.first() {
            first.update(app, |fake, _| fake.is_dirty = true);
        }
    });

    // Act
    let state = context.read(|app| StateRegistry::read(app, "shell.documents")).unwrap_or_default();

    // Assert
    assert_eq!(state["documents"].as_array().map(Vec::len), Some(2));
    assert_eq!(state["documents"][0]["title"], "a.txt");
    assert_eq!(state["documents"][0]["isDirty"], true);
    assert_eq!(state["documents"][0]["isActive"], false);
    assert_eq!(state["documents"][1]["isActive"], true);
    assert_eq!(state["documents"][1]["isPinned"], false);
    assert_eq!(state["documents"][1]["state"]["saves"], 0);
    assert_eq!(state["active"], file("b.txt").to_string_lossy().as_ref());
}

#[test]
fn render_when_tabs_are_clicked_should_activate_and_close_their_documents() {
    // Arrange
    let mut context = TestAppContext::single();
    let (documents, _created) = documents(&context).expect("the commands are new");
    run(&context, OPEN_FILE, Some(&file("a.txt")));
    run(&context, OPEN_FILE, Some(&file("b.txt")));
    let well = documents.clone();
    let (_view, window) = context.add_window_view(move |window, view_context| DocumentWellView::new(well, window, view_context));
    window.run_until_parked();
    let first_tab = window.debug_bounds("document-tab-a.txt").expect("the first tab is drawn");
    let tab_list = window.debug_bounds("document-tab-list").expect("the tab list button is drawn");
    let second_bounds = window.debug_bounds("document-tab-b.txt").expect("the second tab is drawn");

    // Act
    window.simulate_click(tab_list.center(), Modifiers::none());
    window.run_until_parked();
    let tab_list_message = window.update(|_, app| StatusMessage::text(app));
    window.simulate_click(first_tab.center(), Modifiers::none());
    window.run_until_parked();
    let after_click = window.update(|_, app| documents.read(app).active().map(|entry| entry.path().to_path_buf()));
    let close_button = window.debug_bounds("document-tab-close-a.txt").expect("the active tab shows its close button");
    window.simulate_click(close_button.center(), Modifiers::none());
    window.run_until_parked();
    let pin_button = window.debug_bounds("document-tab-pin-b.txt").expect("the active tab shows its pin button");
    window.simulate_click(pin_button.center(), Modifiers::none());
    window.run_until_parked();
    let is_pinned = window.update(|_, app| documents.read(app).is_pinned(&file("b.txt")));
    let second_tab = window.debug_bounds("document-tab-b.txt").expect("the other tab is still drawn");
    window.simulate_mouse_down(second_tab.center(), MouseButton::Middle, Modifiers::none());
    window.simulate_mouse_up(second_tab.center(), MouseButton::Middle, Modifiers::none());
    window.run_until_parked();

    // Assert
    assert!(first_tab.right() < second_bounds.left() && second_bounds.right() < tab_list.left(), "DOCWELL-003, DOCWELL-015: tabs, then the buttons");
    assert!(tab_list_message.contains("Tab List"), "the tab list says it is not available yet: {tab_list_message}");
    assert_eq!(after_click, Some(file("a.txt")), "a click on a tab activates its document");
    assert!(is_pinned, "DOCWELL-011: the pin button pins the tab");
    assert_eq!(window.update(|_, app| documents.read(app).documents().len()), 0, "the close button and a middle click close documents");
}
