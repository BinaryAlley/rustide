//! Integration tests for the context menus of the windows with variables and for Add Watch in them (VARIABLES-082, VARIABLES-094, VARIABLES-110,
//! VARIABLES-118).

use rustide_commands::CommandOutcome;
use serde_json::{Value, json};

use crate::{
    variables_shell::{LOCALS, plain, text_in, with_members},
    watch_shell::{SECOND_WATCH, WATCH, WatchShell},
};

/// Returns the labels in the context menu of the window with the state `state`, with an empty text for each separator.
fn labels(watched: &WatchShell, state: &str) -> Vec<String> {
    let shown = watched.shell.state(state);
    shown.get("contextMenu").and_then(Value::as_array).into_iter().flatten().map(|row| text_in(row, "label")).collect()
}

/// Returns whether the row `label` of the context menu of the window with the state `state` can be chosen.
fn is_enabled(watched: &WatchShell, state: &str, label: &str) -> Option<bool> {
    let shown = watched.shell.state(state);
    let row = shown.get("contextMenu").and_then(Value::as_array)?.iter().find(|row| text_in(row, "label") == label)?;
    row.get("isEnabled")?.as_bool()
}

/// Selects the row `name` of the window with the state `state`, which commands call `window`.
fn select(watched: &WatchShell, (state, window): (&str, &str), name: &str) {
    let id = watched.shell.rows(state).iter().find(|row| text_in(row, "name") == name).map_or_default(|row| text_in(row, "id"));
    assert_eq!(watched.shell.run("variables.select-row", &[("row", &id), ("window", window)]), CommandOutcome::Completed, "{name}");
}

/// Covers VARIABLES-094: the menu of Watch has Paste, Delete Watch and Clear All more than that of Locals, at their places.
#[test]
fn context_menu_when_the_window_is_a_watch_should_have_three_rows_more() {
    // Arrange
    let watched = WatchShell::new().expect("the shell can be set up");

    // Act
    let (of_watch, of_locals) = (labels(&watched, WATCH), labels(&watched, LOCALS));

    // Assert
    let first: Vec<&str> = of_watch.iter().take(11).map(String::as_str).collect();
    assert_eq!(
        first,
        ["Copy", "Paste", "", "Edit Value", "Copy Value", "Add Watch", "Delete Watch", "Select All", "Clear All", "", "Insert Conditional Breakpoint"]
    );
    let others: Vec<&String> = of_watch.iter().filter(|label| !["Paste", "Delete Watch", "Clear All"].contains(&label.as_str())).collect();
    assert_eq!(others, of_locals.iter().collect::<Vec<&String>>());
}

/// Covers VARIABLES-094 and VARIABLES-118: Edit Value is dimmed for a calculation, Delete Watch for a member, and Clear All without watches.
#[test]
fn context_menu_when_a_row_is_selected_should_offer_what_can_be_done() {
    // Arrange
    let (watched, _program) = WatchShell::paused().expect("the program is paused");
    let clear_when_empty = is_enabled(&watched, WATCH, "Clear All");
    watched.knows_variable("total * 2", &["8"]);
    watched.reader.set_unsettable("total * 2");
    watched.knows_variable("basket", &["{Basket}"]);
    watched.shell.fake_adapter.set_value_members("basket", 7);
    watched.shell.fake_adapter.set_variables(7, vec![plain("Count", "1", "int")]);
    watched.add("total * 2");
    watched.add("basket");
    watched.run_on_row("variables.toggle-row", "basket");
    let offered = |name: &str| {
        select(&watched, (WATCH, "watch-1"), name);
        ["Edit Value", "Delete Watch", "Clear All"].map(|label| is_enabled(&watched, WATCH, label))
    };

    // Act
    let rows = ["total * 2", "basket", "Count"].map(offered);

    // Assert
    assert_eq!(clear_when_empty, Some(false));
    assert_eq!(rows, [[Some(false), Some(true), Some(true)], [Some(true), Some(true), Some(true)], [Some(true), Some(false), Some(true)]]);
}

/// Covers VARIABLES-094: Clear All removes all watches of the window at once, without a question, and refuses when there are none or the program runs.
#[test]
fn clear_when_there_are_watches_should_remove_all_of_that_window() {
    // Arrange
    let watched = WatchShell::new().expect("the shell can be set up");
    watched.add("one");
    watched.add("two");
    watched.shell.run("watch.add", &[("expression", "other"), ("window", "watch-2")]);

    // Act
    let cleared = watched.shell.run("watch.clear", &[("window", "watch-1")]);
    let again = watched.shell.refusal("watch.clear", &[("window", "watch-1")]);
    let _program = watched.shell.begin().expect("the program runs");
    let while_running = watched.shell.refusal("watch.clear", &[("window", "watch-2")]);

    // Assert
    assert_eq!((cleared, watched.names(), watched.shell.names(SECOND_WATCH)), (CommandOutcome::Completed, Vec::new(), vec!["other".to_owned()]));
    assert_eq!(watched.shell.state("shell.question").get("id"), Some(&Value::Null));
    assert!(again.contains("no watches") && while_running.contains("paused"), "{again}, {while_running}");
}

/// Covers VARIABLES-082 and VARIABLES-110: Add Watch in Locals adds the whole expression of the selected row to Watch 1, shows that and selects the new row; in
/// a Watch it adds to the same window.
#[test]
fn add_watch_when_a_row_is_selected_should_add_its_whole_expression() {
    // Arrange
    let (watched, program) = WatchShell::paused().expect("the program is paused");
    let label = json!({"name": "Label", "value": "\"a\"", "type": "string", "evaluateName": "basket.Label", "variablesReference": 0});
    watched.shell.fake_adapter.set_variables(1, vec![with_members("basket", "Basket", 7, 1)]);
    watched.shell.fake_adapter.set_variables(7, vec![label]);
    watched.knows_variable("basket.Label", &["\"a\""]);
    watched.pause(&program).expect("the program pauses");
    watched.shell.toggle("basket");
    watched.shell.run("view.locals", &[]);
    let was_shown = watched.shell.state(WATCH).get("isShown").cloned();

    // Act
    select(&watched, (LOCALS, "locals"), "Label");
    let added = watched.shell.run("variables.add-watch", &[]);
    watched.settle();
    let (names, is_shown, is_selected) = (watched.names(), watched.shell.state(WATCH).get("isShown").cloned(), watched.is("basket.Label", "isSelected"));
    watched.shell.run("watch.add", &[("expression", "other"), ("window", "watch-2")]);
    select(&watched, (SECOND_WATCH, "watch-2"), "other");
    watched.shell.run("variables.add-watch", &[("window", "watch-2")]);

    // Assert
    assert_eq!((added, names), (CommandOutcome::Completed, vec!["basket.Label".to_owned()]));
    assert_eq!((was_shown, is_shown, is_selected), (Some(json!(false)), Some(json!(true)), true));
    assert_eq!((watched.shell.names(SECOND_WATCH), watched.names().len()), (vec!["other".to_owned(), "other".to_owned()], 1));
}

/// Covers VARIABLES-094: Edit Value shows no shortcut in any of the menus, and the others keep theirs.
#[test]
fn context_menu_when_it_has_edit_value_should_show_no_shortcut_for_it() {
    // Arrange
    let watched = WatchShell::new().expect("the shell can be set up");

    for state in [WATCH, LOCALS] {
        // Act
        let shown = watched.shell.state(state);

        // Assert
        let rows = shown.get("contextMenu").and_then(Value::as_array).cloned().unwrap_or_default();
        let shortcut_of = |label: &str| rows.iter().find(|row| text_in(row, "label") == label).map(|row| text_in(row, "shortcut"));
        assert_eq!((shortcut_of("Edit Value"), shortcut_of("Copy")), (Some(String::new()), Some("Ctrl+C".to_owned())), "{state}");
    }
}

/// Covers VARIABLES-082: a row that names no expression, and none at all, add nothing.
#[test]
fn add_watch_when_the_row_has_no_expression_should_be_refused() {
    // Arrange
    let (watched, program) = WatchShell::paused().expect("the program is paused");
    let unnamed = json!({"name": "Static members", "value": "", "type": "", "evaluateName": "", "variablesReference": 0});
    watched.shell.fake_adapter.set_variables(1, vec![unnamed]);
    watched.pause(&program).expect("the program pauses");

    // Act
    let without_row = watched.shell.refusal("variables.add-watch", &[("window", "locals")]);
    let of_unnamed = watched.shell.refusal("variables.add-watch", &[("row", &watched.shell.id_of("Static members")), ("window", "locals")]);
    let of_empty_row = watched.shell.refusal("variables.add-watch", &[("row", "new"), ("window", "watch-1")]);

    // Assert
    assert!(without_row.contains("selected"), "{without_row}");
    assert!(of_unnamed.contains("expression") && of_empty_row.contains("expression"), "{of_unnamed}, {of_empty_row}");
    assert_eq!(watched.names(), Vec::<String>::new());
}
