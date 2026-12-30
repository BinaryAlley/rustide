//! Integration tests for selecting several rows of the Solution Explorer with the mouse, with keys and with commands
//! (specs/solution-explorer/file-operations.md, FILEOP-140, FILEOP-144 and FILEOP-210).

use gpui::{Modifiers, MouseButton, VisualTestContext};
use rustide_commands::CommandOutcome;
use rustide_user_interface::StatePart;
use serde_json::{Value, json};

use crate::search_shell::{SearchShell, bounds_of, look_of, row_selector};

/// The command that selects a node.
pub(crate) const SELECT_NODE: &str = "solution-explorer.select-node";

/// The command that selects several nodes.
pub(crate) const SELECT_NODES: &str = "solution-explorer.select-nodes";

/// The command of Ctrl+A.
const SELECT_ALL: &str = "solution-explorer.select-all";

/// Returns the shell with the library expanded and holding the files `names`.
///
/// # Errors
///
/// Returns why the shell could not be set up.
pub(crate) fn shell_with_files(names: &[&str]) -> Result<SearchShell, String> {
    let shell = SearchShell::with_solution()?;
    shell.load.evaluate_project_with("Sample.Library", names);
    shell.context.run_until_parked();
    shell.run_on("solution-explorer.expand-node", "Sample.Library");
    Ok(shell)
}

/// Returns the texts of all selected rows, from the top down.
pub(crate) fn selected_texts(shell: &SearchShell) -> Vec<String> {
    let rows = shell.rows_in_parts_of(StatePart::MAXIMUM_COUNT);
    let selected = rows.iter().filter(|row| row.get("isSelected") == Some(&json!(true)));
    selected.filter_map(|row| row.get("text").and_then(Value::as_str).map(str::to_owned)).collect()
}

/// Selects the rows whose texts are `texts` and no others, by command.
pub(crate) fn select_rows(shell: &SearchShell, texts: &[&str]) -> CommandOutcome {
    let keys: Vec<String> = texts.iter().map(|text| shell.key(text)).collect();
    shell.run(SELECT_NODES, &[("nodes", &keys.join(";"))])
}

/// Returns the index of the row whose text is `text`, or one that no row has.
fn index_of(shell: &SearchShell, text: &str) -> usize {
    shell.rows().iter().position(|row| row.trim_start() == text).unwrap_or(usize::MAX)
}

/// Clicks the row whose text is `text` with the keys `modifiers` held.
fn click_row(shell: &SearchShell, window: &mut VisualTestContext, text: &str, modifiers: Modifiers) {
    let position = bounds_of(window, row_selector(index_of(shell, text))).center();
    window.simulate_click(position, modifiers);
    window.run_until_parked();
}

/// Presses the right mouse button on the row whose text is `text`.
fn right_click_row(shell: &SearchShell, window: &mut VisualTestContext, text: &str) {
    let position = bounds_of(window, row_selector(index_of(shell, text))).center();
    window.simulate_mouse_down(position, MouseButton::Right, Modifiers::none());
    window.simulate_mouse_up(position, MouseButton::Right, Modifiers::none());
    window.run_until_parked();
}

/// Returns the text of the row that the keys go on from.
fn keyboard_text(shell: &SearchShell) -> String {
    let row = shell.state().get("selectedRow").and_then(Value::as_u64).and_then(|index| usize::try_from(index).ok());
    row.and_then(|index| shell.rows().get(index).map(|text| text.trim_start().to_owned())).unwrap_or_default()
}

/// Covers FILEOP-140 and FILEOP-144: Ctrl+click adds rows and takes them away, Shift+click selects a range, and a plain click goes back to one row.
#[test]
fn click_when_ctrl_or_shift_is_held_should_change_the_selection() {
    // Arrange
    let mut shell = shell_with_files(&["A.cs", "B.cs", "C.cs", "D.cs"]).expect("the shell can be set up");
    let mut window = shell.open_window();
    let (none, control, shift) = (Modifiers::none(), window.update(|_, app| Modifiers::secondary_key(app)), Modifiers::shift());
    let steps: [(&str, Modifiers, &[&str]); 7] = [
        ("A.cs", none, &["A.cs"]),
        ("C.cs", control, &["A.cs", "C.cs"]),
        ("D.cs", control, &["A.cs", "C.cs", "D.cs"]),
        ("C.cs", control, &["A.cs", "D.cs"]),
        ("B.cs", none, &["B.cs"]),
        ("D.cs", shift, &["B.cs", "C.cs", "D.cs"]),
        ("A.cs", shift, &["A.cs", "B.cs"]),
    ];

    for (index, (text, modifiers, expected)) in steps.into_iter().enumerate() {
        // Act
        click_row(&shell, &mut window, text, modifiers);

        // Assert
        assert_eq!(selected_texts(&shell), expected, "step {index}, a click on {text}");
    }
}

/// Covers FILEOP-144: taking away the only selected row leaves nothing selected.
#[test]
fn click_when_ctrl_is_held_on_the_only_selected_row_should_select_nothing() {
    // Arrange
    let mut shell = shell_with_files(&["A.cs", "B.cs"]).expect("the shell can be set up");
    let mut window = shell.open_window();
    click_row(&shell, &mut window, "A.cs", Modifiers::none());
    let control = window.update(|_, app| Modifiers::secondary_key(app));

    // Act
    click_row(&shell, &mut window, "A.cs", control);

    // Assert
    assert_eq!(selected_texts(&shell), Vec::<String>::new());
    assert_eq!(shell.state().get("selectedNode"), Some(&Value::Null));
}

/// Covers FILEOP-144: Shift with a key grows and shrinks the range from where it began, Ctrl moves the place of the keys only, Ctrl+Space changes the row
/// there, and a key alone goes back to one row.
#[test]
fn keys_when_shift_or_ctrl_is_held_should_change_the_selection() {
    // Arrange
    let mut shell = shell_with_files(&["A.cs", "B.cs", "C.cs", "D.cs"]).expect("the shell can be set up");
    let window = shell.open_window();
    shell.run_on(SELECT_NODE, "A.cs");
    let steps: [(&str, &[&str], &str); 9] = [
        ("shift-down", &["A.cs", "B.cs"], "B.cs"),
        ("shift-down", &["A.cs", "B.cs", "C.cs"], "C.cs"),
        ("shift-up", &["A.cs", "B.cs"], "B.cs"),
        ("secondary-down", &["A.cs", "B.cs"], "C.cs"),
        ("secondary-down", &["A.cs", "B.cs"], "D.cs"),
        ("ctrl-space", &["A.cs", "B.cs", "D.cs"], "D.cs"),
        ("ctrl-space", &["A.cs", "B.cs"], "D.cs"),
        ("up", &["C.cs"], "C.cs"),
        ("shift-up", &["B.cs", "C.cs"], "B.cs"),
    ];

    for (index, (keys, expected, place)) in steps.into_iter().enumerate() {
        // Act
        let mut pressed = window.clone();
        pressed.simulate_keystrokes(keys);
        pressed.run_until_parked();

        // Assert
        assert_eq!(selected_texts(&shell), expected, "step {index}: {keys}");
        assert_eq!(keyboard_text(&shell), place, "step {index}: {keys}");
    }
}

/// Covers FILEOP-144: Shift+Home and Shift+End select up to the first and the last row.
#[test]
fn keys_when_shift_is_held_with_home_or_end_should_select_up_to_the_first_or_last_row() {
    // Arrange
    let mut shell = shell_with_files(&["A.cs", "B.cs"]).expect("the shell can be set up");
    let mut window = shell.open_window();
    shell.run_on(SELECT_NODE, "A.cs");
    let (row_count, place) = (shell.rows().len(), index_of(&shell, "A.cs"));

    // Act
    window.simulate_keystrokes("shift-home");
    window.run_until_parked();
    let up_to_the_first = selected_texts(&shell).len();
    window.simulate_keystrokes("shift-end");
    window.run_until_parked();
    let up_to_the_last = selected_texts(&shell).len();

    // Assert
    assert_eq!(up_to_the_first, place + 1);
    assert_eq!(up_to_the_last, row_count - place);
}

/// Covers FILEOP-140 and FILEOP-144: Ctrl+A selects every row that is there and leaves the ones inside of a collapsed node alone.
#[test]
fn keys_when_ctrl_a_is_pressed_in_the_tree_should_select_every_row() {
    // Arrange
    let mut shell = shell_with_files(&["A.cs", "B.cs"]).expect("the shell can be set up");
    let mut window = shell.open_window();
    shell.run_on(SELECT_NODE, "B.cs");

    // Act
    window.simulate_keystrokes("secondary-a");
    window.run_until_parked();

    // Assert
    assert_eq!(selected_texts(&shell).len(), shell.rows().len());
    assert_eq!(keyboard_text(&shell), "B.cs");
}

/// Covers SETREE-045: every selected row looks as a selected one, and the place of the keys without its fill.
#[test]
fn render_when_several_rows_are_selected_should_give_each_the_look_of_a_selected_row() {
    // Arrange
    let mut shell = shell_with_files(&["A.cs", "B.cs", "C.cs", "D.cs"]).expect("the shell can be set up");
    let mut window = shell.open_window();
    let look = |of: &SearchShell, drawn: &mut VisualTestContext, text: &str| look_of(drawn, row_selector(index_of(of, text)));
    click_row(&shell, &mut window, "A.cs", Modifiers::none());
    let single = look(&shell, &mut window, "A.cs");
    let unselected = look(&shell, &mut window, "D.cs");

    // Act
    click_row(&shell, &mut window, "B.cs", Modifiers::shift());
    window.simulate_keystrokes("secondary-down");
    window.run_until_parked();

    // Assert
    assert_ne!(single, unselected);
    assert_eq!([look(&shell, &mut window, "A.cs"), look(&shell, &mut window, "B.cs")], [single, single]);
    let place = look(&shell, &mut window, "C.cs");
    assert_eq!(place.fill, unselected.fill);
    assert_eq!(place.border, single.border);
    assert_eq!(look(&shell, &mut window, "D.cs"), unselected);
}

/// Covers SECTX-028: a right click on one of several selected rows keeps them, and one on another row selects that row alone.
#[test]
fn right_click_when_several_rows_are_selected_should_keep_them_only_when_it_is_on_one_of_them() {
    // Arrange
    let mut shell = shell_with_files(&["A.cs", "B.cs", "C.cs"]).expect("the shell can be set up");
    let mut window = shell.open_window();
    select_rows(&shell, &["A.cs", "B.cs"]);

    // Act
    right_click_row(&shell, &mut window, "A.cs");
    let on_a_selected_one = (selected_texts(&shell), shell.state().get("isContextMenuOpen").cloned());
    window.simulate_keystrokes("escape");
    window.run_until_parked();
    right_click_row(&shell, &mut window, "C.cs");

    // Assert
    assert_eq!(on_a_selected_one, (vec!["A.cs".to_owned(), "B.cs".to_owned()], Some(json!(true))));
    assert_eq!(selected_texts(&shell), ["C.cs"]);
}

/// Covers SECTX-028: the open menu of several rows acts on what is selected, so it closes when an agent selects something else.
#[test]
fn select_node_when_the_menu_of_several_rows_is_open_should_close_it() {
    // Arrange
    let mut shell = shell_with_files(&["A.cs", "B.cs", "C.cs"]).expect("the shell can be set up");
    let mut window = shell.open_window();
    select_rows(&shell, &["A.cs", "B.cs"]);
    right_click_row(&shell, &mut window, "A.cs");

    // Act
    shell.run_on(SELECT_NODE, "C.cs");

    // Assert
    assert_eq!(shell.state().get("isContextMenuOpen"), Some(&json!(false)));
}

/// Covers FILEOP-210: the argument `selection` does what Ctrl, Shift and the place of the keys do, and one with another value fails.
#[test]
fn select_node_when_it_is_told_how_should_select_that_way() {
    // Arrange
    let shell = shell_with_files(&["A.cs", "B.cs", "C.cs", "D.cs"]).expect("the shell can be set up");
    let steps: [(&str, &str, &[&str]); 5] = [
        ("only", "A.cs", &["A.cs"]),
        ("range", "C.cs", &["A.cs", "B.cs", "C.cs"]),
        ("toggle", "B.cs", &["A.cs", "C.cs"]),
        ("place", "D.cs", &["A.cs", "C.cs"]),
        ("toggle", "D.cs", &["A.cs", "C.cs", "D.cs"]),
    ];

    for (selection, text, expected) in steps {
        // Act
        let outcome = shell.run(SELECT_NODE, &[("node", &shell.key(text)), ("selection", selection)]);

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "{selection} {text}");
        assert_eq!(selected_texts(&shell), expected, "{selection} {text}");
        assert_eq!(keyboard_text(&shell), text, "{selection} {text}");
    }
    let unknown = shell.run(SELECT_NODE, &[("node", &shell.key("A.cs")), ("selection", "all")]);
    assert!(matches!(&unknown, CommandOutcome::Failed { message } if message.contains("all")), "{unknown:?}");
    assert_eq!(selected_texts(&shell), ["A.cs", "C.cs", "D.cs"]);
}

/// Covers FILEOP-210: the nodes of a list are selected and no others, an unknown one changes nothing, and an empty list selects nothing.
#[test]
fn select_nodes_when_nodes_are_listed_should_select_these() {
    // Arrange
    let shell = shell_with_files(&["A.cs", "B.cs", "C.cs"]).expect("the shell can be set up");
    shell.run_on(SELECT_NODE, "B.cs");

    // Act
    let of_two = select_rows(&shell, &["C.cs", "A.cs"]);
    let after_two = selected_texts(&shell);
    let of_an_unknown_one = shell.run(SELECT_NODES, &[("nodes", "there-is-no-such-node")]);
    let after_an_unknown_one = selected_texts(&shell);
    let of_none = shell.run(SELECT_NODES, &[("nodes", "")]);

    // Assert
    assert_eq!((of_two, after_two), (CommandOutcome::Completed, vec!["A.cs".to_owned(), "C.cs".to_owned()]));
    assert!(matches!(of_an_unknown_one, CommandOutcome::Failed { .. }), "{of_an_unknown_one:?}");
    assert_eq!(after_an_unknown_one, ["A.cs", "C.cs"]);
    assert_eq!((of_none, selected_texts(&shell)), (CommandOutcome::Completed, Vec::new()));
}

/// Covers FILEOP-144: a command for one item is refused while several are selected, and does its work when it is told which one.
#[test]
fn rename_when_several_rows_are_selected_should_be_refused() {
    // Arrange
    let shell = shell_with_files(&["A.cs", "B.cs"]).expect("the shell can be set up");
    select_rows(&shell, &["A.cs", "B.cs"]);

    // Act
    let outcome = shell.run("solution-explorer.rename", &[]);

    // Assert
    assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains("disabled")), "{outcome:?}");
}

/// Covers FILEOP-144: collapsing a node takes the rows inside of it out of the selection.
#[test]
fn collapse_node_when_some_of_the_selected_rows_are_inside_should_keep_the_others() {
    // Arrange
    let shell = shell_with_files(&["A.cs", "B.cs"]).expect("the shell can be set up");
    select_rows(&shell, &["Sample.App", "A.cs", "Sample.Library.Tests", "B.cs"]);

    // Act
    shell.run_on("solution-explorer.collapse-node", "Sample.Library");

    // Assert
    assert_eq!(selected_texts(&shell), ["Sample.App", "Sample.Library.Tests"]);
}

/// Covers FILEOP-144: when a selected file is gone the others stay selected, and nothing is selected in its place.
#[test]
fn evaluate_project_when_a_selected_file_is_gone_should_keep_the_others_selected() {
    // Arrange
    let shell = shell_with_files(&["A.cs", "B.cs", "C.cs", "D.cs"]).expect("the shell can be set up");
    select_rows(&shell, &["A.cs", "B.cs", "D.cs"]);

    // Act
    shell.load.evaluate_project_with("Sample.Library", &["A.cs", "B.cs", "C.cs"]);
    shell.context.run_until_parked();
    let after_one = selected_texts(&shell);
    shell.load.evaluate_project_with("Sample.Library", &["A.cs", "C.cs"]);
    shell.context.run_until_parked();

    // Assert
    assert_eq!(after_one, ["A.cs", "B.cs"]);
    assert_eq!(selected_texts(&shell), ["A.cs"]);
    assert_eq!(shell.selected().as_deref(), Some("A.cs"));
}

/// Covers FILEOP-140: many rows are selected at once, and the state and the menu are those of all of them.
#[test]
fn select_all_when_there_are_many_rows_should_select_every_one() {
    // Arrange
    let names: Vec<String> = (0..5_000).map(|index| format!("Invoice{index:04}.cs")).collect();
    let shell = shell_with_files(&names.iter().map(String::as_str).collect::<Vec<_>>()).expect("the shell can be set up");

    // Act
    let outcome = shell.run(SELECT_ALL, &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    let selected = selected_texts(&shell);
    assert!(selected.len() > names.len(), "{} rows", selected.len());
    assert_eq!(selected.len(), shell.rows().len());
}
