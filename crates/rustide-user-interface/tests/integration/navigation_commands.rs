//! Integration tests for the navigation history in the shell: Navigate Backward, Navigate Forward and the history list
//! run as automation runs them, the `shell.navigation-history` state, the View menu rows and the main toolbar row.

use std::{
    cell::RefCell,
    env,
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::{AppContext as _, Entity, TestAppContext};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_text::{ByteOffset, LineIndex, TextPosition};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, DocumentEditorFactory, DocumentEntry, DocumentWell, SolutionService, StateRegistry, StatusMessage,
    register_document_editor, register_shell_commands, register_shell_states,
};
use rustide_workspace::HostLaunchOptions;
use serde_json::{Value, json};

use crate::{fake_document_view::FakeDocumentView, file_command_shell::FileCommandShell};

/// Navigate Backward (NAVHIST-030).
const NAVIGATE_BACKWARD: &str = "view.navigate-backward";

/// Navigate Forward (NAVHIST-031).
const NAVIGATE_FORWARD: &str = "view.navigate-forward";

/// Opens the history list, or closes it when it is open: Navigate Backward's drop-down part (NAVHIST-005, NAVHIST-010).
const NAVIGATION_HISTORY_LIST: &str = "view.navigation-history-list";

/// Closes the history list without going anywhere: Esc or a click outside it (NAVHIST-013).
const CLOSE_NAVIGATION_HISTORY_LIST: &str = "view.close-navigation-history-list";

/// Goes to a row of the history list: a click on the row (NAVHIST-013, NAVHIST-040).
const CHOOSE_FROM_NAVIGATION_HISTORY: &str = "view.choose-from-navigation-history";

/// The views the fake editor created, in the order it created them.
type CreatedViews = Rc<RefCell<Vec<Entity<FakeDocumentView>>>>;

/// Sets up the shell's commands and states over a new document well, with a fake editor registered for `.txt` files.
fn shell(context: &TestAppContext) -> Result<CreatedViews, String> {
    let created: CreatedViews = Rc::default();
    let factory_created = Rc::clone(&created);
    context.update(|app| {
        app.set_global(ActiveTheme(Theme::dark()));
        app.set_global(StatusMessage::default());
        let solution = app.new(|_| SolutionService::new(HostLaunchOptions::from_environment()));
        let documents = app.new(|_| DocumentWell::new());
        register_shell_commands(app, &solution, &documents).map_err(|error| error.to_string())?;
        register_shell_states(app, &solution).map_err(str::to_owned)?;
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
        Ok(created)
    })
}

/// Returns an absolute path to a file called `name`; the file need not exist.
fn file(name: &str) -> PathBuf {
    env::temp_dir().join(name)
}

/// Runs the command `id` with the arguments `pairs` of names and values, as automation does.
fn run(context: &TestAppContext, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
    let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
    let outcome = context.update(|app| CommandDispatcher::run(CommandId::new(id), &arguments, app));
    context.run_until_parked();
    outcome
}

/// Opens the file `name` and returns its path.
fn open(context: &TestAppContext, name: &str) -> PathBuf {
    let path = file(name);
    run(context, "file.open-file", &[("path", &path.to_string_lossy())]);
    path
}

/// Returns the view the fake editor created `index`th, counted from 0.
fn view(created: &CreatedViews, index: usize) -> Option<Entity<FakeDocumentView>> {
    created.borrow().get(index).cloned()
}

/// Moves the caret of the view the fake editor created `index`th to `line` and `column`, counted from 0, without
/// telling anyone, as a caret walked with the arrow keys is.
fn put_caret(context: &TestAppContext, created: &CreatedViews, index: usize, line: usize, column: usize) {
    if let Some(view) = view(created, index) {
        context.update(|app| view.update(app, |view, _| view.caret = TextPosition::new(LineIndex::new(line), ByteOffset::new(column))));
    }
}

/// Returns the caret of the view the fake editor created `index`th, as (line, column) counted from 0.
fn caret(context: &TestAppContext, created: &CreatedViews, index: usize) -> Option<(usize, usize)> {
    let view = view(created, index)?;
    Some(context.read(|app| {
        let caret = view.read(app).caret;
        (caret.line.get(), caret.offset_in_line.get())
    }))
}

/// Returns the `shell.navigation-history` state.
fn history(context: &TestAppContext) -> Value {
    context.read(|app| StateRegistry::read(app, "shell.navigation-history")).unwrap_or_default()
}

/// Returns the texts of the history list's rows, top to bottom.
fn row_texts(history: &Value) -> Vec<String> {
    history
        .get("rows")
        .and_then(Value::as_array)
        .map_or_else(Vec::new, |rows| rows.iter().filter_map(|row| row.get("text").and_then(Value::as_str)).map(str::to_owned).collect())
}

/// Returns the index of the checked row of the history list, counted from the top.
fn checked_row(history: &Value) -> Option<usize> {
    history.get("rows").and_then(Value::as_array)?.iter().position(|row| row.get("isCurrent") == Some(&json!(true)))
}

/// Returns whether Navigate Backward and Navigate Forward are enabled, as the history state says.
fn directions(history: &Value) -> (Option<bool>, Option<bool>) {
    (history.get("canNavigateBackward").and_then(Value::as_bool), history.get("canNavigateForward").and_then(Value::as_bool))
}

/// Returns the path of the active document.
fn active(context: &TestAppContext) -> Option<PathBuf> {
    let documents = context.read(|app| StateRegistry::read(app, "shell.documents"))?;
    documents.get("active").and_then(Value::as_str).map(PathBuf::from)
}

/// Returns whether the history list is open.
fn is_list_open(context: &TestAppContext) -> Option<bool> {
    history(context).get("isListOpen").and_then(Value::as_bool)
}

/// Returns the View menu row of `command` in the `shell.menus` state.
fn view_menu_row(context: &TestAppContext, command: &str) -> Value {
    let menus = context.read(|app| StateRegistry::read(app, "shell.menus")).unwrap_or_default();
    menus
        .as_array()
        .and_then(|menus| menus.iter().find(|menu| menu.get("label") == Some(&json!("View"))))
        .and_then(|menu| menu.get("rows"))
        .and_then(Value::as_array)
        .and_then(|rows| rows.iter().find(|row| row.get("command") == Some(&json!(command))))
        .cloned()
        .unwrap_or_default()
}

/// Covers NAVHIST-003, NAVHIST-037 and NAVHIST-041: just started, nothing opened.
#[test]
fn navigate_backward_when_the_history_is_empty_should_fail_and_show_both_directions_disabled() {
    // Arrange
    let context = TestAppContext::single();
    shell(&context).expect("the shell can be set up");

    // Act
    let backward = run(&context, NAVIGATE_BACKWARD, &[]);
    let forward = run(&context, NAVIGATE_FORWARD, &[]);

    // Assert
    assert!(matches!(backward, CommandOutcome::Failed { .. }), "a command with nowhere to go must not look like it worked: {backward:?}");
    assert!(matches!(forward, CommandOutcome::Failed { .. }), "{forward:?}");
    let state = history(&context);
    assert_eq!(state.get("rows"), Some(&json!([])), "state: {state}");
    assert_eq!(directions(&state), (Some(false), Some(false)));
    assert_eq!(state.get("isListOpen"), Some(&json!(false)));
}

/// Covers NAVHIST-020, NAVHIST-011 and NAVHIST-041: opening a file drops a place on the old file and one on the new
/// one, listed newest first.
#[test]
fn open_file_when_two_files_are_opened_should_list_a_place_in_each_newest_first() {
    // Arrange
    let context = TestAppContext::single();
    shell(&context).expect("the shell can be set up");
    let first = open(&context, "nav-first.txt");

    // Act
    let second = open(&context, "nav-second.txt");

    // Assert
    let state = history(&context);
    assert_eq!(row_texts(&state), ["nav-second.txt: Line: 1", "nav-first.txt: Line: 1"], "state: {state}");
    assert_eq!(checked_row(&state), Some(0), "NAVHIST-011: with nothing ahead, the checked row is the first");
    assert_eq!(directions(&state), (Some(true), Some(false)));
    let rows = state.get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
    let fields: Vec<Value> = rows
        .iter()
        .map(|row| json!({ "kind": row.get("kind"), "path": row.get("path"), "line": row.get("line"), "character": row.get("character") }))
        .collect();
    assert_eq!(
        fields,
        [
            json!({ "kind": "document", "path": second.to_string_lossy(), "line": 1, "character": 1 }),
            json!({ "kind": "document", "path": first.to_string_lossy(), "line": 1, "character": 1 }),
        ]
    );
}

/// Covers NAVHIST-020 (operator, 2026-12-18): activating another open document records a place, even when nothing is
/// then edited or scrolled in it; activating the active document records nothing.
#[test]
fn activate_document_when_another_document_is_activated_should_record_a_place_in_it() {
    // Arrange
    let context = TestAppContext::single();
    shell(&context).expect("the shell can be set up");
    let first = open(&context, "nav-tab-first.txt");
    open(&context, "nav-tab-second.txt");

    // Act
    run(&context, "window.activate-document", &[("path", &first.to_string_lossy())]);
    let after_switch = history(&context);
    run(&context, "window.activate-document", &[("path", &first.to_string_lossy())]);
    let after_again = history(&context);

    // Assert
    assert_eq!(row_texts(&after_switch), ["nav-tab-first.txt: Line: 1", "nav-tab-second.txt: Line: 1", "nav-tab-first.txt: Line: 1"]);
    assert_eq!(checked_row(&after_switch), Some(0));
    assert_eq!(row_texts(&after_again).len(), 3, "the active document's place is equal to the current one: {after_again}");
}

/// Covers NAVHIST-021 and NAVHIST-030: going back activates the document left and puts its caret where it was left.
#[test]
fn navigate_backward_when_a_second_file_was_opened_should_go_back_to_the_first_where_its_caret_was() {
    // Arrange
    let context = TestAppContext::single();
    let created = shell(&context).expect("the shell can be set up");
    let first = open(&context, "nav-back-first.txt");
    put_caret(&context, &created, 0, 5, 3);
    open(&context, "nav-back-second.txt");
    put_caret(&context, &created, 0, 30, 0);

    // Act
    let outcome = run(&context, NAVIGATE_BACKWARD, &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(active(&context), Some(first));
    assert_eq!(caret(&context, &created, 0), Some((5, 3)), "the place left replaced the place recorded at opening, 5 lines away");
    let state = history(&context);
    assert_eq!(row_texts(&state).len(), 2, "state: {state}");
    assert_eq!(checked_row(&state), Some(1), "NAVHIST-011: the place Navigate Forward goes to is above the checked row");
    assert_eq!(directions(&state), (Some(false), Some(true)));
}

/// Covers NAVHIST-031 and NAVHIST-022.
#[test]
fn navigate_forward_when_backward_was_run_should_return_to_the_document_left_and_record_nothing() {
    // Arrange
    let context = TestAppContext::single();
    shell(&context).expect("the shell can be set up");
    open(&context, "nav-forward-first.txt");
    let second = open(&context, "nav-forward-second.txt");
    run(&context, NAVIGATE_BACKWARD, &[]);

    // Act
    let outcome = run(&context, NAVIGATE_FORWARD, &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(active(&context), Some(second));
    let state = history(&context);
    assert_eq!(row_texts(&state).len(), 2, "NAVHIST-022: navigating records nothing: {state}");
    assert_eq!(checked_row(&state), Some(0));
    assert_eq!(directions(&state), (Some(true), Some(false)));
    assert!(matches!(run(&context, NAVIGATE_FORWARD, &[]), CommandOutcome::Failed { .. }), "NAVHIST-031: nothing is ahead any more");
}

/// Covers NAVHIST-030: the caret moved since the current place was recorded, so the current place is first updated and
/// Navigate Forward returns there.
#[test]
fn navigate_backward_when_the_caret_moved_since_the_place_was_recorded_should_let_forward_return_to_the_caret() {
    // Arrange
    let context = TestAppContext::single();
    let created = shell(&context).expect("the shell can be set up");
    open(&context, "nav-moved-first.txt");
    let second = open(&context, "nav-moved-second.txt");
    open(&context, "nav-moved-third.txt");
    run(&context, NAVIGATE_BACKWARD, &[]);
    put_caret(&context, &created, 1, 40, 0);
    run(&context, NAVIGATE_BACKWARD, &[]);
    put_caret(&context, &created, 1, 0, 0);

    // Act
    run(&context, NAVIGATE_FORWARD, &[]);

    // Assert
    assert_eq!(active(&context), Some(second));
    assert_eq!(caret(&context, &created, 1), Some((40, 0)));
    let state = history(&context);
    assert_eq!(row_texts(&state).get(1).map(String::as_str), Some("nav-moved-second.txt: Line: 41"), "state: {state}");
}

/// Covers NAVHIST-013 and NAVHIST-040: choosing a row goes straight there and keeps the places passed over.
#[test]
fn choose_from_navigation_history_when_a_lower_row_is_chosen_should_go_there_and_keep_every_row() {
    // Arrange
    let context = TestAppContext::single();
    shell(&context).expect("the shell can be set up");
    let first = open(&context, "nav-choose-first.txt");
    open(&context, "nav-choose-second.txt");
    let third = open(&context, "nav-choose-third.txt");
    run(&context, NAVIGATION_HISTORY_LIST, &[]);

    // Act
    let outcome = run(&context, CHOOSE_FROM_NAVIGATION_HISTORY, &[("row", "2")]);
    let after_oldest = history(&context);
    let active_after_oldest = active(&context);
    run(&context, CHOOSE_FROM_NAVIGATION_HISTORY, &[("row", "0")]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(active_after_oldest, Some(first));
    assert_eq!(row_texts(&after_oldest).len(), 3, "the rows passed over stay: {after_oldest}");
    assert_eq!(checked_row(&after_oldest), Some(2));
    assert_eq!(after_oldest.get("isListOpen"), Some(&json!(false)), "choosing a row closes the list");
    assert_eq!(directions(&after_oldest), (Some(false), Some(true)));
    assert_eq!(active(&context), Some(third), "a row above the checked one goes forward");
    assert_eq!(checked_row(&history(&context)), Some(0));
}

/// Covers NAVHIST-013: choosing the checked row returns the caret to the current place.
#[test]
fn choose_from_navigation_history_when_the_checked_row_is_chosen_should_return_the_caret_to_the_current_place() {
    // Arrange
    let context = TestAppContext::single();
    let created = shell(&context).expect("the shell can be set up");
    open(&context, "nav-checked-first.txt");
    open(&context, "nav-checked-second.txt");
    put_caret(&context, &created, 1, 7, 2);

    // Act
    let outcome = run(&context, CHOOSE_FROM_NAVIGATION_HISTORY, &[("row", "0")]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(caret(&context, &created, 1), Some((0, 0)));
    assert_eq!(row_texts(&history(&context)).len(), 2);
}

/// Covers NAVHIST-040: a row that does not exist, or is not a number, cannot be chosen.
#[test]
fn choose_from_navigation_history_when_the_row_does_not_exist_should_fail_and_change_nothing() {
    // Arrange
    let context = TestAppContext::single();
    shell(&context).expect("the shell can be set up");
    open(&context, "nav-missing-first.txt");
    let second = open(&context, "nav-missing-second.txt");
    let before = history(&context);
    let cases = [("past the last row", "2"), ("not a number", "first"), ("negative", "-1")];

    for (case, row) in cases {
        // Act
        let outcome = run(&context, CHOOSE_FROM_NAVIGATION_HISTORY, &[("row", row)]);

        // Assert
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "case: {case}: {outcome:?}");
        assert_eq!(history(&context), before, "case: {case}");
        assert_eq!(active(&context), Some(second.clone()), "case: {case}");
    }
}

/// Covers NAVHIST-005, NAVHIST-010 and NAVHIST-013: the drop-down part opens the list, and the list closes again.
#[test]
fn navigation_history_list_when_run_should_open_the_list_and_close_it_when_run_again_or_closed() {
    // Arrange
    let context = TestAppContext::single();
    shell(&context).expect("the shell can be set up");
    open(&context, "nav-list-first.txt");
    open(&context, "nav-list-second.txt");

    // Act
    let opened = run(&context, NAVIGATION_HISTORY_LIST, &[]);
    let is_open = is_list_open(&context);
    run(&context, NAVIGATION_HISTORY_LIST, &[]);
    let is_open_after_toggle = is_list_open(&context);
    run(&context, NAVIGATION_HISTORY_LIST, &[]);
    let closed = run(&context, CLOSE_NAVIGATION_HISTORY_LIST, &[]);

    // Assert
    assert_eq!(opened, CommandOutcome::Completed);
    assert_eq!(is_open, Some(true));
    assert_eq!(is_open_after_toggle, Some(false));
    assert_eq!(closed, CommandOutcome::Completed);
    assert_eq!(is_list_open(&context), Some(false));
    assert_eq!(row_texts(&history(&context)).len(), 2, "opening and closing the list records nothing");
}

/// Covers NAVHIST-003 and its edge cases: with no older place, the drop-down part is disabled and the list cannot open.
#[test]
fn navigation_history_list_when_there_is_no_older_place_should_fail_and_stay_closed() {
    // Arrange
    let context = TestAppContext::single();
    shell(&context).expect("the shell can be set up");
    let empty = run(&context, NAVIGATION_HISTORY_LIST, &[]);
    let is_open_when_empty = is_list_open(&context);
    open(&context, "nav-alone.txt");

    // Act
    let one_place = run(&context, NAVIGATION_HISTORY_LIST, &[]);

    // Assert
    assert!(matches!(empty, CommandOutcome::Failed { .. }), "{empty:?}");
    assert_eq!(is_open_when_empty, Some(false));
    assert!(matches!(one_place, CommandOutcome::Failed { .. }), "{one_place:?}");
    assert_eq!(is_list_open(&context), Some(false));
}

/// Covers NAVHIST-036: closing the current place's document removes its places, and the newest place before it
/// becomes current; bringing the next document to the front is not a jump.
#[test]
fn close_document_when_the_current_place_is_in_it_should_remove_its_places() {
    // Arrange
    let context = TestAppContext::single();
    shell(&context).expect("the shell can be set up");
    open(&context, "nav-close-first.txt");
    open(&context, "nav-close-second.txt");
    let third = open(&context, "nav-close-third.txt");

    // Act
    let outcome = run(&context, "window.close-document", &[("path", &third.to_string_lossy())]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    let state = history(&context);
    assert_eq!(row_texts(&state), ["nav-close-second.txt: Line: 1", "nav-close-first.txt: Line: 1"], "state: {state}");
    assert_eq!(checked_row(&state), Some(0));
}

/// Covers NAVHIST-036: two places left next to each other that are equal become one.
#[test]
fn close_document_when_equal_places_end_up_next_to_each_other_should_merge_them() {
    // Arrange
    let context = TestAppContext::single();
    shell(&context).expect("the shell can be set up");
    let first = open(&context, "nav-merge-first.txt");
    let second = open(&context, "nav-merge-second.txt");
    run(&context, "window.activate-document", &[("path", &first.to_string_lossy())]);

    // Act
    run(&context, "window.close-document", &[("path", &second.to_string_lossy())]);

    // Assert
    let state = history(&context);
    assert_eq!(row_texts(&state), ["nav-merge-first.txt: Line: 1"], "state: {state}");
    assert_eq!(directions(&state), (Some(false), Some(false)));
}

/// Covers NAVHIST-037: closing the solution empties the history.
#[test]
fn close_solution_when_places_are_recorded_should_empty_the_history() {
    // Arrange
    let mut shell = FileCommandShell::new().expect("the shell can be set up");
    shell.open_solution().expect("an empty solution can be opened");
    shell.open("nav-solution-first.txt");
    shell.open("nav-solution-second.txt");
    let rows_before = row_texts(&history(&shell.context)).len();

    // Act
    let outcome = shell.run("file.close-solution", &[]);

    // Assert
    let state = history(&shell.context);
    assert_eq!((rows_before, outcome), (2, CommandOutcome::Completed));
    assert_eq!(state.get("rows"), Some(&json!([])), "state: {state}");
    assert_eq!(directions(&state), (Some(false), Some(false)));
}

/// Covers NAVHIST-012 and NAVHIST-041: a row names the document as its tab does, without the unsaved-changes marker,
/// then the rest of the place's line, trimmed.
#[test]
fn navigation_history_state_when_read_should_show_each_place_with_the_rest_of_its_line() {
    // Arrange
    let context = TestAppContext::single();
    let created = shell(&context).expect("the shell can be set up");
    open(&context, "nav-row-first.txt");
    if let Some(first) = view(&created, 0) {
        context.update(|app| {
            first.update(app, |view, _| {
                view.lines = vec!["    private int count = 0;  ".to_owned(), String::new()];
                view.is_dirty = true;
            });
        });
    }
    put_caret(&context, &created, 0, 0, 4);
    open(&context, "nav-row-second.txt");

    // Act
    let state = history(&context);

    // Assert
    assert_eq!(row_texts(&state).get(1).map(String::as_str), Some("nav-row-first.txt: private int count = 0;"), "state: {state}");
    assert_eq!(state.pointer("/rows/1/line"), Some(&json!(1)));
    assert_eq!(state.pointer("/rows/1/character"), Some(&json!(5)));
}

/// Covers NAVHIST-035: the shell keeps every place, far past the product's 20.
#[test]
fn activate_document_when_documents_are_switched_many_times_should_keep_every_place() {
    // Arrange
    let context = TestAppContext::single();
    shell(&context).expect("the shell can be set up");
    let first = open(&context, "nav-many-first.txt");
    let second = open(&context, "nav-many-second.txt");
    let switch_count = 100;

    // Act
    for index in 0..switch_count {
        let path = if index % 2 == 0 { &first } else { &second };
        run(&context, "window.activate-document", &[("path", &path.to_string_lossy())]);
    }

    // Assert
    let rows = row_texts(&history(&context));
    assert_eq!(rows.len(), switch_count + 2);
    assert_eq!(rows.last().map(String::as_str), Some("nav-many-first.txt: Line: 1"), "the oldest place is kept");
}

/// Covers NAVHIST-003 and NAVHIST-016: the View menu rows are enabled exactly when their command can go somewhere.
#[test]
fn navigate_backward_when_run_should_enable_and_disable_the_view_menu_rows_with_the_history() {
    // Arrange
    let context = TestAppContext::single();
    shell(&context).expect("the shell can be set up");
    let empty = (view_menu_row(&context, NAVIGATE_BACKWARD), view_menu_row(&context, NAVIGATE_FORWARD));
    open(&context, "nav-menu-first.txt");
    open(&context, "nav-menu-second.txt");
    let after_opening = (view_menu_row(&context, NAVIGATE_BACKWARD), view_menu_row(&context, NAVIGATE_FORWARD));

    // Act
    run(&context, NAVIGATE_BACKWARD, &[]);

    // Assert
    let after_back = (view_menu_row(&context, NAVIGATE_BACKWARD), view_menu_row(&context, NAVIGATE_FORWARD));
    let enabled = |rows: &(Value, Value)| (rows.0.get("isEnabled").and_then(Value::as_bool), rows.1.get("isEnabled").and_then(Value::as_bool));
    assert_eq!(enabled(&empty), (Some(false), Some(false)), "rows: {empty:?}");
    assert_eq!(enabled(&after_opening), (Some(true), Some(false)), "rows: {after_opening:?}");
    assert_eq!(enabled(&after_back), (Some(false), Some(true)), "rows: {after_back:?}");
    for row in [&after_back.0, &after_back.1] {
        assert_eq!(row.get("isImplemented"), Some(&json!(true)), "NOTDONE-006: {row}");
    }
    assert_eq!(after_back.0.get("shortcut"), Some(&json!("Ctrl+-")), "MENUBAR-024 row 27");
    assert_eq!(after_back.1.get("shortcut"), Some(&json!("Ctrl+Shift+-")), "MENUBAR-024 row 28");
}

/// Covers NAVHIST-001, NAVHIST-003, NAVHIST-006, FILECMD-041 and NOTDONE-006: the main toolbar row lists its first group in
/// the shell's state, each button with whether it is enabled.
#[test]
fn toolbar_state_when_read_should_list_navigate_backward_and_navigate_forward_then_a_separator() {
    // Arrange
    let context = TestAppContext::single();
    shell(&context).expect("the shell can be set up");

    // Act
    let toolbar = context.read(|app| StateRegistry::read(app, "shell.toolbar")).unwrap_or_default();

    // Assert
    let entries = toolbar.as_array().cloned().unwrap_or_default();
    assert_eq!(
        entries.get(..3),
        Some(
            [
                json!({
                    "kind": "button", "command": NAVIGATE_BACKWARD, "label": "Navigate Backward", "tooltip": "Navigate Backward (Ctrl+-)", "isImplemented": true,
                    "isEnabled": false
                }),
                json!({
                    "kind": "button", "command": NAVIGATE_FORWARD, "label": "Navigate Forward", "tooltip": "Navigate Forward (Ctrl+Shift+-)", "isImplemented": true,
                    "isEnabled": false
                }),
                json!({ "kind": "separator" }),
            ]
            .as_slice()
        ),
        "toolbar: {toolbar}"
    );
}

/// Covers NAVHIST-015 and NAVHIST-040: the commands are implemented, and the keys work wherever the focus is.
#[test]
fn register_shell_commands_when_called_should_register_the_navigation_commands_with_their_global_shortcuts() {
    // Arrange
    let context = TestAppContext::single();
    shell(&context).expect("the shell can be set up");
    let cases = [
        (NAVIGATE_BACKWARD, Some("Ctrl+-")),
        (NAVIGATE_FORWARD, Some("Ctrl+Shift+-")),
        (NAVIGATION_HISTORY_LIST, None),
        (CLOSE_NAVIGATION_HISTORY_LIST, None),
        (CHOOSE_FROM_NAVIGATION_HISTORY, None),
    ];

    for (id, shortcut) in cases {
        // Act
        let command = context.read(|app| CommandDispatcher::command(app, CommandId::new(id)));

        // Assert
        assert_eq!(command.as_ref().and_then(|command| command.shortcut), shortcut, "case: {id}");
        assert_eq!(command.as_ref().and_then(|command| command.shortcut_context), None, "case: {id}: global, also in a tool window");
        assert!(context.read(|app| CommandDispatcher::is_implemented(app, CommandId::new(id))), "case: {id}");
    }
}

/// Covers NAVHIST-030: going back to a document that is still open in the well keeps every other document open.
#[test]
fn navigate_backward_when_run_should_not_close_or_reorder_documents() {
    // Arrange
    let context = TestAppContext::single();
    shell(&context).expect("the shell can be set up");
    let first = open(&context, "nav-keep-first.txt");
    let second = open(&context, "nav-keep-second.txt");

    // Act
    let outcome = run(&context, NAVIGATE_BACKWARD, &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(active(&context), Some(first.clone()));
    let documents = context.read(|app| StateRegistry::read(app, "shell.documents")).unwrap_or_default();
    let paths: Vec<PathBuf> = documents
        .get("documents")
        .and_then(Value::as_array)
        .map_or_else(Vec::new, |all| all.iter().filter_map(|document| document.get("path").and_then(Value::as_str)).map(PathBuf::from).collect());
    assert_eq!(paths, [second, first]);
    assert!(paths.iter().all(|path| Path::new(path).is_absolute()));
}
