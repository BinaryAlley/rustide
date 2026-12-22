//! Unit tests for [`show_command`] and for what reads the arguments of the Task List's commands.

use rustide_commands::CommandArguments;
use rustide_user_interface::{ColumnSorting, SelectionChange, SortDirection};
use rustide_workspace::SourcePosition;

use crate::{
    task_list::TaskPlace,
    window_commands::{argument, caret_at, selection_change, show_command, sorting_of, task_id},
};

/// Returns the arguments with the names and values `pairs`.
fn arguments(pairs: &[(&str, &str)]) -> CommandArguments {
    pairs.iter().fold(CommandArguments::default(), |all, (name, value)| all.with(*name, *value))
}

/// Covers TASKLIST-061: an argument that is missing is refused with a message that names it.
#[test]
fn argument_when_it_is_missing_should_say_which_one() {
    // Arrange
    let given = arguments(&[("scope", "open-documents")]);

    // Act
    let found = (argument(&given, "scope"), argument(&given, "text"));

    // Assert
    assert_eq!(found, (Ok("open-documents"), Err("The argument text is missing.".to_owned())));
}

/// Covers TASKLIST-061: the id of a task is a number, and anything else is refused with a message that repeats it.
#[test]
fn task_id_when_the_text_is_no_number_should_be_refused_with_the_text() {
    // Arrange
    let texts = ["12", "0", "-1", "twelve", ""];

    // Act
    let ids = texts.map(task_id);

    // Assert
    assert_eq!(ids.clone().map(Result::ok), [Some(12), Some(0), None, None, None]);
    let [.., refusal, _] = ids;
    assert!(refusal.is_err_and(|message| message.contains("\"twelve\"")), "the message repeats what was given");
}

/// Covers TASKLIST-040 and TASKLIST-061: selecting unselects the others when nothing else is said, and a way that is not known is refused.
#[test]
fn selection_change_when_given_each_way_should_return_it_and_only_when_left_out() {
    // Arrange
    let cases = [None, Some("only"), Some("toggle"), Some("range")];

    // Act
    let changes = cases.map(|way| selection_change(&way.map_or_else(CommandArguments::default, |name| arguments(&[("selection", name)]))));
    let refusal = selection_change(&arguments(&[("selection", "all")])).expect_err("there is no such way to select");

    // Assert
    assert_eq!(changes, [SelectionChange::Only, SelectionChange::Only, SelectionChange::Toggle, SelectionChange::Range].map(Ok));
    assert!(refusal.contains("\"all\""), "{refusal}");
}

/// Covers TASKLIST-031 and TASKLIST-061: a column and a direction sort, the direction none needs no column, and what is missing or not known is refused.
#[test]
fn sorting_of_when_given_a_column_and_a_direction_should_return_the_sorting_or_say_what_is_wrong() {
    // Arrange
    let sorted = |pairs: &[(&str, &str)]| sorting_of(&arguments(pairs));

    // Act
    let sortings = [
        sorted(&[("column", "line"), ("direction", "up")]),
        sorted(&[("column", "priority"), ("direction", "down")]),
        sorted(&[("column", "line"), ("direction", "none")]),
        sorted(&[("direction", "none")]),
    ];
    let refusals = [
        sorted(&[("column", "line")]),
        sorted(&[("direction", "up")]),
        sorted(&[("column", "project-rank"), ("direction", "up")]),
        sorted(&[("column", "line"), ("direction", "sideways")]),
    ];

    // Assert
    let by = |column: &'static str, direction: SortDirection| Ok(Some(ColumnSorting { column, direction }));
    assert_eq!(sortings, [by("line", SortDirection::Up), by("priority", SortDirection::Down), Ok(None), Ok(None)]);
    let messages = refusals.map(|refusal| refusal.expect_err("the arguments name no sorting"));
    let named = ["direction", "column", "project-rank", "sideways"];
    assert!(messages.iter().zip(named).all(|(message, name)| message.contains(name)), "{messages:?}");
}

/// Covers TASKLIST-041: going to a task puts the caret before its token and selects nothing.
#[test]
fn caret_at_when_given_a_place_should_be_an_empty_selection_there() {
    // Arrange
    let place = TaskPlace { line: 3, column: 5 };

    // Act
    let selection = caret_at(place);

    // Assert
    let position = SourcePosition { line: 3, column: Some(5) };
    assert_eq!(selection, position..position);
}

/// Covers TASKLIST-001: the command that shows the window has its label, its two shortcuts and its icon.
#[test]
fn show_command_when_created_should_have_the_label_the_shortcuts_and_the_icon() {
    // Arrange
    let command = show_command();

    // Act
    let seen = (command.id.as_str(), command.label, command.shortcut, command.more_shortcuts, command.icon);

    // Assert
    assert_eq!(seen, ("view.task-list", "Task List", Some("Ctrl+W, T"), &["Ctrl+\\, T"][..], Some("task-list")));
}
