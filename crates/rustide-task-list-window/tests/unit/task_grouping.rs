//! Unit tests for [`TaskGrouping`].

use serde_json::{Value, json};

use crate::{
    task_grouping::{GROUPING_SETTING, TaskGrouping},
    task_view::GroupColumn,
};

/// Returns the grouping by `columns`, from the outermost to the innermost.
fn by(columns: &[GroupColumn]) -> TaskGrouping {
    columns.iter().fold(TaskGrouping::NONE, |grouping, column| grouping.with_toggled(*column))
}

/// Covers TASKLIST-038: a column that is chosen becomes the innermost level, and one that is chosen again goes, whichever level it was.
#[test]
fn with_toggled_when_columns_are_chosen_should_add_each_at_the_inside_and_take_it_away_again() {
    // Arrange
    let every_column = by(&[GroupColumn::File, GroupColumn::Project, GroupColumn::Priority, GroupColumn::Path]);

    // Act
    let without_the_outermost = every_column.with_toggled(GroupColumn::File);
    let back_again = without_the_outermost.with_toggled(GroupColumn::File);
    let without_any = GroupColumn::ALL.into_iter().fold(every_column, TaskGrouping::with_toggled);

    // Assert
    let levels = |grouping: TaskGrouping| grouping.levels().collect::<Vec<_>>();
    assert_eq!(levels(every_column), [GroupColumn::File, GroupColumn::Project, GroupColumn::Priority, GroupColumn::Path]);
    assert_eq!(levels(without_the_outermost), [GroupColumn::Project, GroupColumn::Priority, GroupColumn::Path]);
    assert_eq!(levels(back_again), [GroupColumn::Project, GroupColumn::Priority, GroupColumn::Path, GroupColumn::File]);
    assert_eq!((without_any, levels(without_any)), (TaskGrouping::NONE, Vec::new()));
    assert_eq!([every_column, without_the_outermost].map(|grouping| grouping.has(GroupColumn::File)), [true, false]);
}

/// Covers TASKLIST-070: the settings hold the names of the columns in their order, or nothing, which is also the value at first. A single column is written
/// as before there were several levels.
#[test]
fn serialize_when_read_back_should_be_the_same_grouping() {
    // Arrange
    let groupings = [TaskGrouping::NONE, by(&[GroupColumn::Project]), by(&[GroupColumn::Project, GroupColumn::Priority])];

    // Act
    let written = groupings.map(|grouping| serde_json::to_value(grouping).unwrap_or_default());
    let read = written.clone().map(|value| serde_json::from_value::<TaskGrouping>(value).ok());

    // Assert
    assert_eq!(written, [Value::Null, json!("project"), json!("project-then-priority")]);
    assert_eq!(read, groupings.map(Some));
    assert_eq!(GROUPING_SETTING.default, TaskGrouping::NONE);
}

/// Covers TASKLIST-070: a value that names a column twice, or one that there is not, is refused with a message that names it.
#[test]
fn deserialize_when_the_value_is_no_grouping_should_say_why() {
    // Arrange
    let wrong = [("project-then-project", "project"), ("project-then-line", "\"line\""), ("", "\"\""), ("project-then-", "\"\"")];

    // Act
    let refusals = wrong.map(|(value, _)| serde_json::from_value::<TaskGrouping>(json!(value)).map_err(|error| error.to_string()));

    // Assert
    for ((value, named), refusal) in wrong.into_iter().zip(refusals) {
        assert!(refusal.is_err_and(|message| message.contains(named)), "{value:?}");
    }
}
