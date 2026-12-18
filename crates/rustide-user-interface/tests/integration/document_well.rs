//! Integration tests for the document well: the document commands run as automation runs them, the
//! `shell.documents` state, the save prompt and its `shell.save-prompt` state, and the tab strip drawn in a headless
//! window.

use std::{
    cell::RefCell,
    env,
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::{
    AppContext as _, Bounds, Entity, Modifiers, MouseButton, Pixels, ScrollDelta, ScrollEvent, TestAppContext, TouchPhase, VisualTestContext, point, px,
};
use rustide_commands::{CommandArguments, CommandError, CommandId, CommandOutcome};
use rustide_theme::Theme;
use rustide_user_interface::{
    ACTIVATE_DOCUMENT, ActiveTheme, CHOOSE_FROM_TAB_LIST, CLOSE_DOCUMENT, CLOSE_TAB_LIST, CommandDispatcher, DISMISS_TAB_OVERFLOW_HINT, DocumentEditorFactory,
    DocumentEntry, DocumentWell, DocumentWellView, MOVE_TAB, NEXT_DOCUMENT, OPEN_FILE, PIN_TAB, PREVIOUS_DOCUMENT, SAVE, SAVE_ALL, SET_TAB_LAYOUT,
    SolutionService, StateRegistry, StatusMessage, TAB_LIST, TabLayout, register_document_editor, register_shell_commands,
};
use rustide_workspace::HostLaunchOptions;
use serde_json::Value;

use crate::fake_document_view::FakeDocumentView;

/// The command that answers the save prompt (EDITOR-121), named by its identifier.
const ANSWER_SAVE_PROMPT: CommandId = CommandId::new("window.answer-save-prompt");

/// File > Exit, named by its identifier.
const EXIT: CommandId = CommandId::new("file.exit");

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

/// Runs `command` with the arguments `pairs` of names and values.
fn run_with(context: &TestAppContext, command: CommandId, pairs: &[(&str, &str)]) -> CommandOutcome {
    let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
    context.update(|app| CommandDispatcher::run(command, &arguments, app))
}

/// Opens one document for each name, in order.
fn open_all(context: &TestAppContext, names: &[String]) {
    for name in names {
        run(context, OPEN_FILE, Some(&file(name)));
    }
}

/// Returns the names of `count` documents, `tab00.txt` onwards.
fn many_names(count: usize) -> Vec<String> {
    (0..count).map(|index| format!("tab{index:02}.txt")).collect()
}

/// Returns the `shell.documents` state.
fn state(context: &TestAppContext) -> Value {
    context.read(|app| StateRegistry::read(app, "shell.documents")).unwrap_or_default()
}

/// Returns the `shell.documents` state, read in a window.
fn window_state(window: &mut VisualTestContext) -> Value {
    window.update(|_, app| StateRegistry::read(app, "shell.documents")).unwrap_or_default()
}

/// Returns the paths listed in `value`, a JSON array of path texts.
fn paths_in(value: &Value) -> Vec<PathBuf> {
    value.as_array().map_or_else(Vec::new, |paths| paths.iter().filter_map(Value::as_str).map(PathBuf::from).collect())
}

/// Opens a window showing the tab strip of `documents`, and lets it draw until it settles.
fn open_window(context: &mut TestAppContext, documents: &Entity<DocumentWell>) -> VisualTestContext {
    let well = documents.clone();
    let (_view, window) = context.add_window_view(move |window, view_context| DocumentWellView::new(well, window, view_context));
    window.run_until_parked();
    window.clone()
}

/// Turns the mouse wheel over `position` by `lines`: negative turns it down, toward the user.
fn turn_wheel(window: &mut VisualTestContext, position: gpui::Point<Pixels>, lines: f32) {
    window.simulate_event(ScrollEvent {
        position,
        delta: ScrollDelta::Lines(point(0.0, lines)),
        modifiers: Modifiers::none(),
        touch_phase: TouchPhase::Moved,
        ..ScrollEvent::default()
    });
    window.run_until_parked();
}

/// Presses on `from`, drags through `through` to `to`, and releases there, letting the window draw after each step.
fn drag(window: &mut VisualTestContext, from: gpui::Point<Pixels>, through: gpui::Point<Pixels>, to: gpui::Point<Pixels>) {
    window.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    window.run_until_parked();
    window.simulate_mouse_move(through, Some(MouseButton::Left), Modifiers::none());
    window.run_until_parked();
    window.simulate_mouse_move(to, Some(MouseButton::Left), Modifiers::none());
    window.run_until_parked();
    window.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    window.run_until_parked();
}

/// Returns where the element with the debug selector `selector` is drawn, if it is. gpui looks selectors up as
/// static text, so the selector is leaked; a test leaks a few short strings.
fn bounds_of(window: &mut VisualTestContext, selector: String) -> Option<Bounds<Pixels>> {
    window.debug_bounds(Box::leak(selector.into_boxed_str()))
}

/// Returns where the tab of the document called `name` is drawn, if it is.
fn tab_bounds(window: &mut VisualTestContext, name: &str) -> Option<Bounds<Pixels>> {
    bounds_of(window, format!("document-tab-{name}"))
}

/// Returns the `shell.save-prompt` state, or `None` when no such state is registered.
fn save_prompt(context: &TestAppContext) -> Option<Value> {
    context.read(|app| StateRegistry::read(app, "shell.save-prompt"))
}

/// Returns the paths and the labels of the items the save prompt state `prompt` lists, in its order.
fn prompt_items(prompt: &Value) -> Vec<(PathBuf, String)> {
    prompt.get("items").and_then(Value::as_array).map_or_else(Vec::new, |items| {
        items
            .iter()
            .map(|item| {
                let path = item.get("path").and_then(Value::as_str).map_or_else(PathBuf::new, PathBuf::from);
                (path, item.get("label").and_then(Value::as_str).unwrap_or_default().to_owned())
            })
            .collect()
    })
}

/// Returns the view the fake editor created for the document called `name`, if it created one.
fn view_named(context: &TestAppContext, created: &CreatedViews, name: &str) -> Option<Entity<FakeDocumentView>> {
    let path = file(name);
    context.read(|app| created.borrow().iter().find(|view| view.read(app).path == path).cloned())
}

/// Gives the open document called `name` unsaved changes.
fn change(context: &TestAppContext, created: &CreatedViews, name: &str) {
    if let Some(view) = view_named(context, created, name) {
        context.update(|app| view.update(app, |fake, _| fake.is_dirty = true));
    }
}

/// Returns how many times the document called `name` was saved, and whether it still has unsaved changes.
fn saves_and_dirty(context: &TestAppContext, created: &CreatedViews, name: &str) -> Option<(usize, bool)> {
    let view = view_named(context, created, name)?;
    Some(context.read(|app| (view.read(app).saves, view.read(app).is_dirty)))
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
fn pin_tab_when_several_tabs_are_pinned_should_keep_them_in_the_order_they_were_pinned() {
    // Arrange
    let context = TestAppContext::single();
    let (documents, _created) = documents(&context).expect("the commands are new");
    for name in ["a.txt", "b.txt", "c.txt", "d.txt"] {
        run(&context, OPEN_FILE, Some(&file(name)));
    }

    // Act
    for name in ["c.txt", "a.txt", "d.txt"] {
        run(&context, PIN_TAB, Some(&file(name)));
    }

    // Assert
    assert_eq!(tabs(&context, &documents).0, vec![file("c.txt"), file("a.txt"), file("d.txt"), file("b.txt")], "pinned first, in pin order (operator)");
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

/// Covers EDITOR-081 and EDITOR-121.
#[test]
fn close_document_when_the_document_has_no_unsaved_changes_should_close_it_without_a_prompt() {
    // Arrange
    let context = TestAppContext::single();
    let (documents, _created) = documents(&context).expect("the commands are new");
    open_all(&context, &["a.txt".to_owned(), "b.txt".to_owned()]);

    // Act
    let outcome = run(&context, CLOSE_DOCUMENT, Some(&file("a.txt")));

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(tabs(&context, &documents).0, vec![file("b.txt")], "a document without unsaved changes closes at once");
    assert_eq!(save_prompt(&context), Some(Value::Null), "no save prompt opens");
}

/// Covers EDITOR-081 and EDITOR-121.
#[test]
fn close_document_when_the_document_has_unsaved_changes_should_keep_it_open_and_open_the_save_prompt() {
    // Arrange
    let context = TestAppContext::single();
    let (documents, created) = documents(&context).expect("the commands are new");
    open_all(&context, &["a.txt".to_owned(), "b.txt".to_owned()]);
    change(&context, &created, "a.txt");

    // Act
    let outcome = run(&context, CLOSE_DOCUMENT, Some(&file("a.txt")));

    // Assert
    assert!(!matches!(outcome, CommandOutcome::Unknown | CommandOutcome::NotImplemented { .. }), "{outcome:?}");
    assert_eq!(tabs(&context, &documents).0, vec![file("a.txt"), file("b.txt")], "the document closed although it had unsaved changes");
    let prompt = save_prompt(&context).unwrap_or_default();
    assert_eq!(prompt_items(&prompt), vec![(file("a.txt"), "a.txt*".to_owned())], "the prompt lists the changed document, its name followed by *: {prompt}");
    assert_eq!(prompt["defaultAnswer"], "save", "Save is the default button: {prompt}");
    assert_eq!(saves_and_dirty(&context, &created, "a.txt"), Some((0, true)), "nothing is saved before the answer");
}

/// Covers EDITOR-121.
#[test]
fn answer_save_prompt_when_the_answer_is_save_should_save_the_document_and_close_it() {
    // Arrange
    let context = TestAppContext::single();
    let (documents, created) = documents(&context).expect("the commands are new");
    open_all(&context, &["a.txt".to_owned(), "b.txt".to_owned()]);
    change(&context, &created, "a.txt");
    run(&context, CLOSE_DOCUMENT, Some(&file("a.txt")));

    // Act
    let outcome = run_with(&context, ANSWER_SAVE_PROMPT, &[("answer", "save")]);
    context.run_until_parked();

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(saves_and_dirty(&context, &created, "a.txt"), Some((1, false)), "the document is saved once");
    assert_eq!(tabs(&context, &documents).0, vec![file("b.txt")], "then it closes");
    assert_eq!(save_prompt(&context), Some(Value::Null), "the prompt is gone");
}

/// Covers EDITOR-121.
#[test]
fn answer_save_prompt_when_the_answer_is_dont_save_should_close_the_document_without_saving() {
    // Arrange
    let context = TestAppContext::single();
    let (documents, created) = documents(&context).expect("the commands are new");
    open_all(&context, &["a.txt".to_owned(), "b.txt".to_owned()]);
    change(&context, &created, "a.txt");
    run(&context, CLOSE_DOCUMENT, Some(&file("a.txt")));

    // Act
    let outcome = run_with(&context, ANSWER_SAVE_PROMPT, &[("answer", "dont-save")]);
    context.run_until_parked();

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(saves_and_dirty(&context, &created, "a.txt").map(|(saves, _)| saves), Some(0), "nothing is saved");
    assert_eq!(tabs(&context, &documents).0, vec![file("b.txt")], "the document closes");
    assert_eq!(save_prompt(&context), Some(Value::Null), "the prompt is gone");
}

/// Covers EDITOR-121.
#[test]
fn answer_save_prompt_when_the_answer_is_cancel_should_keep_the_document_open_and_changed() {
    // Arrange
    let context = TestAppContext::single();
    let (documents, created) = documents(&context).expect("the commands are new");
    open_all(&context, &["a.txt".to_owned(), "b.txt".to_owned()]);
    change(&context, &created, "a.txt");
    run(&context, CLOSE_DOCUMENT, Some(&file("a.txt")));

    // Act
    let outcome = run_with(&context, ANSWER_SAVE_PROMPT, &[("answer", "cancel")]);
    context.run_until_parked();

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(tabs(&context, &documents).0, vec![file("a.txt"), file("b.txt")], "the document stays open");
    assert_eq!(saves_and_dirty(&context, &created, "a.txt"), Some((0, true)), "unsaved and still changed");
    assert_eq!(save_prompt(&context), Some(Value::Null), "the prompt is gone");
}

/// Covers EDITOR-121.
#[test]
fn answer_save_prompt_when_no_prompt_is_open_should_fail_and_change_nothing() {
    // Arrange
    let context = TestAppContext::single();
    let (documents, created) = documents(&context).expect("the commands are new");
    open_all(&context, &["a.txt".to_owned(), "b.txt".to_owned()]);
    change(&context, &created, "a.txt");
    let before = tabs(&context, &documents);

    // Act
    let outcome = run_with(&context, ANSWER_SAVE_PROMPT, &[("answer", "save")]);
    context.run_until_parked();

    // Assert
    assert!(matches!(outcome, CommandOutcome::Failed { .. }), "no prompt is open: {outcome:?}");
    assert_eq!(tabs(&context, &documents), before, "nothing closes");
    assert_eq!(saves_and_dirty(&context, &created, "a.txt"), Some((0, true)), "nothing is saved");
    assert_eq!(save_prompt(&context), Some(Value::Null), "no prompt opens");
}

/// Covers EDITOR-121.
#[test]
fn answer_save_prompt_when_the_answer_is_unknown_should_fail_and_keep_the_prompt() {
    // Arrange
    let context = TestAppContext::single();
    let (documents, created) = documents(&context).expect("the commands are new");
    open_all(&context, &["a.txt".to_owned(), "b.txt".to_owned()]);
    change(&context, &created, "a.txt");
    run(&context, CLOSE_DOCUMENT, Some(&file("a.txt")));
    let prompt_before = save_prompt(&context);
    let cases: [(&str, &[(&str, &str)]); 4] = [
        ("an answer that is not one of the three", &[("answer", "maybe")]),
        ("an empty answer", &[("answer", "")]),
        ("an answer in capitals", &[("answer", "SAVE")]),
        ("no answer", &[]),
    ];

    for (case, arguments) in cases {
        // Act
        let outcome = run_with(&context, ANSWER_SAVE_PROMPT, arguments);
        context.run_until_parked();

        // Assert
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{case}: {outcome:?}");
        assert!(prompt_before.as_ref().is_some_and(|prompt| !prompt.is_null()), "{case}: a prompt was open before: {prompt_before:?}");
        assert_eq!(save_prompt(&context), prompt_before, "{case}: the prompt stays as it was");
        assert_eq!(tabs(&context, &documents).0, vec![file("a.txt"), file("b.txt")], "{case}: nothing closes");
        assert_eq!(saves_and_dirty(&context, &created, "a.txt"), Some((0, true)), "{case}: nothing is saved");
    }
}

/// Covers EDITOR-121.
#[test]
fn close_document_and_exit_when_the_save_prompt_is_open_should_fail_and_keep_the_prompt() {
    // Arrange
    let context = TestAppContext::single();
    let (documents, created) = documents(&context).expect("the commands are new");
    open_all(&context, &["a.txt".to_owned(), "b.txt".to_owned()]);
    change(&context, &created, "a.txt");
    run(&context, CLOSE_DOCUMENT, Some(&file("a.txt")));
    let prompt_before = save_prompt(&context);
    let a_text = file("a.txt").to_string_lossy().into_owned();
    let b_text = file("b.txt").to_string_lossy().into_owned();
    let cases = [
        ("closing another document, which has no unsaved changes", CLOSE_DOCUMENT, vec![("path", b_text.as_str())]),
        ("closing the listed document again", CLOSE_DOCUMENT, vec![("path", a_text.as_str())]),
        ("exiting", EXIT, Vec::new()),
    ];

    for (case, command, arguments) in cases {
        // Act
        let outcome = run_with(&context, command, &arguments);
        context.run_until_parked();

        // Assert
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{case}: the prompt is modal: {outcome:?}");
        assert!(prompt_before.as_ref().is_some_and(|prompt| !prompt.is_null()), "{case}: a prompt was open before: {prompt_before:?}");
        assert_eq!(save_prompt(&context), prompt_before, "{case}: the prompt stays as it was");
        assert_eq!(tabs(&context, &documents).0, vec![file("a.txt"), file("b.txt")], "{case}: nothing closes");
    }
}

/// Covers EDITOR-121.
#[test]
fn exit_when_two_documents_have_unsaved_changes_should_open_the_prompt_listing_both_in_tab_order() {
    // Arrange
    let context = TestAppContext::single();
    let (documents, created) = documents(&context).expect("the commands are new");
    open_all(&context, &["a.txt".to_owned(), "b.txt".to_owned(), "c.txt".to_owned()]);
    run(&context, PIN_TAB, Some(&file("c.txt")));
    run(&context, ACTIVATE_DOCUMENT, Some(&file("b.txt")));
    change(&context, &created, "a.txt");
    change(&context, &created, "c.txt");

    // Act
    let outcome = run(&context, EXIT, None);

    // Assert
    assert!(!matches!(outcome, CommandOutcome::Unknown | CommandOutcome::NotImplemented { .. }), "{outcome:?}");
    let prompt = save_prompt(&context).unwrap_or_default();
    assert_eq!(
        prompt_items(&prompt),
        vec![(file("c.txt"), "c.txt*".to_owned()), (file("a.txt"), "a.txt*".to_owned())],
        "the changed documents, in tab order (the pinned c.txt first): {prompt}"
    );
    assert_eq!(prompt["defaultAnswer"], "save", "{prompt}");
    assert_eq!(tabs(&context, &documents).0, vec![file("c.txt"), file("a.txt"), file("b.txt")], "nothing closes before the answer");
}

/// Covers EDITOR-121.
#[test]
fn exit_when_no_document_has_unsaved_changes_should_open_no_prompt() {
    // Arrange
    let context = TestAppContext::single();
    let (_documents, _created) = documents(&context).expect("the commands are new");
    open_all(&context, &["a.txt".to_owned(), "b.txt".to_owned()]);

    // Act
    let outcome = run(&context, EXIT, None);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(save_prompt(&context), Some(Value::Null), "the application quits at once, without a prompt");
}

/// Covers EDITOR-121.
#[test]
fn answer_save_prompt_when_exit_is_cancelled_should_keep_every_document_open_and_changed() {
    // Arrange
    let context = TestAppContext::single();
    let (documents, created) = documents(&context).expect("the commands are new");
    open_all(&context, &["a.txt".to_owned(), "b.txt".to_owned()]);
    change(&context, &created, "a.txt");
    change(&context, &created, "b.txt");
    run(&context, EXIT, None);
    let prompt_before = save_prompt(&context).unwrap_or_default();

    // Act
    let outcome = run_with(&context, ANSWER_SAVE_PROMPT, &[("answer", "cancel")]);
    context.run_until_parked();

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(prompt_items(&prompt_before).len(), 2, "the prompt listed both documents: {prompt_before}");
    assert_eq!(save_prompt(&context), Some(Value::Null), "the prompt is gone");
    assert_eq!(tabs(&context, &documents).0, vec![file("a.txt"), file("b.txt")], "both documents stay open");
    for name in ["a.txt", "b.txt"] {
        assert_eq!(saves_and_dirty(&context, &created, name), Some((0, true)), "{name} is unsaved and still changed");
    }
}

/// Covers EDITOR-121.
#[test]
fn answer_save_prompt_when_the_save_fails_should_keep_the_document_open_and_changed_and_say_why() {
    // Arrange
    let context = TestAppContext::single();
    let (documents, created) = documents(&context).expect("the commands are new");
    open_all(&context, &["a.txt".to_owned(), "b.txt".to_owned()]);
    change(&context, &created, "a.txt");
    if let Some(view) = view_named(&context, &created, "a.txt") {
        context.update(|app| view.update(app, |fake, _| fake.save_outcome = Err("the disk is full".to_owned())));
    }
    run(&context, CLOSE_DOCUMENT, Some(&file("a.txt")));
    let message_before = context.read(StatusMessage::text);

    // Act
    let outcome = run_with(&context, ANSWER_SAVE_PROMPT, &[("answer", "save")]);
    context.run_until_parked();

    // Assert
    assert!(!matches!(outcome, CommandOutcome::Unknown | CommandOutcome::NotImplemented { .. }), "{outcome:?}");
    assert_eq!(tabs(&context, &documents).0, vec![file("a.txt"), file("b.txt")], "the document closed although its save failed");
    assert_eq!(saves_and_dirty(&context, &created, "a.txt"), Some((1, true)), "the save was tried and the document is still changed");
    let message = context.read(StatusMessage::text);
    assert_ne!(message, message_before, "the status bar changed");
    assert!(message.contains("the disk is full"), "the status bar says why: {message}");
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
    let is_list_open = window.update(|_, app| documents.read(app).is_tab_list_open());
    window.simulate_click(tab_list.center(), Modifiers::none());
    window.run_until_parked();
    let is_list_open_after_second_click = window.update(|_, app| documents.read(app).is_tab_list_open());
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
    assert!(is_list_open && !is_list_open_after_second_click, "DOCWELL-016, DOCWELL-033: the tab list button opens the list, a second click closes it");
    assert_eq!(after_click, Some(file("a.txt")), "a click on a tab activates its document");
    assert!(is_pinned, "DOCWELL-011: the pin button pins the tab");
    assert_eq!(window.update(|_, app| documents.read(app).documents().len()), 0, "the close button and a middle click close documents");
}

#[test]
fn move_tab_when_run_should_reorder_the_tabs_and_keep_the_pinned_boundary() {
    // Arrange
    let context = TestAppContext::single();
    let (documents, _created) = documents(&context).expect("the commands are new");
    open_all(&context, &["a.txt".to_owned(), "b.txt".to_owned(), "c.txt".to_owned(), "d.txt".to_owned()]);
    run(&context, PIN_TAB, Some(&file("c.txt")));
    let c_text = file("c.txt").to_string_lossy().into_owned();
    let d_text = file("d.txt").to_string_lossy().into_owned();
    let a_text = file("a.txt").to_string_lossy().into_owned();

    // Act
    let moved = run_with(&context, MOVE_TAB, &[("path", &d_text), ("index", "1")]);
    let after_move = tabs(&context, &documents).0;
    run_with(&context, MOVE_TAB, &[("path", &a_text), ("index", "0")]);
    let after_unpinned_to_front = tabs(&context, &documents).0;
    run_with(&context, MOVE_TAB, &[("path", &c_text), ("index", "3")]);
    let after_pinned_to_end = tabs(&context, &documents).0;

    // Assert
    assert_eq!(moved, CommandOutcome::Completed);
    assert_eq!(after_move, vec![file("c.txt"), file("d.txt"), file("a.txt"), file("b.txt")], "DOCWELL-025, DOCWELL-038");
    assert_eq!(
        after_unpinned_to_front,
        vec![file("c.txt"), file("a.txt"), file("d.txt"), file("b.txt")],
        "DOCWELL-025: an unpinned tab stops after the pinned ones"
    );
    assert_eq!(after_pinned_to_end, after_unpinned_to_front, "DOCWELL-025: a pinned tab stays among the pinned ones");
}

#[test]
fn move_tab_when_the_arguments_are_wrong_should_fail_and_change_nothing() {
    // Arrange
    let context = TestAppContext::single();
    let (documents, _created) = documents(&context).expect("the commands are new");
    open_all(&context, &["a.txt".to_owned(), "b.txt".to_owned()]);
    let a_text = file("a.txt").to_string_lossy().into_owned();
    let missing_text = file("missing.txt").to_string_lossy().into_owned();
    let before = tabs(&context, &documents);
    let cases = [
        ("an index past the last tab", a_text.as_str(), "2"),
        ("the largest index", a_text.as_str(), "18446744073709551615"),
        ("an index that is not a number", a_text.as_str(), "first"),
        ("a negative index", a_text.as_str(), "-1"),
        ("a document that is not open", missing_text.as_str(), "0"),
    ];

    for (case, path, index) in cases {
        // Act
        let outcome = run_with(&context, MOVE_TAB, &[("path", path), ("index", index)]);

        // Assert
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{case}: {outcome:?}");
        assert_eq!(tabs(&context, &documents), before, "{case}: nothing moved");
    }
}

#[test]
fn tab_list_when_run_should_open_the_list_of_every_document_sorted_by_name() {
    // Arrange
    let context = TestAppContext::single();
    let (documents, created) = documents(&context).expect("the commands are new");
    open_all(&context, &["b.txt".to_owned(), "C.txt".to_owned(), "a.txt".to_owned()]);
    let views = created.borrow().clone();
    context.update(|app| {
        if let Some(first) = views.first() {
            first.update(app, |fake, _| fake.is_dirty = true);
        }
    });

    // Act
    let outcome = run(&context, TAB_LIST, None);

    // Assert
    let state = state(&context);
    let entries = state["tabList"]["entries"].as_array().cloned().unwrap_or_default();
    let titles: Vec<&str> = entries.iter().filter_map(|entry| entry["title"].as_str()).collect();
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(state["tabList"]["isOpen"], true, "DOCWELL-016, DOCWELL-038");
    assert_eq!(titles, ["a.txt", "b.txt", "C.txt"], "DOCWELL-031: sorted by name, ignoring case");
    assert_eq!(entries.get(1).map(|entry| entry["isDirty"].clone()), Some(Value::Bool(true)));
    assert_eq!(entries.first().map(|entry| entry["isActive"].clone()), Some(Value::Bool(true)));
    assert!(context.read(|app| documents.read(app).is_tab_list_open()));
}

#[test]
fn tab_list_when_run_again_or_closed_should_close_the_list_and_change_nothing() {
    // Arrange
    let context = TestAppContext::single();
    let (documents, _created) = documents(&context).expect("the commands are new");
    open_all(&context, &["a.txt".to_owned(), "b.txt".to_owned()]);
    let before = tabs(&context, &documents);

    // Act
    run(&context, TAB_LIST, None);
    run(&context, TAB_LIST, None);
    let after_toggle = state(&context)["tabList"]["isOpen"].clone();
    run(&context, TAB_LIST, None);
    let closed = run(&context, CLOSE_TAB_LIST, None);

    // Assert
    assert_eq!(after_toggle, false, "DOCWELL-033: a second press closes the list");
    assert_eq!(closed, CommandOutcome::Completed);
    assert_eq!(state(&context)["tabList"]["isOpen"], false, "DOCWELL-033");
    assert_eq!(tabs(&context, &documents), before, "DOCWELL-033: closing the list changes nothing");
}

#[test]
fn tab_list_when_no_document_is_open_should_fail_and_stay_closed() {
    // Arrange
    let context = TestAppContext::single();
    let (documents, _created) = documents(&context).expect("the commands are new");

    // Act
    let outcome = run(&context, TAB_LIST, None);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{outcome:?}");
    assert!(!context.read(|app| documents.read(app).is_tab_list_open()));
}

#[test]
fn close_document_when_the_last_document_closes_should_close_the_tab_list() {
    // Arrange
    let context = TestAppContext::single();
    let (documents, _created) = documents(&context).expect("the commands are new");
    open_all(&context, &["a.txt".to_owned()]);
    run(&context, TAB_LIST, None);

    // Act
    run(&context, CLOSE_DOCUMENT, None);

    // Assert
    assert!(!context.read(|app| documents.read(app).is_tab_list_open()));
}

#[test]
fn choose_from_tab_list_when_run_should_close_the_list_and_activate_the_document() {
    // Arrange
    let context = TestAppContext::single();
    let (documents, _created) = documents(&context).expect("the commands are new");
    open_all(&context, &["a.txt".to_owned(), "b.txt".to_owned(), "c.txt".to_owned()]);
    run(&context, TAB_LIST, None);

    // Act
    let chosen = run(&context, CHOOSE_FROM_TAB_LIST, Some(&file("a.txt")));
    let missing = run(&context, CHOOSE_FROM_TAB_LIST, Some(&file("missing.txt")));

    // Assert
    assert_eq!(chosen, CommandOutcome::Completed);
    assert!(matches!(missing, CommandOutcome::Failed { .. }), "{missing:?}");
    assert_eq!(tabs(&context, &documents), (vec![file("a.txt"), file("b.txt"), file("c.txt")], Some(file("a.txt"))), "DOCWELL-033");
    assert!(!context.read(|app| documents.read(app).is_tab_list_open()), "DOCWELL-033: choosing closes the list");
}

#[test]
fn set_tab_layout_when_run_should_switch_the_layout_and_reject_unknown_ones() {
    // Arrange
    let context = TestAppContext::single();
    let (documents, _created) = documents(&context).expect("the commands are new");
    let initial = context.read(|app| documents.read(app).tab_layout());

    // Act
    let several = run_with(&context, SET_TAB_LAYOUT, &[("layout", "multiple-rows")]);
    let after_several = state(&context)["tabLayout"].clone();
    let unknown = run_with(&context, SET_TAB_LAYOUT, &[("layout", "diagonal")]);
    let after_unknown = context.read(|app| documents.read(app).tab_layout());
    let one = run_with(&context, SET_TAB_LAYOUT, &[("layout", "single-row")]);

    // Assert
    assert_eq!(initial, TabLayout::SingleRow);
    assert_eq!((several, one), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert_eq!(after_several, "multiple-rows", "DOCWELL-034, DOCWELL-038");
    assert!(matches!(unknown, CommandOutcome::Failed { .. }), "{unknown:?}");
    assert_eq!(after_unknown, TabLayout::MultipleRows, "an unknown layout changes nothing");
    assert_eq!(state(&context)["tabLayout"], "single-row");
}

#[test]
fn read_when_tabs_are_pinned_should_list_them_in_pin_order() {
    // Arrange
    let context = TestAppContext::single();
    let (_documents, _created) = documents(&context).expect("the commands are new");
    open_all(&context, &["a.txt".to_owned(), "b.txt".to_owned(), "c.txt".to_owned()]);
    run(&context, PIN_TAB, Some(&file("c.txt")));
    run(&context, PIN_TAB, Some(&file("a.txt")));

    // Act
    let state = state(&context);

    // Assert
    assert_eq!(paths_in(&state["pinned"]), vec![file("c.txt"), file("a.txt")], "DOCWELL-026, DOCWELL-038");
    assert_eq!(paths_in(&state["rows"]), Vec::<PathBuf>::new(), "no strip is drawn headless");
    assert_eq!(state["documents"][0]["isHidden"], false);
    assert_eq!(state["isOverflowHintShown"], false);
}

#[test]
fn render_when_tabs_do_not_fit_in_one_row_should_hide_the_last_ones_and_show_the_hint() {
    // Arrange
    let mut context = TestAppContext::single();
    let (documents, _created) = documents(&context).expect("the commands are new");
    let names = many_names(40);
    open_all(&context, &names);
    run(&context, ACTIVATE_DOCUMENT, names.first().map(|name| file(name)).as_deref());

    // Act
    let mut window = open_window(&mut context, &documents);

    // Assert
    let state = window_state(&mut window);
    let hidden = paths_in(&state["hidden"]);
    let tab_list = window.debug_bounds("document-tab-list").expect("DOCWELL-016: the tab list button is drawn");
    let first = tab_bounds(&mut window, "tab00.txt").expect("the first tab is drawn");
    assert!(!hidden.is_empty(), "DOCWELL-017: some tabs do not fit");
    assert_eq!(hidden.last(), names.last().map(|name| file(name)).as_ref(), "DOCWELL-017: the last tabs are the hidden ones");
    for path in &hidden {
        let name = path.file_name().map_or_default(|name| name.to_string_lossy().into_owned());
        assert!(tab_bounds(&mut window, &name).is_none(), "{name} is hidden, so not drawn");
    }
    assert!(first.right() < tab_list.left(), "DOCWELL-015");
    assert_eq!(state["isOverflowHintShown"], true, "DOCWELL-037");
    assert!(window.debug_bounds("document-tab-overflow-hint").is_some(), "DOCWELL-037: the hint is drawn");
}

#[test]
fn dismiss_tab_overflow_hint_when_run_should_hide_the_hint_for_good() {
    // Arrange
    let mut context = TestAppContext::single();
    let (documents, _created) = documents(&context).expect("the commands are new");
    open_all(&context, &many_names(40));
    let mut window = open_window(&mut context, &documents);
    let hint = window.debug_bounds("document-tab-overflow-hint").expect("the hint shows after the first overflow");

    // Act
    window.simulate_click(hint.center(), Modifiers::none());
    window.run_until_parked();
    run(&context, DISMISS_TAB_OVERFLOW_HINT, None);
    window.run_until_parked();

    // Assert
    assert_eq!(window_state(&mut window)["isOverflowHintShown"], false, "DOCWELL-037");
    assert!(window.debug_bounds("document-tab-overflow-hint").is_none());
}

#[test]
fn render_when_the_wheel_turns_down_over_the_strip_should_show_every_tab_in_rows() {
    // Arrange
    let mut context = TestAppContext::single();
    let (documents, _created) = documents(&context).expect("the commands are new");
    let names = many_names(40);
    open_all(&context, &names);
    for name in ["tab30.txt", "tab10.txt"] {
        run(&context, PIN_TAB, Some(&file(name)));
    }
    let mut window = open_window(&mut context, &documents);
    let first = tab_bounds(&mut window, "tab30.txt").expect("the first pinned tab is drawn");

    // Act
    turn_wheel(&mut window, first.center(), -1.0);

    // Assert
    let state = window_state(&mut window);
    let rows: Vec<Vec<PathBuf>> = state["rows"].as_array().map_or_else(Vec::new, |rows| rows.iter().map(paths_in).collect());
    assert_eq!(state["tabLayout"], "multiple-rows", "DOCWELL-034");
    assert_eq!(paths_in(&state["hidden"]), Vec::<PathBuf>::new(), "DOCWELL-034: every tab shows");
    assert!(rows.len() > 2, "DOCWELL-035: the tabs take several rows");
    assert_eq!(rows.first(), Some(&vec![file("tab30.txt"), file("tab10.txt")]), "DOCWELL-027: the pinned tabs have a row of their own");
    let second_row_first = rows.get(1).and_then(|row| row.first()).and_then(|path| path.file_name()).map_or_default(|name| name.to_string_lossy().into_owned());
    let below = tab_bounds(&mut window, &second_row_first).expect("the second row is drawn");
    assert!(below.top() > first.top(), "DOCWELL-035: rows go down");
    for name in &names {
        assert!(tab_bounds(&mut window, name).is_some(), "DOCWELL-034: {name} is drawn");
    }
    let tab_list = window.debug_bounds("document-tab-list").expect("the tab list button is drawn");
    assert!(tab_list.top() > below.top(), "DOCWELL-035: the buttons sit on the last row");
    assert_eq!(state["isOverflowHintShown"], false, "DOCWELL-037: using the wheel dismisses the hint");
}

#[test]
fn render_when_the_wheel_turns_up_should_return_to_one_row_and_keep_the_active_tab_shown() {
    // Arrange
    let mut context = TestAppContext::single();
    let (documents, _created) = documents(&context).expect("the commands are new");
    let names = many_names(40);
    open_all(&context, &names);
    run(&context, ACTIVATE_DOCUMENT, Some(&file("tab00.txt")));
    let mut window = open_window(&mut context, &documents);
    let first = tab_bounds(&mut window, "tab00.txt").expect("the first tab is drawn");
    turn_wheel(&mut window, first.center(), -1.0);
    let in_rows = tab_bounds(&mut window, "tab35.txt").expect("every tab shows in rows");
    window.simulate_click(in_rows.center(), Modifiers::none());
    window.run_until_parked();

    // Act
    turn_wheel(&mut window, first.center(), 1.0);

    // Assert
    let state = window_state(&mut window);
    assert_eq!(state["tabLayout"], "single-row", "DOCWELL-034");
    assert!(!paths_in(&state["hidden"]).is_empty(), "DOCWELL-017");
    assert!(!paths_in(&state["hidden"]).contains(&file("tab35.txt")), "DOCWELL-036: the active tab stays shown");
    let active = tab_bounds(&mut window, "tab35.txt").expect("DOCWELL-036: the active tab is drawn");
    let tab_list = window.debug_bounds("document-tab-list").expect("the tab list button is drawn");
    assert!(active.right() < tab_list.left() && (active.top() - first.top()).abs() < px(1.0), "DOCWELL-036: in the single row");
}

#[test]
fn render_when_the_tab_list_button_is_clicked_should_drop_the_list_under_it() {
    // Arrange
    let mut context = TestAppContext::single();
    let (documents, _created) = documents(&context).expect("the commands are new");
    open_all(&context, &["b.txt".to_owned(), "c.txt".to_owned(), "a.txt".to_owned()]);
    let mut window = open_window(&mut context, &documents);
    let button = window.debug_bounds("document-tab-list").expect("the tab list button is drawn");

    // Act
    window.simulate_click(button.center(), Modifiers::none());
    window.run_until_parked();

    // Assert
    let row_height = px(Theme::dark().metrics.document_tab_list_row_height.get());
    let panel = window.debug_bounds("document-tab-list-panel").expect("DOCWELL-029: the list is drawn");
    let rows: Vec<Bounds<Pixels>> = ["a.txt", "b.txt", "c.txt"]
        .iter()
        .map(|name| bounds_of(&mut window, format!("document-tab-list-row-{name}")).expect("every document has a row"))
        .collect();
    assert!(window_state(&mut window)["tabList"]["isOpen"] == true, "DOCWELL-016");
    assert!(panel.top() >= button.bottom() && panel.top() - button.bottom() < px(1.0), "DOCWELL-029: the list starts right under the button");
    assert!((panel.right() - button.left()).abs() < px(1.0), "DOCWELL-029: with no room right of the button, at the window's edge, the list opens to its left");
    assert!(rows.windows(2).all(|pair| pair[0].top() < pair[1].top()), "DOCWELL-031: rows sorted by name");
    assert!(rows.iter().all(|row| row.size.height == row_height), "DOCWELL-030: rows are as tall as the theme says");
    assert!(rows.iter().all(|row| panel.top() < row.top() && row.bottom() < panel.bottom()), "DOCWELL-029: the rows are inside the list");
}

#[test]
fn render_when_a_hidden_document_is_chosen_from_the_list_should_bring_its_tab_into_the_strip() {
    // Arrange
    let mut context = TestAppContext::single();
    let (documents, _created) = documents(&context).expect("the commands are new");
    let names = many_names(40);
    open_all(&context, &names);
    run(&context, ACTIVATE_DOCUMENT, Some(&file("tab00.txt")));
    let mut window = open_window(&mut context, &documents);
    let hidden_before = paths_in(&window_state(&mut window)["hidden"]);
    let button = window.debug_bounds("document-tab-list").expect("the tab list button is drawn");
    window.simulate_click(button.center(), Modifiers::none());
    window.run_until_parked();
    let row = window.debug_bounds("document-tab-list-row-tab38.txt").expect("hidden documents have rows too (DOCWELL-031)");

    // Act
    window.simulate_click(row.center(), Modifiers::none());
    window.run_until_parked();

    // Assert
    let state = window_state(&mut window);
    let hidden_after = paths_in(&state["hidden"]);
    assert!(hidden_before.contains(&file("tab38.txt")));
    assert_eq!(state["tabList"]["isOpen"], false, "DOCWELL-033: choosing closes the list");
    assert_eq!(state["active"], file("tab38.txt").to_string_lossy().as_ref(), "DOCWELL-033");
    assert!(!hidden_after.contains(&file("tab38.txt")), "DOCWELL-033: the chosen tab is brought into the strip");
    assert!(tab_bounds(&mut window, "tab38.txt").is_some());
    assert_eq!(hidden_after.len(), hidden_before.len(), "DOCWELL-033: another tab is hidden instead");
    assert!(window.debug_bounds("document-tab-list-panel").is_none());
}

#[test]
fn render_when_the_list_is_open_and_esc_or_a_click_outside_comes_should_close_it() {
    // Arrange
    let mut context = TestAppContext::single();
    let (documents, _created) = documents(&context).expect("the commands are new");
    open_all(&context, &["a.txt".to_owned(), "b.txt".to_owned()]);
    let mut window = open_window(&mut context, &documents);
    let button = window.debug_bounds("document-tab-list").expect("the tab list button is drawn");
    let before = tabs(&context, &documents);

    // Act
    window.simulate_click(button.center(), Modifiers::none());
    window.run_until_parked();
    window.simulate_keystrokes("escape");
    window.run_until_parked();
    let after_escape = window_state(&mut window)["tabList"]["isOpen"].clone();
    window.simulate_click(button.center(), Modifiers::none());
    window.run_until_parked();
    window.simulate_click(point(px(900.0), px(600.0)), Modifiers::none());
    window.run_until_parked();

    // Assert
    assert_eq!(after_escape, false, "DOCWELL-033: Esc closes the list");
    assert_eq!(window_state(&mut window)["tabList"]["isOpen"], false, "DOCWELL-033: a click outside closes the list");
    assert_eq!(tabs(&context, &documents), before, "DOCWELL-033: nothing else changes");
}

#[test]
fn render_when_keys_are_pressed_in_the_list_should_move_the_highlight_and_choose() {
    // Arrange
    let mut context = TestAppContext::single();
    let (documents, _created) = documents(&context).expect("the commands are new");
    open_all(&context, &["apple.txt".to_owned(), "banana.txt".to_owned(), "cherry.txt".to_owned(), "date.txt".to_owned()]);
    run(&context, ACTIVATE_DOCUMENT, Some(&file("apple.txt")));
    let mut window = open_window(&mut context, &documents);
    let button = window.debug_bounds("document-tab-list").expect("the tab list button is drawn");
    window.simulate_click(button.center(), Modifiers::none());
    window.run_until_parked();

    // Act
    window.simulate_keystrokes("down down up c d enter");
    window.run_until_parked();

    // Assert
    assert_eq!(tabs(&context, &documents).1, Some(file("date.txt")), "DOCWELL-032: the keys move the highlight, Enter chooses it");
    assert!(!context.read(|app| documents.read(app).is_tab_list_open()));
}

#[test]
fn render_when_a_tab_is_dragged_along_the_strip_should_move_it() {
    // Arrange
    let mut context = TestAppContext::single();
    let (documents, _created) = documents(&context).expect("the commands are new");
    open_all(&context, &["a.txt".to_owned(), "b.txt".to_owned(), "c.txt".to_owned()]);
    let mut window = open_window(&mut context, &documents);
    let first = tab_bounds(&mut window, "a.txt").expect("the first tab is drawn");
    let last = tab_bounds(&mut window, "c.txt").expect("the last tab is drawn");
    let beyond = point(last.right() - px(2.0), last.center().y);

    // Act
    drag(&mut window, first.center(), point(first.center().x + px(20.0), first.center().y), beyond);

    // Assert
    assert_eq!(tabs(&context, &documents), (vec![file("b.txt"), file("c.txt"), file("a.txt")], Some(file("a.txt"))), "DOCWELL-025: pressed, activated, moved");
}

#[test]
fn render_when_an_unpinned_tab_is_dragged_before_a_pinned_one_should_stop_after_the_pinned_tabs() {
    // Arrange
    let mut context = TestAppContext::single();
    let (documents, _created) = documents(&context).expect("the commands are new");
    open_all(&context, &["a.txt".to_owned(), "b.txt".to_owned(), "c.txt".to_owned()]);
    run(&context, PIN_TAB, Some(&file("a.txt")));
    let mut window = open_window(&mut context, &documents);
    let pinned = tab_bounds(&mut window, "a.txt").expect("the pinned tab is drawn");
    let last = tab_bounds(&mut window, "c.txt").expect("the last tab is drawn");

    // Act
    drag(&mut window, last.center(), point(last.center().x - px(20.0), last.center().y), point(pinned.left() + px(2.0), pinned.center().y));

    // Assert
    assert_eq!(tabs(&context, &documents).0, vec![file("a.txt"), file("c.txt"), file("b.txt")], "DOCWELL-025: the boundary holds");
}

#[test]
fn render_when_esc_is_pressed_during_a_drag_should_put_the_tab_back() {
    // Arrange
    let mut context = TestAppContext::single();
    let (documents, _created) = documents(&context).expect("the commands are new");
    open_all(&context, &["a.txt".to_owned(), "b.txt".to_owned(), "c.txt".to_owned()]);
    let mut window = open_window(&mut context, &documents);
    let first = tab_bounds(&mut window, "a.txt").expect("the first tab is drawn");
    let last = tab_bounds(&mut window, "c.txt").expect("the last tab is drawn");
    window.simulate_mouse_down(first.center(), MouseButton::Left, Modifiers::none());
    window.run_until_parked();
    window.simulate_mouse_move(last.center(), Some(MouseButton::Left), Modifiers::none());
    window.run_until_parked();

    // Act
    window.simulate_keystrokes("escape");
    window.run_until_parked();
    window.simulate_mouse_up(last.center(), MouseButton::Left, Modifiers::none());
    window.run_until_parked();

    // Assert
    assert_eq!(tabs(&context, &documents).0, vec![file("a.txt"), file("b.txt"), file("c.txt")], "DOCWELL-025: Esc puts the tab back");
}

#[test]
fn render_when_a_drag_leaves_the_strip_vertically_should_leave_the_tab_order_alone() {
    // Arrange
    let mut context = TestAppContext::single();
    let (documents, _created) = documents(&context).expect("the commands are new");
    open_all(&context, &["a.txt".to_owned(), "b.txt".to_owned(), "c.txt".to_owned()]);
    let mut window = open_window(&mut context, &documents);
    let first = tab_bounds(&mut window, "a.txt").expect("the first tab is drawn");
    let last = tab_bounds(&mut window, "c.txt").expect("the last tab is drawn");

    // Act
    drag(&mut window, first.center(), last.center(), point(last.center().x, last.center().y + px(200.0)));

    // Assert
    assert_eq!(tabs(&context, &documents).0, vec![file("a.txt"), file("b.txt"), file("c.txt")], "DOCWELL-025: a drag out of the strip does not reorder");
}
