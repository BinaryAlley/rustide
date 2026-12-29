//! Integration tests for Undo and Redo in the Solution Explorer's search box, whose search follows them (UNDOREDO-012, SESEARCH-008, SESEARCH-030).

use std::time::Duration;

use rustide_commands::CommandOutcome;
use serde_json::{Value, json};

use crate::search_shell::{FOCUS_SEARCH, Focus, SearchShell, click, wait};

/// Longer than the pause after which a text of four or five characters is searched.
const LONG_PAUSE: Duration = Duration::from_secs(2);

/// Returns the text in the search box and the text whose results the tree shows.
fn search(shell: &SearchShell) -> (Value, Value) {
    let state = shell.search();
    (state.get("text").cloned().unwrap_or_default(), state.get("resultsFor").cloned().unwrap_or_default())
}

/// Covers UNDOREDO-012 and SESEARCH-030: an undo is a change of the text, so it starts the search that the text it leaves asks for.
#[test]
fn simulate_keystrokes_when_undoing_in_the_search_box_should_search_for_the_text_it_leaves() {
    // Arrange
    let mut shell = SearchShell::with_solution().expect("the shell can be set up");
    let mut window = shell.open_window();
    window.update(|opened, _| opened.activate_window());
    window.run_until_parked();
    shell.run(FOCUS_SEARCH, &[]);
    window.simulate_input("sample");
    window.run_until_parked();
    let searched = search(&shell);

    // Act
    window.simulate_keystrokes("left right x");
    window.run_until_parked();
    let longer = search(&shell);
    window.simulate_keystrokes("ctrl-z");
    window.run_until_parked();
    let undone = search(&shell);
    window.simulate_keystrokes("ctrl-y");
    window.run_until_parked();
    let redone = search(&shell);

    // Assert
    let both = |text: &str| (json!(text), json!(text));
    assert_eq!((searched, longer, undone, redone), (both("sample"), both("samplex"), both("sample"), both("samplex")));
    assert_eq!(shell.focus(&mut window), Focus::SearchBox);
}

/// Covers UNDOREDO-012 and SESEARCH-030: after an undo to a shorter text, the search waits as it does after typing that text.
#[test]
fn simulate_keystrokes_when_undoing_to_a_shorter_text_should_wait_as_after_typing_it() {
    let cases = [("sampl", "e", true), ("sam", "ple", false)];

    for (text, rest, starts_by_itself) in cases {
        // Arrange
        let mut shell = SearchShell::with_solution().expect("the shell can be set up");
        let mut window = shell.open_window();
        window.update(|opened, _| opened.activate_window());
        window.run_until_parked();
        shell.run(FOCUS_SEARCH, &[]);
        window.simulate_input(text);
        window.simulate_keystrokes("left right");
        window.simulate_input(rest);
        window.run_until_parked();

        // Act
        let outcome = shell.run("edit.undo-steps", &[("count", "1")]);
        let at_once = search(&shell);
        wait(&window, LONG_PAUSE);

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "case: {text}");
        assert_eq!(at_once, (json!(text), json!("sample")), "case: {text}");
        assert_eq!(search(&shell).1, json!(if starts_by_itself { text } else { "sample" }), "case: {text}");
    }
}

/// Covers UNDOREDO-012 and SESEARCH-031: undoing back to an empty box clears the search, and the full tree returns.
#[test]
fn run_when_every_change_of_the_search_text_is_undone_should_clear_the_search() {
    // Arrange
    let mut shell = SearchShell::with_solution().expect("the shell can be set up");
    let rows = shell.rows();
    let mut window = shell.open_window();
    window.update(|opened, _| opened.activate_window());
    window.run_until_parked();
    shell.run(FOCUS_SEARCH, &[]);
    window.simulate_input("sample");
    window.run_until_parked();

    // Act
    let outcome = shell.run("edit.undo-steps", &[("count", "1")]);
    wait(&window, LONG_PAUSE);

    // Assert
    assert_eq!((outcome, search(&shell)), (CommandOutcome::Completed, (json!(""), Value::Null)));
    assert_eq!(shell.rows(), rows);
}

/// Covers UNDOREDO-006 and UNDOREDO-010: the buttons act on the search box while it is in use and leave the focus in it; in the tree they act on the document,
/// which here has nothing to undo.
#[test]
fn simulate_click_when_undo_is_clicked_on_the_toolbar_should_act_on_the_search_box_only_while_it_is_in_use() {
    // Arrange
    let mut shell = SearchShell::with_solution().expect("the shell can be set up");
    let mut window = shell.open_window();
    window.update(|opened, _| opened.activate_window());
    window.run_until_parked();
    shell.run(FOCUS_SEARCH, &[]);
    window.simulate_input("sa");
    window.simulate_keystrokes("left right m");

    // Act
    click(&mut window, "edit.undo-list-drop-down");
    click(&mut window, "undo-list-row-0");
    let in_box = (search(&shell).0, shell.focus(&mut window));
    shell.run("view.solution-explorer", &[]);
    let tree_outcome = shell.run("edit.undo", &[]);

    // Assert
    assert_eq!(in_box, (json!("sa"), Focus::SearchBox));
    assert_eq!(shell.focus(&mut window), Focus::Tree);
    assert!(matches!(tree_outcome, CommandOutcome::Failed { .. }), "{tree_outcome:?}");
    assert_eq!(search(&shell).0, json!("sa"));
}
