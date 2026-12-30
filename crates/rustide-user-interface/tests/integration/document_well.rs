//! Integration tests for the document well: the document commands run as automation runs them, the
//! `shell.documents` state, the save prompt as a question in the `shell.question` state, and the tab strip drawn in a
//! headless window.

use std::{
    cell::RefCell,
    env,
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::{
    AppContext as _, Bounds, Entity, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, ScrollDelta, ScrollEvent, TestAppContext, TouchPhase,
    VisualTestContext, point, px,
};
use rustide_commands::{CommandArguments, CommandError, CommandId, CommandOrigin, CommandOutcome};
use rustide_theme::Theme;
use rustide_user_interface::{
    ACTIVATE_DOCUMENT, ANSWER_QUESTION, ActiveTheme, CHOOSE_FROM_TAB_LIST, CLOSE_DOCUMENT, CLOSE_TAB_LIST, CommandDispatcher, DISMISS_TAB_OVERFLOW_HINT,
    DocumentEditorFactory, DocumentEntry, DocumentWell, DocumentWellView, KEEP_TAB_OPEN, MOVE_TAB, NEXT_DOCUMENT, OPEN_FILE, PIN_TAB, PREVIOUS_DOCUMENT, SAVE,
    SAVE_ALL, SET_TAB_LAYOUT, SolutionService, StateRegistry, StatusMessage, TAB_LIST, TabLayout, register_document_editor, register_shell_commands, to_color,
};
use rustide_workspace::HostLaunchOptions;
use serde_json::{Value, json};

use crate::{
    asked_questions::{AskedQuestions, DELETE, question_of},
    chosen_settings::{choose, start_with_file},
    fake_document_view::FakeDocumentView,
    file_command_shell::FileCommandShell,
};

/// The setting that gives the pinned tabs a row of their own (DOCWELL-027).
const PINNED_ROW: &str = "document-well.pinned-tabs-have-their-own-row";

/// The setting that lets the mouse wheel switch between one row of tabs and several.
const WHEEL_SWITCHES_ROWS: &str = "document-well.toggle-multiple-rows-with-mouse-wheel";

/// The setting that puts the tab of a new document after all others (DOCWELL-004).
pub(crate) const NEW_TABS_TO_THE_RIGHT: &str = "document-well.insert-new-tabs-to-the-right";

/// File > Exit, named by its identifier.
const EXIT: CommandId = CommandId::new("file.exit");

/// The views the fake editor created, in the order it created them.
pub(crate) type CreatedViews = Rc<RefCell<Vec<Entity<FakeDocumentView>>>>;

/// The solution, the document well the shell's commands work on, and the views its fake editor created.
pub(crate) type Shell = (Entity<SolutionService>, Entity<DocumentWell>, CreatedViews);

/// Sets up the shell's commands over a new document well, with a fake editor registered for `.txt` files.
fn documents(context: &TestAppContext) -> Result<(Entity<DocumentWell>, CreatedViews), CommandError> {
    let (_solution, documents, created) = shell(context, |path| path.extension().is_some_and(|extension| extension == "txt"))?;
    Ok((documents, created))
}

/// Sets up the shell's commands over a new document well, with a fake editor registered for the files `can_open` accepts.
pub(crate) fn shell(context: &TestAppContext, can_open: fn(&Path) -> bool) -> Result<Shell, CommandError> {
    let created: CreatedViews = Rc::default();
    let factory_created = Rc::clone(&created);
    let registered = context.update(|app| {
        app.set_global(ActiveTheme(Theme::dark()));
        app.set_global(StatusMessage::default());
        let solution = app.new(|_| SolutionService::new(HostLaunchOptions::from_environment()));
        let documents = app.new(|_| DocumentWell::new());
        register_shell_commands(app, &solution, &documents).map(|()| (solution, documents))
    });
    let (solution, documents) = registered?;
    context.update(|app| {
        register_document_editor(
            app,
            DocumentEditorFactory {
                id: "fake",
                can_open,
                open: Rc::new(move |path, open_app| {
                    let view = open_app.new(|view_context| FakeDocumentView::new(&path, view_context));
                    factory_created.borrow_mut().push(view.clone());
                    DocumentEntry::new(&view, open_app)
                }),
            },
        );
    });
    Ok((solution, documents, created))
}

/// Returns an absolute path to a file called `name`; the file need not exist.
pub(crate) fn file(name: &str) -> PathBuf {
    env::temp_dir().join(name)
}

/// Runs `command` with `path` as its argument, or with no argument when `path` is `None`.
pub(crate) fn run(context: &TestAppContext, command: CommandId, path: Option<&Path>) -> CommandOutcome {
    let arguments = path.map_or_else(CommandArguments::default, |path| CommandArguments::default().with("path", path.to_string_lossy()));
    context.update(|app| CommandDispatcher::run(command, &arguments, app))
}

/// Runs `command` with the arguments `pairs` of names and values.
pub(crate) fn run_with(context: &TestAppContext, command: CommandId, pairs: &[(&str, &str)]) -> CommandOutcome {
    let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
    context.update(|app| CommandDispatcher::run(command, &arguments, app))
}

/// Opens one document for each name, in order.
fn open_all(context: &TestAppContext, names: &[String]) {
    for name in names {
        run(context, OPEN_FILE, Some(&file(name)));
    }
}

/// Opens one document for each name as [`open_all`] does, with new tabs at the right, so that the tabs stand in the order of `names` (DOCWELL-004).
fn open_left_to_right(context: &TestAppContext, names: &[String]) {
    choose(context, NEW_TABS_TO_THE_RIGHT, json!(true));
    open_all(context, names);
}

/// Returns the names of `count` documents, `tab00.txt` onwards.
pub(crate) fn many_names(count: usize) -> Vec<String> {
    (0..count).map(|index| format!("tab{index:02}.txt")).collect()
}

/// Returns the `shell.documents` state.
pub(crate) fn state(context: &TestAppContext) -> Value {
    context.read(|app| StateRegistry::read(app, "shell.documents")).unwrap_or_default()
}

/// Returns the `shell.documents` state, read in a window.
pub(crate) fn window_state(window: &mut VisualTestContext) -> Value {
    window.update(|_, app| StateRegistry::read(app, "shell.documents")).unwrap_or_default()
}

/// Returns the paths listed in `value`, a JSON array of path texts.
pub(crate) fn paths_in(value: &Value) -> Vec<PathBuf> {
    value.as_array().map_or_else(Vec::new, |paths| paths.iter().filter_map(Value::as_str).map(PathBuf::from).collect())
}

/// Opens a window showing the tab strip of `documents`, and lets it draw until it settles.
pub(crate) fn open_window(context: &mut TestAppContext, documents: &Entity<DocumentWell>) -> VisualTestContext {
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
pub(crate) fn bounds_of(window: &mut VisualTestContext, selector: String) -> Option<Bounds<Pixels>> {
    window.debug_bounds(Box::leak(selector.into_boxed_str()))
}

/// Returns where the tab of the document called `name` is drawn, if it is.
pub(crate) fn tab_bounds(window: &mut VisualTestContext, name: &str) -> Option<Bounds<Pixels>> {
    bounds_of(window, format!("document-tab-{name}"))
}

/// Returns the open question as the `shell.question` state shows it, `null` when none is open, or `None` when no such state is registered.
fn save_prompt(context: &TestAppContext) -> Option<Value> {
    let state = context.read(|app| StateRegistry::read(app, "shell.question"))?;
    let is_open = state.get("id").is_some_and(|id| !id.is_null());
    Some(if is_open { state } else { Value::Null })
}

/// Answers the open question with `answer`.
fn answer_save_prompt(context: &TestAppContext, answer: &str) -> CommandOutcome {
    let number = save_prompt(context).as_ref().and_then(|prompt| prompt.get("id")).map_or_default(Value::to_string);
    run_with(context, ANSWER_QUESTION, &[("question", &number), ("answer", answer)])
}

/// Returns the ids of the answers that the save prompt state `prompt` offers, in its order, and those of the default and the way out.
fn prompt_answers(prompt: &Value) -> (Vec<&str>, Vec<&str>, Vec<&str>) {
    let answers: Vec<&Value> = prompt.get("answers").and_then(Value::as_array).into_iter().flatten().collect();
    let is = |answer: &Value, name: &str| answer.get(name) == Some(&Value::Bool(true));
    let ids_where =
        |is_wanted: &dyn Fn(&Value) -> bool| answers.iter().filter(|answer| is_wanted(answer)).filter_map(|answer| answer.get("id")?.as_str()).collect();
    (ids_where(&|_| true), ids_where(&|answer| is(answer, "isDefault")), ids_where(&|answer| is(answer, "isWayOut")))
}

/// Returns the paths and the texts of the items the save prompt state `prompt` lists, in its order.
fn prompt_items(prompt: &Value) -> Vec<(PathBuf, String)> {
    prompt.get("items").and_then(Value::as_array).map_or_else(Vec::new, |items| {
        items
            .iter()
            .map(|item| {
                let path = item.get("path").and_then(Value::as_str).map_or_else(PathBuf::new, PathBuf::from);
                (path, item.get("text").and_then(Value::as_str).unwrap_or_default().to_owned())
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
    assert_eq!(tabs(&context, &documents), (vec![file("b.txt"), file("a.txt")], Some(file("a.txt"))), "opening an open file activates its tab");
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

/// Covers DOCWELL-004: a new tab goes to the left end whichever tab is active, and opening an open file moves nothing.
#[test]
fn open_file_when_documents_are_open_should_put_the_new_tab_first_and_leave_the_others_in_order() {
    // Arrange
    let context = TestAppContext::single();
    let (documents, _created) = documents(&context).expect("the commands are new");
    for name in ["a.txt", "b.txt"] {
        run(&context, OPEN_FILE, Some(&file(name)));
    }
    run(&context, ACTIVATE_DOCUMENT, Some(&file("a.txt")));

    // Act
    run(&context, OPEN_FILE, Some(&file("c.txt")));
    let after_new = tabs(&context, &documents);
    run(&context, OPEN_FILE, Some(&file("b.txt")));

    // Assert
    let order = vec![file("c.txt"), file("b.txt"), file("a.txt")];
    assert_eq!(after_new, (order.clone(), Some(file("c.txt"))));
    assert_eq!(tabs(&context, &documents), (order, Some(file("b.txt"))), "a file that is open already keeps its place");
}

/// Covers DOCWELL-004 and DOCWELL-026: with pinned tabs a new one takes the first place after them, for a person and for an agent.
#[test]
fn open_file_when_tabs_are_pinned_should_put_the_new_tab_right_after_them_for_everyone() {
    for origin in [CommandOrigin::User, CommandOrigin::Agent(None)] {
        // Arrange
        let shell = FileCommandShell::new().expect("the shell can be set up");
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        shell.open_solution_in(folder.path()).expect("the solution can be written");
        let in_solution = |name: &str| folder.path().join(name);
        let [first, second, third] = ["a.txt", "b.txt", "c.txt"].map(|name| shell.open(&in_solution(name).to_string_lossy()));
        for pinned in [&first, &second] {
            run(&shell.context, PIN_TAB, Some(pinned));
        }
        let new = in_solution("d.txt");
        let arguments = CommandArguments::default().with("path", new.to_string_lossy());

        // Act
        let outcome =
            shell.context.update(|app| CommandDispatcher::run_for(app, origin, |origin_app| CommandDispatcher::run(OPEN_FILE, &arguments, origin_app)));

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "{origin:?}");
        assert_eq!(shell.tabs().0, [first, second, new, third], "{origin:?}");
    }
}

/// Covers the setting of DOCWELL-004: it counts for the documents opened from then on, and moves no tab that is there.
#[test]
fn open_file_when_new_tabs_go_to_the_right_should_put_the_new_tab_last() {
    // Arrange
    let context = TestAppContext::single();
    let (documents, _created) = documents(&context).expect("the commands are new");
    let open = |name: &str| run(&context, OPEN_FILE, Some(&file(name)));
    let order = || tabs(&context, &documents).0;
    open("a.txt");
    open("b.txt");
    run(&context, PIN_TAB, Some(&file("a.txt")));

    // Act
    choose(&context, NEW_TABS_TO_THE_RIGHT, json!(true));
    let after_switching_on = order();
    open("c.txt");
    open("d.txt");
    let while_on = order();
    choose(&context, NEW_TABS_TO_THE_RIGHT, json!(false));
    open("e.txt");

    // Assert
    assert_eq!(after_switching_on, vec![file("a.txt"), file("b.txt")], "the setting moves nothing");
    assert_eq!(while_on, vec![file("a.txt"), file("b.txt"), file("c.txt"), file("d.txt")]);
    assert_eq!(order(), vec![file("a.txt"), file("e.txt"), file("b.txt"), file("c.txt"), file("d.txt")], "off again, the pinned tab stays before the new one");
}

/// Covers the setting of DOCWELL-004 and ADR 0004: what the settings file says counts, unless it is neither on nor off.
#[test]
fn open_file_when_the_settings_file_says_where_new_tabs_go_should_follow_it() {
    // Arrange
    let cases = [("on", json!(true), true), ("off", json!(false), false), ("a word", json!("true"), false), ("nothing", Value::Null, false)];

    for (case, value, is_last) in cases {
        let context = TestAppContext::single();
        let _folder = start_with_file(&context, &json!({ NEW_TABS_TO_THE_RIGHT: value })).expect("the settings file can be written");
        let (documents, _created) = documents(&context).expect("the commands are new");
        run(&context, OPEN_FILE, Some(&file("a.txt")));

        // Act
        run(&context, OPEN_FILE, Some(&file("b.txt")));

        // Assert
        let expected = if is_last { ["a.txt", "b.txt"] } else { ["b.txt", "a.txt"] };
        assert_eq!(tabs(&context, &documents).0, expected.map(file), "case: {case}");
    }
}

/// Covers DOCWELL-004 and DOCWELL-017: the tab of a new document shows also when the tabs have no room for one more.
#[test]
fn open_file_when_the_strip_is_full_should_show_the_new_tab_first() {
    // Arrange
    let mut context = TestAppContext::single();
    let (documents, _created) = documents(&context).expect("the commands are new");
    open_all(&context, &many_names(40));
    let mut window = open_window(&mut context, &documents);

    // Act
    run(&context, OPEN_FILE, Some(&file("new.txt")));
    window.run_until_parked();

    // Assert
    let state = window_state(&mut window);
    assert!(!paths_in(&state["hidden"]).is_empty(), "some tabs have no room");
    assert_eq!(row_names(&state).first().and_then(|row| row.first()).map(String::as_str), Some("new.txt"));
}

#[test]
fn close_document_when_the_active_document_closes_should_activate_the_one_active_before() {
    // Arrange
    let context = TestAppContext::single();
    let (documents, _created) = documents(&context).expect("the commands are new");
    open_left_to_right(&context, &["a.txt", "b.txt", "c.txt"].map(str::to_owned));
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
    open_left_to_right(&context, &["a.txt", "b.txt", "c.txt"].map(str::to_owned));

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
    open_left_to_right(&context, &["a.txt", "b.txt", "c.txt"].map(str::to_owned));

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
    open_left_to_right(&context, &["a.txt".to_owned(), "b.txt".to_owned()]);
    change(&context, &created, "a.txt");

    // Act
    let outcome = run(&context, CLOSE_DOCUMENT, Some(&file("a.txt")));

    // Assert
    assert!(matches!(outcome, CommandOutcome::Asked { .. }), "{outcome:?}");
    assert_eq!(tabs(&context, &documents).0, vec![file("a.txt"), file("b.txt")], "the document closed although it had unsaved changes");
    let prompt = save_prompt(&context).unwrap_or_default();
    assert_eq!(prompt_items(&prompt), vec![(file("a.txt"), "a.txt*".to_owned())], "the prompt lists the changed document, its name followed by *: {prompt}");
    assert_eq!(prompt["kind"], "documents.save-changes", "{prompt}");
    assert_eq!(prompt_answers(&prompt), (vec!["save", "dont-save", "cancel"], vec!["save"], vec!["cancel"]), "Save is the default button: {prompt}");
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
    let outcome = answer_save_prompt(&context, "save");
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
    let outcome = answer_save_prompt(&context, "dont-save");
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
    open_left_to_right(&context, &["a.txt".to_owned(), "b.txt".to_owned()]);
    change(&context, &created, "a.txt");
    run(&context, CLOSE_DOCUMENT, Some(&file("a.txt")));

    // Act
    let outcome = answer_save_prompt(&context, "cancel");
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
    let outcome = run_with(&context, ANSWER_QUESTION, &[("question", "1"), ("answer", "save")]);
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
    open_left_to_right(&context, &["a.txt".to_owned(), "b.txt".to_owned()]);
    change(&context, &created, "a.txt");
    run(&context, CLOSE_DOCUMENT, Some(&file("a.txt")));
    let prompt_before = save_prompt(&context);
    let number = prompt_before.as_ref().map_or_default(|prompt| prompt["id"].to_string());
    let cases: [(&str, &[(&str, &str)]); 5] = [
        ("an answer that is not one of the three", &[("question", &number), ("answer", "maybe")]),
        ("an empty answer", &[("question", &number), ("answer", "")]),
        ("an answer in capitals", &[("question", &number), ("answer", "SAVE")]),
        ("no answer", &[("question", &number)]),
        ("an answer without the number of the question", &[("answer", "save")]),
    ];

    for (case, arguments) in cases {
        // Act
        let outcome = run_with(&context, ANSWER_QUESTION, arguments);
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
    open_left_to_right(&context, &["a.txt".to_owned(), "b.txt".to_owned()]);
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

/// Covers QUESTION-036 and COMPARE-108: behind a question that is not about documents one without unsaved changes closes, and one that would have to ask does
/// not.
#[test]
fn close_document_when_another_question_is_open_should_close_only_what_needs_no_question() {
    // Arrange
    let context = TestAppContext::single();
    let (documents, created) = documents(&context).expect("the commands are new");
    open_left_to_right(&context, &["a.txt".to_owned(), "b.txt".to_owned()]);
    change(&context, &created, "a.txt");
    let asked = AskedQuestions::with_kinds(&context).expect("the kinds are new");
    context.update(|app| asked.ask("it", question_of(&DELETE), app)).expect("no question is open");

    // Act
    let changed = run(&context, CLOSE_DOCUMENT, Some(&file("a.txt")));
    let unchanged = run(&context, CLOSE_DOCUMENT, Some(&file("b.txt")));
    context.run_until_parked();

    // Assert
    assert!(matches!(changed, CommandOutcome::Failed { .. }), "{changed:?}");
    assert_eq!(unchanged, CommandOutcome::Completed);
    assert_eq!(tabs(&context, &documents).0, vec![file("a.txt")]);
    assert_eq!(saves_and_dirty(&context, &created, "a.txt"), Some((0, true)), "its changes stay");
}

/// Covers EDITOR-121.
#[test]
fn exit_when_two_documents_have_unsaved_changes_should_open_the_prompt_listing_both_in_tab_order() {
    // Arrange
    let context = TestAppContext::single();
    let (documents, created) = documents(&context).expect("the commands are new");
    open_left_to_right(&context, &["a.txt".to_owned(), "b.txt".to_owned(), "c.txt".to_owned()]);
    run(&context, PIN_TAB, Some(&file("c.txt")));
    run(&context, ACTIVATE_DOCUMENT, Some(&file("b.txt")));
    change(&context, &created, "a.txt");
    change(&context, &created, "c.txt");

    // Act
    let outcome = run(&context, EXIT, None);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Asked { .. }), "{outcome:?}");
    let prompt = save_prompt(&context).unwrap_or_default();
    assert_eq!(
        prompt_items(&prompt),
        vec![(file("c.txt"), "c.txt*".to_owned()), (file("a.txt"), "a.txt*".to_owned())],
        "the changed documents, in tab order (the pinned c.txt first): {prompt}"
    );
    assert_eq!(prompt["kind"], "documents.save-changes-before-exit", "QUESTION-062: {prompt}");
    assert_eq!(prompt_answers(&prompt), (vec!["save", "dont-save", "cancel"], vec!["save"], vec!["cancel"]), "{prompt}");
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
    open_left_to_right(&context, &["a.txt".to_owned(), "b.txt".to_owned()]);
    change(&context, &created, "a.txt");
    change(&context, &created, "b.txt");
    run(&context, EXIT, None);
    let prompt_before = save_prompt(&context).unwrap_or_default();

    // Act
    let outcome = answer_save_prompt(&context, "cancel");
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
    open_left_to_right(&context, &["a.txt".to_owned(), "b.txt".to_owned()]);
    change(&context, &created, "a.txt");
    if let Some(view) = view_named(&context, &created, "a.txt") {
        context.update(|app| view.update(app, |fake, _| fake.save_outcome = Err("the disk is full".to_owned())));
    }
    run(&context, CLOSE_DOCUMENT, Some(&file("a.txt")));
    let message_before = context.read(StatusMessage::text);

    // Act
    let outcome = answer_save_prompt(&context, "save");
    context.run_until_parked();

    // Assert
    assert!(!matches!(outcome, CommandOutcome::Unknown | CommandOutcome::NotImplemented { .. }), "{outcome:?}");
    assert_eq!(tabs(&context, &documents).0, vec![file("a.txt"), file("b.txt")], "the document closed although its save failed");
    assert_eq!(saves_and_dirty(&context, &created, "a.txt"), Some((1, true)), "the save was tried and the document is still changed");
    let message = context.read(StatusMessage::text);
    assert_ne!(message, message_before, "the status bar changed");
    assert!(message.contains("the disk is full"), "the status bar says why: {message}");
}

/// Covers QUESTION-001, QUESTION-011 and EDITOR-121: the save prompt keeps its look and texts as a question, before closing and before exiting.
#[test]
fn close_document_and_exit_when_there_are_unsaved_changes_should_ask_in_the_words_of_the_save_prompt() {
    for (command, path) in [(CLOSE_DOCUMENT, Some(file("a.txt"))), (EXIT, None)] {
        // Arrange
        let context = TestAppContext::single();
        let (_documents, created) = documents(&context).expect("the commands are new");
        open_all(&context, &["a.txt".to_owned()]);
        change(&context, &created, "a.txt");

        // Act
        run(&context, command, path.as_deref());

        // Assert
        let prompt = save_prompt(&context).unwrap_or_default();
        assert_eq!(prompt["title"], "Rustide", "{command}");
        assert_eq!(prompt["question"], "Do you want to save the changes to these items?", "{command}");
        assert_eq!((&prompt["note"], &prompt["isUserOnly"]), (&Value::Null, &Value::Bool(false)), "{command}");
        let labels: Vec<Option<&str>> = prompt["answers"].as_array().into_iter().flatten().map(|answer| answer["label"].as_str()).collect();
        assert_eq!(labels, [Some("Save"), Some("Don't Save"), Some("Cancel")], "{command}");
        assert_eq!(prompt["items"][0]["detail"], Value::Null, "{command}: a name that is alone in the list stands alone");
    }
}

/// Covers QUESTION-062: what follows from the answer counts too, so every answer before exiting that goes on needs Exit Rustide.
#[test]
fn close_document_and_exit_when_there_are_unsaved_changes_should_name_the_permissions_of_each_answer() {
    // Arrange
    let cases: [(CommandId, [&[&str]; 3]); 2] =
        [(CLOSE_DOCUMENT, [&[], &["Discard Unsaved Work"], &[]]), (EXIT, [&["Exit Rustide"], &["Discard Unsaved Work", "Exit Rustide"], &[]])];

    for (command, expected) in cases {
        let context = TestAppContext::single();
        let (_documents, created) = documents(&context).expect("the commands are new");
        open_all(&context, &["a.txt".to_owned()]);
        change(&context, &created, "a.txt");

        // Act
        run(&context, command, None);

        // Assert
        let prompt = save_prompt(&context).unwrap_or_default();
        let permissions: Vec<Vec<&str>> = prompt["answers"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|answer| answer["permissions"].as_array().into_iter().flatten().filter_map(Value::as_str).collect())
            .collect();
        assert_eq!(permissions, expected, "{command}");
    }
}

/// Covers QUESTION-013: the folder tells documents with the same name apart.
#[test]
fn exit_when_two_changed_documents_have_the_same_name_should_tell_them_apart_by_their_folders() {
    // Arrange
    let context = TestAppContext::single();
    let (_documents, created) = documents(&context).expect("the commands are new");
    let (first, second) = (Path::new("first").join("a.txt"), Path::new("second").join("a.txt"));
    let names = [first.to_string_lossy().into_owned(), second.to_string_lossy().into_owned(), "b.txt".to_owned()];
    open_left_to_right(&context, &names);
    for name in &names {
        change(&context, &created, name);
    }

    // Act
    run(&context, EXIT, None);

    // Assert
    let prompt = save_prompt(&context).unwrap_or_default();
    let details: Vec<Option<&str>> = (0..3).map(|index| prompt["items"][index]["detail"].as_str()).collect();
    assert!(details[0].is_some_and(|detail| detail.contains("first")) && details[1].is_some_and(|detail| detail.contains("second")), "{prompt}");
    assert_eq!(details[2], None, "{prompt}");
}

/// Covers QUESTION-022 and EDITOR-121: a document that got unsaved changes while the prompt before exiting was open has not been asked about, so no answer may
/// lose it or go on without it.
#[test]
fn answer_question_when_another_document_was_changed_before_exiting_should_ask_again_with_both() {
    for answer in ["dont-save", "save"] {
        // Arrange
        let context = TestAppContext::single();
        let (documents, created) = documents(&context).expect("the commands are new");
        open_left_to_right(&context, &["a.txt".to_owned(), "b.txt".to_owned()]);
        change(&context, &created, "a.txt");
        run(&context, EXIT, None);
        let number = save_prompt(&context).unwrap_or_default()["id"].as_u64();
        change(&context, &created, "b.txt");

        // Act
        let outcome = answer_save_prompt(&context, answer);
        context.run_until_parked();

        // Assert
        let prompt = save_prompt(&context).unwrap_or_default();
        assert_eq!(Some(outcome), prompt["id"].as_u64().map(|question| CommandOutcome::Asked { question }), "{answer}");
        assert!(prompt["id"].as_u64() > number, "{answer}: it is a new question: {prompt}");
        assert_eq!(prompt_items(&prompt), vec![(file("a.txt"), "a.txt*".to_owned()), (file("b.txt"), "b.txt*".to_owned())], "{answer}");
        assert_eq!(tabs(&context, &documents).0, vec![file("a.txt"), file("b.txt")], "{answer}: nothing closes");
        for name in ["a.txt", "b.txt"] {
            assert_eq!(saves_and_dirty(&context, &created, name), Some((0, true)), "{answer}: {name} is neither saved nor lost");
        }
        assert_eq!(answer_save_prompt(&context, "cancel"), CommandOutcome::Completed, "{answer}: Cancel never needs a second question");
        assert_eq!(save_prompt(&context), Some(Value::Null), "{answer}");
    }
}

/// Covers QUESTION-051 and the edge case of a computer that shuts down: nothing is saved or closed without an answer.
#[test]
fn close_document_when_rustide_exits_before_the_answer_should_keep_the_document_open_and_changed() {
    // Arrange
    let context = TestAppContext::single();
    let (documents, created) = documents(&context).expect("the commands are new");
    open_all(&context, &["a.txt".to_owned()]);
    change(&context, &created, "a.txt");
    let outcome = run(&context, CLOSE_DOCUMENT, None);

    // Act
    context.quit();

    // Assert
    assert!(matches!(outcome, CommandOutcome::Asked { .. }), "{outcome:?}");
    assert_eq!(tabs(&context, &documents).0, vec![file("a.txt")]);
    assert_eq!(saves_and_dirty(&context, &created, "a.txt"), Some((0, true)));
    assert_eq!(save_prompt(&context), Some(Value::Null), "the question is gone");
}

#[test]
fn read_when_documents_are_open_should_show_each_one_with_its_editor_state() {
    // Arrange
    let context = TestAppContext::single();
    let (_documents, created) = documents(&context).expect("the commands are new");
    choose(&context, NEW_TABS_TO_THE_RIGHT, json!(true));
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
    choose(&context, NEW_TABS_TO_THE_RIGHT, json!(true));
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
    open_left_to_right(&context, &["a.txt".to_owned(), "b.txt".to_owned(), "c.txt".to_owned(), "d.txt".to_owned()]);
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
    open_left_to_right(&context, &["a.txt".to_owned(), "b.txt".to_owned(), "c.txt".to_owned()]);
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
    let (_documents, _created) = documents(&context).expect("the commands are new");
    let initial = context.read(DocumentWell::tab_layout);

    // Act
    let several = run_with(&context, SET_TAB_LAYOUT, &[("layout", "multiple-rows")]);
    let after_several = state(&context)["tabLayout"].clone();
    let unknown = run_with(&context, SET_TAB_LAYOUT, &[("layout", "diagonal")]);
    let after_unknown = context.read(DocumentWell::tab_layout);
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
    open_left_to_right(&context, &names);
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
    choose(&context, PINNED_ROW, json!(true));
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

/// Covers DOCWELL-062: while the setting is off, the wheel over the strip changes nothing, and no hint tells of it.
#[test]
fn render_when_the_wheel_does_not_switch_the_rows_should_stay_in_one_row_without_a_hint() {
    // Arrange
    let mut context = TestAppContext::single();
    let (documents, _created) = documents(&context).expect("the commands are new");
    choose(&context, WHEEL_SWITCHES_ROWS, json!(false));
    open_all(&context, &many_names(40));
    let mut window = open_window(&mut context, &documents);
    let hidden_at_first = paths_in(&window_state(&mut window)["hidden"]);
    let button = window.debug_bounds("document-tab-list").expect("the tab list button is drawn");

    // Act
    turn_wheel(&mut window, button.center(), -1.0);

    // Assert
    let state = window_state(&mut window);
    assert!(!hidden_at_first.is_empty(), "the tabs do not fit in one row");
    assert_eq!((&state["tabLayout"], paths_in(&state["hidden"])), (&json!("single-row"), hidden_at_first));
    assert_eq!(state["isOverflowHintShown"], false);
}

/// Covers DOCWELL-062: the hint that shows goes away when the wheel is told not to switch the rows.
#[test]
fn render_when_the_wheel_is_switched_off_while_the_hint_shows_should_hide_the_hint() {
    // Arrange
    let mut context = TestAppContext::single();
    let (documents, _created) = documents(&context).expect("the commands are new");
    open_all(&context, &many_names(40));
    let mut window = open_window(&mut context, &documents);
    let is_shown_at_first = window_state(&mut window)["isOverflowHintShown"].clone();

    // Act
    choose(&context, WHEEL_SWITCHES_ROWS, json!(false));
    window.run_until_parked();

    // Assert
    assert_eq!((is_shown_at_first, &window_state(&mut window)["isOverflowHintShown"]), (json!(true), &json!(false)));
}

/// Returns the rows of tabs in the documents state `state`, each with the names of its files.
fn row_names(state: &Value) -> Vec<Vec<String>> {
    let name = |path: PathBuf| path.file_name().map_or_default(|name| name.to_string_lossy().into_owned());
    state["rows"].as_array().map_or_else(Vec::new, |rows| rows.iter().map(|row| paths_in(row).into_iter().map(name).collect()).collect())
}

/// Opens `count` documents, whose tabs stand in the order of their names, pins those called `pinned` in this order, and shows them in a window.
///
/// # Errors
///
/// Returns why the shell's commands could not be registered.
fn open_with_pinned(context: &mut TestAppContext, count: usize, pinned: &[&str]) -> Result<VisualTestContext, CommandError> {
    let (documents, _created) = documents(context)?;
    open_left_to_right(context, &many_names(count));
    for name in pinned {
        run(context, PIN_TAB, Some(&file(name)));
    }
    run(context, ACTIVATE_DOCUMENT, Some(&file("tab00.txt")));
    Ok(open_window(context, &documents))
}

/// Covers DOCWELL-026, DOCWELL-027 and DOCWELL-035 with the default: the unpinned tabs follow the pinned ones in the same row, also in several rows.
#[test]
fn render_when_tabs_are_pinned_should_start_the_first_row_with_them_and_go_on_with_the_others() {
    // Arrange
    let mut context = TestAppContext::single();

    // Act
    let mut window = open_with_pinned(&mut context, 40, &["tab30.txt", "tab10.txt"]).expect("the commands are new");
    let one_row = row_names(&window_state(&mut window));
    let pinned = tab_bounds(&mut window, "tab30.txt").expect("the first pinned tab is drawn");
    turn_wheel(&mut window, pinned.center(), -1.0);
    let several_rows = row_names(&window_state(&mut window));

    // Assert
    let start = ["tab30.txt", "tab10.txt", "tab00.txt", "tab01.txt"];
    assert_eq!(one_row.len(), 1, "DOCWELL-027: one row: {one_row:?}");
    assert!(one_row[0].starts_with(&start.map(str::to_owned)), "DOCWELL-026, in one row: {one_row:?}");
    assert!(several_rows.len() > 1, "DOCWELL-035: several rows: {several_rows:?}");
    assert!(several_rows[0].starts_with(&start.map(str::to_owned)), "DOCWELL-027, in several rows: {several_rows:?}");
    let next = tab_bounds(&mut window, "tab00.txt").expect("the first unpinned tab is drawn");
    let last_pinned = tab_bounds(&mut window, "tab10.txt").expect("the last pinned tab is drawn");
    assert!(next.top() == last_pinned.top() && next.left() > last_pinned.right(), "DOCWELL-027: right after the pinned ones");
}

/// Covers DOCWELL-027 with the setting on and one row: the pinned tabs stand above the unpinned ones, the buttons at the end of the lower row.
#[test]
fn render_when_pinned_tabs_get_their_own_row_should_show_it_at_once_above_the_single_row() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut window = open_with_pinned(&mut context, 40, &["tab30.txt", "tab10.txt"]).expect("the commands are new");
    let hidden_before = paths_in(&window_state(&mut window)["hidden"]).len();

    // Act
    choose(&context, PINNED_ROW, json!(true));

    // Assert
    let state = window_state(&mut window);
    let rows = row_names(&state);
    assert_eq!(state["tabLayout"], "single-row", "the setting does not switch to several rows");
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert_eq!(rows[0], ["tab30.txt", "tab10.txt"], "the pinned tabs, in pin order");
    assert!(rows[1].starts_with(&["tab00.txt".to_owned(), "tab01.txt".to_owned()]), "{rows:?}");
    let hidden = paths_in(&state["hidden"]).len();
    assert!(0 < hidden && hidden < hidden_before, "the unpinned tabs have the room of the pinned ones too: {hidden_before} hidden, then {hidden}");
    let pinned = tab_bounds(&mut window, "tab30.txt").expect("the pinned tab is drawn");
    let unpinned = tab_bounds(&mut window, "tab00.txt").expect("the unpinned tab is drawn");
    let buttons = bounds_of(&mut window, "document-tab-list".to_owned()).expect("the tab list button is drawn");
    assert!(pinned.bottom() <= unpinned.top() && pinned.left() == unpinned.left(), "the rows go down: {pinned:?}, {unpinned:?}");
    assert!(buttons.top() >= unpinned.top(), "DOCWELL-015: the buttons are at the end of the last row");
    choose(&context, PINNED_ROW, json!(false));
    assert_eq!(row_names(&window_state(&mut window)).len(), 1, "off again, there is one row at once");
}

/// Covers DOCWELL-027 and DOCWELL-037: the second row is not an overflow, so the hint about the mouse wheel does not show, and without pinned or without
/// unpinned tabs there is no second row.
#[test]
fn render_when_pinned_tabs_have_their_own_row_and_all_fit_should_hide_nothing_and_show_no_hint() {
    // Arrange
    let mut context = TestAppContext::single();
    choose(&context, PINNED_ROW, json!(true));

    // Act
    let mut window = open_with_pinned(&mut context, 3, &["tab02.txt"]).expect("the commands are new");
    let one_pinned = window_state(&mut window);
    run(&context, PIN_TAB, Some(&file("tab02.txt")));
    window.run_until_parked();
    let none_pinned = window_state(&mut window);
    for name in ["tab01.txt", "tab02.txt", "tab00.txt"] {
        run(&context, PIN_TAB, Some(&file(name)));
    }
    window.run_until_parked();
    let all_pinned = window_state(&mut window);

    // Assert
    assert_eq!(row_names(&one_pinned), [vec!["tab02.txt"], vec!["tab00.txt", "tab01.txt"]]);
    assert_eq!(row_names(&none_pinned), [["tab02.txt", "tab00.txt", "tab01.txt"]], "no pinned tabs, no row for them");
    assert_eq!(row_names(&all_pinned), [["tab01.txt", "tab02.txt", "tab00.txt"]], "no unpinned tabs, no empty row");
    for (case, state) in [("one pinned", &one_pinned), ("none pinned", &none_pinned), ("all pinned", &all_pinned)] {
        assert_eq!(state["isOverflowHintShown"], false, "DOCWELL-037: nothing overflows, {case}");
        assert_eq!(paths_in(&state["hidden"]), Vec::<PathBuf>::new(), "{case}");
    }
    assert!(window.debug_bounds("document-tab-overflow-hint").is_none(), "DOCWELL-037");
    assert!(window.debug_bounds("document-tab-list").is_some(), "DOCWELL-015: the buttons are there when every tab is pinned");
}

/// Covers DOCWELL-027, DOCWELL-033 and DOCWELL-036: more pinned tabs than fit hide their last ones, which the tab list brings back, and a hidden unpinned tab
/// that becomes active takes a place among the unpinned ones.
#[test]
fn render_when_the_pinned_row_overflows_should_hide_the_last_pinned_tabs_and_bring_back_a_chosen_one() {
    // Arrange
    let mut context = TestAppContext::single();
    choose(&context, PINNED_ROW, json!(true));
    let names = many_names(80);
    let pinned: Vec<&str> = names.iter().skip(40).map(String::as_str).collect();
    let mut window = open_with_pinned(&mut context, 80, &pinned).expect("the commands are new");
    let before = window_state(&mut window);
    let hidden_before = paths_in(&before["hidden"]);

    // Act
    run(&context, CHOOSE_FROM_TAB_LIST, Some(&file("tab38.txt")));
    window.run_until_parked();
    let with_unpinned = window_state(&mut window);
    run(&context, CHOOSE_FROM_TAB_LIST, Some(&file("tab79.txt")));
    window.run_until_parked();
    let with_pinned = window_state(&mut window);

    // Assert
    let rows = row_names(&before);
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert_eq!(rows[0], pinned[..rows[0].len()], "the first pinned tabs are shown");
    assert!(hidden_before.contains(&file("tab79.txt")) && hidden_before.contains(&file("tab38.txt")), "both rows hide their last tabs: {hidden_before:?}");
    for (case, state, chosen, row) in [("unpinned", &with_unpinned, "tab38.txt", 1), ("pinned", &with_pinned, "tab79.txt", 0)] {
        let rows_now = row_names(state);
        assert_eq!(rows_now.len(), 2, "{case}: {rows_now:?}");
        assert!(rows_now[row].contains(&chosen.to_owned()), "DOCWELL-033, {case}: the chosen tab shows in its row: {rows_now:?}");
        assert!(rows_now[0].iter().all(|name| pinned.contains(&name.as_str())), "{case}: only pinned tabs are in their row: {rows_now:?}");
        assert!(rows_now[1].iter().all(|name| !pinned.contains(&name.as_str())), "{case}: no pinned tab is below: {rows_now:?}");
        assert_eq!(paths_in(&state["hidden"]).len(), hidden_before.len(), "DOCWELL-033, {case}: another tab is hidden instead");
        let are_pinned: Vec<bool> =
            state["documents"].as_array().map_or_else(Vec::new, |all| all.iter().map(|document| document["isPinned"] == true).collect());
        assert!(are_pinned.is_sorted_by(|left, right| left >= right), "DOCWELL-026, {case}: the pinned tabs stay before the others");
    }
}

/// Covers DOCWELL-027 and ADR 0004: what the settings file says counts, unless it is neither on nor off.
#[test]
fn render_when_the_settings_file_says_whether_pinned_tabs_have_their_own_row_should_follow_it() {
    // Arrange
    let cases = [("on", json!(true), 2), ("off", json!(false), 1), ("a word", json!("true"), 1), ("a number", json!(1), 1), ("nothing", Value::Null, 1)];

    for (case, value, row_count) in cases {
        let mut context = TestAppContext::single();
        let _folder = start_with_file(&context, &json!({ PINNED_ROW: value })).expect("the settings file can be written");

        // Act
        let mut window = open_with_pinned(&mut context, 4, &["tab03.txt"]).expect("the commands are new");

        // Assert
        assert_eq!(row_names(&window_state(&mut window)).len(), row_count, "case: {case}");
    }
}

#[test]
fn render_when_the_wheel_turns_up_should_return_to_one_row_and_keep_the_active_tab_shown() {
    // Arrange
    let mut context = TestAppContext::single();
    let (documents, _created) = documents(&context).expect("the commands are new");
    let names = many_names(40);
    open_left_to_right(&context, &names);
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

/// Covers DOCWELL-030: a document can have a glyph of its own, and any other has that of its kind of file.
#[test]
fn render_when_a_document_has_an_icon_of_its_own_should_draw_it_in_its_row_of_the_list() {
    // Arrange
    let mut context = TestAppContext::single();
    let (documents, created) = documents(&context).expect("the commands are new");
    open_all(&context, &["chip.txt".to_owned(), "notes.txt".to_owned()]);
    let special = view_named(&context, &created, "chip.txt").expect("the document is open");
    context.update(|app| special.update(app, |view, _| view.own_icon = Some("memory-profiler")));
    let mut window = open_window(&mut context, &documents);
    let button = window.debug_bounds("document-tab-list").expect("the tab list button is drawn");

    // Act
    window.simulate_click(button.center(), Modifiers::none());
    window.run_until_parked();

    // Assert
    let mut is_in_row = |icon: &'static str, row: &'static str| {
        let (glyph, line) = (window.debug_bounds(icon), window.debug_bounds(row));
        glyph.zip(line).is_some_and(|(inner, outer)| outer.contains(&inner.center()))
    };
    assert!(is_in_row("icon-memory-profiler", "document-tab-list-row-chip.txt"), "the icon of its own");
    assert!(is_in_row("icon-file", "document-tab-list-row-notes.txt"), "the icon of the kind of file");
}

#[test]
fn render_when_a_hidden_document_is_chosen_from_the_list_should_bring_its_tab_into_the_strip() {
    // Arrange
    let mut context = TestAppContext::single();
    let (documents, _created) = documents(&context).expect("the commands are new");
    let names = many_names(40);
    open_left_to_right(&context, &names);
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
    open_left_to_right(&context, &["a.txt".to_owned(), "b.txt".to_owned(), "c.txt".to_owned()]);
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
    open_left_to_right(&context, &["a.txt".to_owned(), "b.txt".to_owned(), "c.txt".to_owned()]);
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
    open_left_to_right(&context, &["a.txt".to_owned(), "b.txt".to_owned(), "c.txt".to_owned()]);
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

/// Covers DOCWELL-025 and DOCWELL-071: a tab that is dragged out of the strip changes places with no other. Let go there, it floats, and the others stay as
/// they were.
#[test]
fn render_when_a_drag_leaves_the_strip_vertically_should_leave_the_tab_order_alone() {
    // Arrange
    let mut context = TestAppContext::single();
    let (documents, _created) = documents(&context).expect("the commands are new");
    open_left_to_right(&context, &["a.txt".to_owned(), "b.txt".to_owned(), "c.txt".to_owned()]);
    let mut window = open_window(&mut context, &documents);
    let first = tab_bounds(&mut window, "a.txt").expect("the first tab is drawn");
    let last = tab_bounds(&mut window, "c.txt").expect("the last tab is drawn");

    // Act
    drag(&mut window, first.center(), last.center(), point(last.center().x, last.center().y + px(200.0)));

    // Assert
    let (left, floats): (Vec<PathBuf>, Vec<PathBuf>) =
        context.read(|app| tabs(&context, &documents).0.into_iter().partition(|path| !documents.read(app).is_floating(path)));
    assert_eq!((left, floats), (vec![file("b.txt"), file("c.txt")], vec![file("a.txt")]), "a drag out of the strip does not reorder");
}

/// Covers DOCWELL-040, DOCWELL-041 and AGENTS.md rule 22: a document that is not a file has no tab color whatever the setting says, and the document
/// commands open, activate and close it by its identifier.
#[test]
fn open_when_a_document_is_not_a_file_should_keep_it_without_a_tab_color() {
    // Arrange
    let mut context = TestAppContext::single();
    let (documents, _created) = documents(&context).expect("the commands are new");
    choose(&context, NEW_TABS_TO_THE_RIGHT, json!(true));
    let view = context.new(|view_context| {
        let mut view = FakeDocumentView::new(Path::new("git-repository"), view_context);
        view.is_file = false;
        view
    });
    context.update(|app| {
        let entry = DocumentEntry::new(&view, app);
        documents.update(app, |well, well_context| well.open(entry, well_context));
    });
    run(&context, OPEN_FILE, Some(&file("a.txt")));

    // Act
    let opened = state(&context);
    let activated = run(&context, ACTIVATE_DOCUMENT, Some(Path::new("git-repository")));
    let after_activate = state(&context)["active"].clone();
    let closed = run(&context, CLOSE_DOCUMENT, Some(Path::new("git-repository")));
    let paths = tabs(&context, &documents).0;

    // Assert
    assert_eq!(opened["documents"][0]["path"], "git-repository");
    assert_eq!(opened["documents"][0]["isFile"], false);
    assert_eq!(opened["documents"][0]["tabColor"], Value::Null, "DOCWELL-040: documents without a file always look uncolored");
    assert_eq!(opened["documents"][1]["isFile"], true);
    assert_eq!(activated, CommandOutcome::Completed);
    assert_eq!(after_activate, "git-repository");
    assert_eq!(closed, CommandOutcome::Completed);
    assert_eq!(paths, vec![file("a.txt")]);
}

/// Covers DOCWELL-015: a bar stands over the triangle of the tab list button only while a document has no tab in the strip.
#[test]
fn render_when_tabs_are_left_out_should_show_a_bar_over_the_triangle_of_the_tab_list_button() {
    // Arrange
    let mut context = TestAppContext::single();
    let (documents, _created) = documents(&context).expect("the commands are new");
    open_all(&context, &many_names(3));
    let mut window = open_window(&mut context, &documents);
    let bar = |shown: &mut VisualTestContext| shown.debug_bounds("document-tab-list-bar");

    // Act
    let while_all_fit = bar(&mut window);
    open_all(&context, &many_names(40));
    window.run_until_parked();
    let while_some_are_hidden = bar(&mut window);
    let button = window.debug_bounds("document-tab-list").expect("the tab list button is drawn");
    run_with(&context, SET_TAB_LAYOUT, &[("layout", "multiple-rows")]);
    window.run_until_parked();
    let in_several_rows = bar(&mut window);

    // Assert
    assert_eq!(while_all_fit, None, "every tab fits");
    let shown = while_some_are_hidden.expect("some tabs do not fit");
    assert!(
        button.contains(&shown.origin) && shown.right() <= button.right() && shown.bottom() < button.center().y,
        "above the triangle: {shown:?} in {button:?}"
    );
    assert!((shown.center().x - button.center().x).abs() < px(1.0) && shown.size.width > shown.size.height, "over its middle: {shown:?} in {button:?}");
    assert_eq!(in_several_rows, None, "every tab shows in rows");
}

/// Covers DOCWELL-014 and DOCWELL-071: a double-click on a tab, also with Ctrl, lets its document float, and the document stays the active one.
#[test]
fn render_when_a_tab_is_double_clicked_should_let_its_document_float() {
    for modifiers in [Modifiers::none(), Modifiers::control()] {
        // Arrange
        let mut context = TestAppContext::single();
        let (documents, _created) = documents(&context).expect("the commands are new");
        open_left_to_right(&context, &["a.txt".to_owned(), "b.txt".to_owned(), "c.txt".to_owned()]);
        let mut window = open_window(&mut context, &documents);
        let position = tab_bounds(&mut window, "a.txt").expect("the first tab is drawn").center();

        // Act
        for click_count in [1, 2] {
            window.simulate_event(MouseDownEvent { button: MouseButton::Left, position, modifiers, click_count, first_mouse: false });
            window.simulate_event(MouseUpEvent { button: MouseButton::Left, position, modifiers, click_count });
            window.run_until_parked();
        }

        // Assert
        let case = format!("with {modifiers:?}");
        assert_eq!(tabs(&context, &documents), (vec![file("b.txt"), file("c.txt"), file("a.txt")], Some(file("a.txt"))), "{case}");
        assert_eq!(tab_bounds(&mut window, "a.txt"), None, "{case}: the tab is gone from the strip");
        assert!(tab_bounds(&mut window, "b.txt").is_some(), "{case}: the others stay");
    }
}

/// Covers DOCWELL-025: nothing moves over the tab's own place; on a neighbor, the two change places at once, each whole and without a gap.
#[test]
fn render_when_a_dragged_tab_comes_onto_its_neighbor_should_change_places_with_it_at_once() {
    // Arrange
    let mut context = TestAppContext::single();
    let (documents, _created) = documents(&context).expect("the commands are new");
    open_left_to_right(&context, &["a.txt".to_owned(), "b.txt".to_owned(), "c.txt".to_owned()]);
    let mut window = open_window(&mut context, &documents);
    let press = tab_bounds(&mut window, "a.txt").expect("the first tab is drawn").origin + point(px(12.0), px(10.0));
    let places = |shown: &mut VisualTestContext| ["a.txt", "b.txt", "c.txt"].map(|name| tab_bounds(shown, name).unwrap_or_default());
    let move_to = |shown: &mut VisualTestContext, x: Pixels| {
        shown.simulate_mouse_move(point(x, press.y), Some(MouseButton::Left), Modifiers::none());
        shown.run_until_parked();
    };
    window.simulate_mouse_down(press, MouseButton::Left, Modifiers::none());
    window.run_until_parked();
    let pressed = places(&mut window);

    // Act
    move_to(&mut window, pressed[0].right() - px(2.0));
    let on_its_own_place = places(&mut window);
    move_to(&mut window, pressed[1].left() + px(2.0));
    let on_the_neighbor = places(&mut window);
    window.simulate_mouse_up(point(pressed[1].left() + px(2.0), press.y), MouseButton::Left, Modifiers::none());
    window.run_until_parked();

    // Assert
    let is_close = |left: Pixels, right: Pixels| (left - right).abs() < px(1.0);
    let gap = pressed[1].left() - pressed[0].right();
    assert_eq!(on_its_own_place, pressed, "nothing moves while the pointer is on the tab's own place");
    let [dragged, neighbor, last] = on_the_neighbor;
    assert!(is_close(neighbor.left(), pressed[0].left()), "the neighbor stands where the dragged tab was: {on_the_neighbor:?}");
    assert!(is_close(dragged.left() - neighbor.right(), gap), "the dragged tab follows it without a gap: {on_the_neighbor:?}");
    assert!(is_close(last.left(), pressed[2].left()), "the tab after them stays: {on_the_neighbor:?}");
    assert_eq!(places(&mut window), on_the_neighbor, "releasing leaves the tabs as they are shown");
    assert_eq!(tabs(&context, &documents).0, vec![file("b.txt"), file("a.txt"), file("c.txt")]);
}

/// Covers DOCWELL-025: a wide neighbor is still under the pointer after the change; it does not change back at the next movement, only when the pointer
/// returns.
#[test]
fn render_when_a_tab_is_dragged_onto_a_wide_neighbor_should_not_change_to_and_fro() {
    // Arrange
    let mut context = TestAppContext::single();
    let (documents, _created) = documents(&context).expect("the commands are new");
    let wide = format!("{}.txt", "customer".repeat(3));
    open_left_to_right(&context, &["a.txt".to_owned(), wide.clone(), "c.txt".to_owned()]);
    let mut window = open_window(&mut context, &documents);
    let press = tab_bounds(&mut window, "a.txt").expect("the first tab is drawn").origin + point(px(12.0), px(10.0));
    window.simulate_mouse_down(press, MouseButton::Left, Modifiers::none());
    window.run_until_parked();
    let edge = tab_bounds(&mut window, &wide).expect("the wide tab is drawn").left();

    // Act
    let is_after: Vec<bool> = [2.0, 3.0, 2.0, 1.0, -10.0]
        .into_iter()
        .map(|distance| {
            window.simulate_mouse_move(point(edge + px(distance), press.y), Some(MouseButton::Left), Modifiers::none());
            window.run_until_parked();
            let mut left = |name: &str| tab_bounds(&mut window, name).unwrap_or_default().left();
            left("a.txt") > left(&wide)
        })
        .collect();

    // Assert
    assert_eq!(is_after, [true, true, true, true, false]);
}

/// Covers DOCWELL-025: pinned tabs change places among themselves.
#[test]
fn render_when_a_pinned_tab_is_dragged_onto_another_pinned_one_should_change_places_with_it() {
    // Arrange
    let mut context = TestAppContext::single();
    let (documents, _created) = documents(&context).expect("the commands are new");
    open_all(&context, &["a.txt".to_owned(), "b.txt".to_owned(), "c.txt".to_owned()]);
    for name in ["a.txt", "b.txt"] {
        run(&context, PIN_TAB, Some(&file(name)));
    }
    let mut window = open_window(&mut context, &documents);
    let first = tab_bounds(&mut window, "a.txt").expect("the first pinned tab is drawn");
    let second = tab_bounds(&mut window, "b.txt").expect("the second pinned tab is drawn");

    // Act
    drag(&mut window, second.center(), point(second.center().x - px(8.0), second.center().y), point(first.right() - px(3.0), first.center().y));

    // Assert
    assert_eq!(tabs(&context, &documents).0, vec![file("b.txt"), file("a.txt"), file("c.txt")]);
}

/// Covers DOCWELL-019: without a document there is no tab list button, no gear and no border around the well, and with one there are.
#[test]
fn render_when_no_document_is_open_should_show_the_frame_background_only() {
    // Arrange
    let mut context = TestAppContext::single();
    let (documents, _created) = documents(&context).expect("the commands are new");
    let border = to_color(Theme::dark().colors.document_well_border);
    let drawn = |shown: &mut VisualTestContext| {
        let has_border = shown.update(|window, _| window.painted_quads()).iter().any(|quad| quad.border_color == border);
        (has_border, shown.debug_bounds("document-tab-list").is_some(), shown.debug_bounds("document-tab-well-options").is_some())
    };

    // Act
    let mut window = open_window(&mut context, &documents);
    let empty = drawn(&mut window);
    open_all(&context, &["a.txt".to_owned()]);
    window.run_until_parked();
    let with_a_document = drawn(&mut window);
    run(&context, CLOSE_DOCUMENT, None);
    window.run_until_parked();

    // Assert
    assert_eq!(empty, (false, false, false));
    assert_eq!(with_a_document, (true, true, true));
    assert_eq!(drawn(&mut window), (false, false, false), "empty again");
}

/// Covers DOCWELL-049: a click with the middle button closes the document of an inactive tab, and the active document stays the active one.
#[test]
fn render_when_an_inactive_tab_is_clicked_with_the_middle_button_should_close_only_its_document() {
    // Arrange
    let mut context = TestAppContext::single();
    let (documents, _created) = documents(&context).expect("the commands are new");
    open_left_to_right(&context, &["a.txt".to_owned(), "b.txt".to_owned(), "c.txt".to_owned()]);
    let mut window = open_window(&mut context, &documents);
    let inactive = tab_bounds(&mut window, "a.txt").expect("the first tab is drawn").center();

    // Act
    window.simulate_mouse_down(inactive, MouseButton::Middle, Modifiers::none());
    window.simulate_mouse_up(inactive, MouseButton::Middle, Modifiers::none());
    window.run_until_parked();

    // Assert
    assert_eq!(tabs(&context, &documents), (vec![file("b.txt"), file("c.txt")], Some(file("c.txt"))));
}

/// The setting that lets documents open as a preview (DOCWELL-053).
const PREVIEWS: &str = "document-well.open-new-files-as-preview";

/// Opens the document called `name` as a preview, as an agent can (DOCWELL-055).
fn preview(context: &TestAppContext, name: &str) -> CommandOutcome {
    run_with(context, OPEN_FILE, &[("path", &file(name).to_string_lossy()), ("preview", "true")])
}

/// Returns the names of the open documents in tab order, each with whether it is the preview.
fn previews(context: &TestAppContext) -> Vec<(String, bool)> {
    let state = state(context);
    let documents = state.get("documents").and_then(Value::as_array).cloned().unwrap_or_default();
    documents
        .iter()
        .map(|document| (document.get("title").and_then(Value::as_str).unwrap_or_default().to_owned(), document.get("isPreview") == Some(&json!(true))))
        .collect()
}

/// Returns `expected` as [`previews`] returns it.
fn named(expected: &[(&str, bool)]) -> Vec<(String, bool)> {
    expected.iter().map(|(name, is_preview)| ((*name).to_owned(), *is_preview)).collect()
}

/// Covers DOCWELL-023, DOCWELL-050 and DOCWELL-055: the preview is the last tab, active, and the next preview takes its place.
#[test]
fn open_file_when_opened_as_a_preview_should_take_the_place_of_the_preview_before() {
    // Arrange
    let context = TestAppContext::single();
    let (documents, _created) = documents(&context).expect("the commands are new");
    open_all(&context, &["a.txt".to_owned(), "b.txt".to_owned()]);

    // Act
    let first = preview(&context, "c.txt");
    let after_first = previews(&context);
    let second = preview(&context, "d.txt");
    run(&context, OPEN_FILE, Some(&file("e.txt")));

    // Assert
    assert_eq!((first, second), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert_eq!(after_first, named(&[("b.txt", false), ("a.txt", false), ("c.txt", true)]));
    assert_eq!(previews(&context), named(&[("e.txt", false), ("b.txt", false), ("a.txt", false), ("d.txt", true)]));
    assert_eq!(tabs(&context, &documents).1, Some(file("e.txt")));
}

/// Covers DOCWELL-050 and DOCWELL-051: opening a document that is open as a preview changes nothing about its tab, and opening the preview ordinarily keeps it.
#[test]
fn open_file_when_the_document_is_open_already_should_keep_the_preview_only_when_opened_ordinarily() {
    // Arrange
    let context = TestAppContext::single();
    let (documents, _created) = documents(&context).expect("the commands are new");
    run(&context, OPEN_FILE, Some(&file("a.txt")));
    preview(&context, "b.txt");

    // Act
    preview(&context, "a.txt");
    let after_kept_one = (previews(&context), tabs(&context, &documents).1);
    preview(&context, "b.txt");
    let after_preview = previews(&context);
    run(&context, OPEN_FILE, Some(&file("b.txt")));

    // Assert
    assert_eq!(after_kept_one, (named(&[("a.txt", false), ("b.txt", true)]), Some(file("a.txt"))));
    assert_eq!(after_preview, named(&[("a.txt", false), ("b.txt", true)]));
    assert_eq!(previews(&context), named(&[("b.txt", false), ("a.txt", false)]));
}

/// Covers DOCWELL-051: Keep Tab Open puts the preview where a new tab goes, active or not, and is disabled without a preview.
#[test]
fn keep_tab_open_when_run_should_make_the_preview_an_ordinary_tab() {
    for (is_active, are_new_ones_last) in [(true, false), (false, false), (true, true)] {
        // Arrange
        let context = TestAppContext::single();
        let (documents, _created) = documents(&context).expect("the commands are new");
        choose(&context, NEW_TABS_TO_THE_RIGHT, json!(are_new_ones_last));
        run(&context, OPEN_FILE, Some(&file("a.txt")));
        run(&context, PIN_TAB, None);
        run(&context, OPEN_FILE, Some(&file("b.txt")));
        let without_preview = run(&context, KEEP_TAB_OPEN, None);
        preview(&context, "c.txt");
        if !is_active {
            run(&context, ACTIVATE_DOCUMENT, Some(&file("b.txt")));
        }

        // Act
        let kept = run(&context, KEEP_TAB_OPEN, None);

        // Assert
        let expected = if are_new_ones_last { ["a.txt", "b.txt", "c.txt"] } else { ["a.txt", "c.txt", "b.txt"] };
        assert!(matches!(without_preview, CommandOutcome::Failed { .. }), "{without_preview:?}");
        assert_eq!(kept, CommandOutcome::Completed);
        assert_eq!(previews(&context), named(&expected.map(|name| (name, false))), "active: {is_active}, to the right: {are_new_ones_last}");
        assert_eq!(tabs(&context, &documents).1, Some(file(if is_active { "c.txt" } else { "b.txt" })));
    }
}

/// Covers DOCWELL-051: a path names the document, an ordinary tab stays as it is, and a document that is not open is told.
#[test]
fn keep_tab_open_when_a_path_is_given_should_act_on_that_document() {
    // Arrange
    let context = TestAppContext::single();
    let (_documents, _created) = documents(&context).expect("the commands are new");
    run(&context, OPEN_FILE, Some(&file("a.txt")));
    preview(&context, "b.txt");

    // Act
    let ordinary = run(&context, KEEP_TAB_OPEN, Some(&file("a.txt")));
    let after_ordinary = previews(&context);
    let missing = run(&context, KEEP_TAB_OPEN, Some(&file("missing.txt")));
    let kept = run(&context, KEEP_TAB_OPEN, Some(&file("b.txt")));

    // Assert
    assert_eq!((ordinary, kept), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert_eq!(after_ordinary, named(&[("a.txt", false), ("b.txt", true)]));
    assert!(matches!(missing, CommandOutcome::Failed { .. }), "{missing:?}");
    assert_eq!(previews(&context), named(&[("b.txt", false), ("a.txt", false)]));
}

/// Covers DOCWELL-051: pinning a preview and moving it by a command keep it, and no other tab goes past the preview.
#[test]
fn pin_tab_and_move_tab_when_a_preview_is_open_should_keep_it_or_leave_it_last() {
    // Arrange
    let context = TestAppContext::single();
    let (_documents, _created) = documents(&context).expect("the commands are new");
    open_all(&context, &["a.txt".to_owned(), "b.txt".to_owned()]);
    let move_to = |name: &str, index: &str| run_with(&context, MOVE_TAB, &[("path", &file(name).to_string_lossy()), ("index", index)]);

    // Act
    preview(&context, "c.txt");
    move_to("b.txt", "2");
    let after_other = previews(&context);
    move_to("c.txt", "1");
    let after_move = previews(&context);
    preview(&context, "d.txt");
    run(&context, PIN_TAB, None);

    // Assert
    assert_eq!(after_other, named(&[("a.txt", false), ("b.txt", false), ("c.txt", true)]));
    assert_eq!(after_move, named(&[("a.txt", false), ("c.txt", false), ("b.txt", false)]));
    assert_eq!(previews(&context), named(&[("d.txt", false), ("a.txt", false), ("c.txt", false), ("b.txt", false)]));
}

/// Covers DOCWELL-051: a preview whose text is changed is an ordinary tab, so the next preview does not close it.
#[test]
fn open_file_when_the_preview_was_changed_should_keep_it() {
    for is_told in [true, false] {
        // Arrange
        let context = TestAppContext::single();
        let (_documents, created) = documents(&context).expect("the commands are new");
        preview(&context, "a.txt");
        let view = view_named(&context, &created, "a.txt").expect("the fake editor opened the document");

        // Act
        context.update(|app| {
            view.update(app, |fake, view_context| {
                fake.is_dirty = true;
                if is_told {
                    view_context.notify();
                }
            });
        });
        let after_change = previews(&context);
        preview(&context, "b.txt");

        // Assert
        assert_eq!(after_change, named(&[("a.txt", !is_told)]), "the document said that it changed: {is_told}");
        assert_eq!(previews(&context), named(&[("a.txt", false), ("b.txt", true)]), "the document said that it changed: {is_told}");
    }
}

/// Covers DOCWELL-053: without previews a document gets an ordinary tab, and the preview that is there stays one.
#[test]
fn open_file_when_previews_are_switched_off_should_open_an_ordinary_tab() {
    // Arrange
    let context = TestAppContext::single();
    let (_documents, _created) = documents(&context).expect("the commands are new");
    preview(&context, "a.txt");

    // Act
    choose(&context, PREVIEWS, json!(false));
    preview(&context, "b.txt");

    // Assert
    assert_eq!(previews(&context), named(&[("b.txt", false), ("a.txt", true)]));
}

/// Covers DOCWELL-055: another word than true or false is refused, and nothing opens.
#[test]
fn open_file_when_preview_is_neither_true_nor_false_should_fail() {
    // Arrange
    let context = TestAppContext::single();
    let (documents, _created) = documents(&context).expect("the commands are new");

    // Act
    let outcome = run_with(&context, OPEN_FILE, &[("path", &file("a.txt").to_string_lossy()), ("preview", "maybe")]);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{outcome:?}");
    assert_eq!(tabs(&context, &documents), (Vec::new(), None));
}

/// Covers DOCWELL-023: the preview stands at the right end before the tab list button, also when the others do not fit, and is never hidden.
#[test]
fn render_when_a_preview_is_open_should_show_it_alone_at_the_right_end() {
    for (count, layout) in [(0, "single-row"), (2, "single-row"), (60, "single-row"), (60, "multiple-rows")] {
        // Arrange
        let mut context = TestAppContext::single();
        let (documents, _created) = documents(&context).expect("the commands are new");
        open_left_to_right(&context, &many_names(count));
        preview(&context, "look.txt");
        run_with(&context, SET_TAB_LAYOUT, &[("layout", layout)]);

        // Act
        let mut window = open_window(&mut context, &documents);

        // Assert
        let case = format!("{count} others, {layout}");
        let shown = tab_bounds(&mut window, "look.txt").expect("the preview is drawn");
        let list = bounds_of(&mut window, "document-tab-list".to_owned()).expect("the tab list button is drawn");
        assert!(shown.right() <= list.left() && list.left() - shown.right() < shown.size.width / 2.0, "{case}: {shown:?} before {list:?}");
        let state = window_state(&mut window);
        let last_row = state.get("rows").and_then(Value::as_array).and_then(|rows| rows.last()).map_or_default(paths_in);
        assert_eq!(last_row.last(), Some(&file("look.txt")), "{case}");
        assert!(!paths_in(&state["hidden"]).contains(&file("look.txt")), "{case}");
        for other in last_row.iter().rev().skip(1).filter_map(|path| path.file_name()?.to_str()) {
            let bounds = tab_bounds(&mut window, other).expect("a tab of a drawn row is drawn");
            assert!(bounds.right() <= shown.left(), "{case}: {other} at {bounds:?} is under the preview at {shown:?}");
        }
        assert_eq!(count == 2, last_row.len() == 3, "{case}: {last_row:?}");
    }
}

/// Covers DOCWELL-023 and DOCWELL-036: a hidden tab that is brought into the strip never takes the preview's place.
#[test]
fn render_when_a_hidden_tab_becomes_active_should_leave_the_preview_shown() {
    // Arrange
    let mut context = TestAppContext::single();
    let (documents, _created) = documents(&context).expect("the commands are new");
    preview(&context, "look.txt");
    open_left_to_right(&context, &many_names(60));
    let mut window = open_window(&mut context, &documents);
    let hidden = paths_in(&window_state(&mut window)["hidden"]);
    let chosen = hidden.first().expect("sixty tabs do not fit in one row").clone();

    // Act
    run(&context, CHOOSE_FROM_TAB_LIST, Some(&chosen));
    window.run_until_parked();

    // Assert
    let after = paths_in(&window_state(&mut window)["hidden"]);
    assert!(!after.contains(&chosen) && !after.contains(&file("look.txt")), "{after:?}");
    assert_eq!(previews(&context).last(), Some(&("look.txt".to_owned(), true)));
}

/// Covers DOCWELL-023 and DOCWELL-051: in the place of the pin the preview has the glyph that keeps it, also while another tab is active; a click on it and a
/// double click on the tab keep it, and a drag moves nothing.
#[test]
fn render_when_the_preview_is_used_with_the_mouse_should_keep_it_or_leave_it() {
    for (case, is_active) in [("glyph", true), ("glyph", false), ("double click", true), ("drag", true)] {
        // Arrange
        let mut context = TestAppContext::single();
        let (documents, _created) = documents(&context).expect("the commands are new");
        run(&context, OPEN_FILE, Some(&file("a.txt")));
        preview(&context, "look.txt");
        if !is_active {
            run(&context, ACTIVATE_DOCUMENT, Some(&file("a.txt")));
        }
        let mut window = open_window(&mut context, &documents);
        let keep = bounds_of(&mut window, "document-tab-keep-look.txt-shown".to_owned()).expect("the preview has the glyph that keeps it");
        let has_pin = bounds_of(&mut window, "document-tab-pin-look.txt".to_owned()).is_some();
        let tab = tab_bounds(&mut window, "look.txt").expect("the preview is drawn");
        let label = tab.origin + point(px(6.0), px(8.0));

        // Act
        match case {
            "glyph" => window.simulate_click(keep.center(), Modifiers::none()),
            "double click" => {
                for click_count in [1, 2] {
                    window.simulate_event(MouseDownEvent { button: MouseButton::Left, position: label, click_count, ..MouseDownEvent::default() });
                    window.simulate_event(MouseUpEvent { button: MouseButton::Left, position: label, click_count, ..MouseUpEvent::default() });
                }
            }
            _ => {
                let other = tab_bounds(&mut window, "a.txt").expect("the other tab is drawn").center();
                drag(&mut window, label, label - point(px(20.0), px(0.0)), other);
            }
        }
        window.run_until_parked();

        // Assert
        assert!(!has_pin, "{case}: the preview has no pin");
        let expected = if case == "drag" { named(&[("a.txt", false), ("look.txt", true)]) } else { named(&[("look.txt", false), ("a.txt", false)]) };
        assert_eq!(previews(&context), expected, "{case}, active: {is_active}");
    }
}

/// Returns a document at the path of the file `name`, which is not in the well yet.
fn entry_of(context: &TestAppContext, name: &str) -> DocumentEntry {
    context.update(|app| {
        let view = app.new(|view_context| FakeDocumentView::new(&file(name), view_context));
        DocumentEntry::new(&view, app)
    })
}

#[test]
fn open_in_place_of_when_the_tab_is_open_should_keep_its_place_its_pin_and_which_tab_is_active() {
    for (case, active) in [("the tab is active", "b.txt"), ("another one is active", "c.txt")] {
        // Arrange
        let context = TestAppContext::single();
        let (documents, _) = documents(&context).expect("the commands are new");
        open_left_to_right(&context, &["a.txt", "b.txt", "c.txt"].map(str::to_owned));
        for name in ["a.txt", "b.txt"] {
            run(&context, PIN_TAB, Some(&file(name)));
        }
        run(&context, ACTIVATE_DOCUMENT, Some(&file(active)));
        let entry = entry_of(&context, "new.txt");

        // Act
        let result = context.update(|app| documents.update(app, |well, well_context| well.open_in_place_of(&file("b.txt"), entry, well_context)));

        // Assert
        assert!(result.is_ok(), "case: {case}, unexpected result: {result:?}");
        let expected_active = if active == "b.txt" { "new.txt" } else { active };
        assert_eq!(tabs(&context, &documents), (["a.txt", "new.txt", "c.txt"].map(file).to_vec(), Some(file(expected_active))), "case: {case}");
        assert!(context.read(|app| documents.read(app).is_pinned(&file("new.txt"))), "case: {case}");
    }
}

#[test]
fn open_in_place_of_when_the_document_is_open_elsewhere_should_leave_one_tab_of_it() {
    // Arrange
    let context = TestAppContext::single();
    let (documents, _) = documents(&context).expect("the commands are new");
    open_left_to_right(&context, &["a.txt", "b.txt", "c.txt"].map(str::to_owned));
    let entry = entry_of(&context, "a.txt");

    // Act
    let result = context.update(|app| documents.update(app, |well, well_context| well.open_in_place_of(&file("c.txt"), entry, well_context)));

    // Assert
    assert!(result.is_ok(), "unexpected result: {result:?}");
    assert_eq!(tabs(&context, &documents), (["a.txt", "b.txt"].map(file).to_vec(), Some(file("a.txt"))));
}

#[test]
fn open_in_place_of_when_the_tab_is_not_open_should_fail_and_open_nothing() {
    // Arrange
    let context = TestAppContext::single();
    let (documents, _) = documents(&context).expect("the commands are new");
    open_left_to_right(&context, &["a.txt".to_owned()]);
    let entry = entry_of(&context, "new.txt");

    // Act
    let result = context.update(|app| documents.update(app, |well, well_context| well.open_in_place_of(&file("gone.txt"), entry, well_context)));

    // Assert
    assert!(result.is_err(), "unexpected result: {result:?}");
    assert_eq!(tabs(&context, &documents), (vec![file("a.txt")], Some(file("a.txt"))));
}
