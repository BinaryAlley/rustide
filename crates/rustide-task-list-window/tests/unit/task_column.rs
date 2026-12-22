//! Unit tests for [`TaskColumn`].

use rustide_user_interface::ColumnArrangement;

use crate::task_column::{HIDDEN_AT_FIRST, TaskColumn};

#[test]
fn from_id_when_given_each_id_should_return_its_column_and_none_for_another_text() {
    // Arrange
    let ids = TaskColumn::ALL.map(TaskColumn::id);

    // Act
    let columns = ids.map(TaskColumn::from_id);

    // Assert
    assert_eq!(columns, TaskColumn::ALL.map(Some));
    assert_eq!([TaskColumn::from_id("Priority"), TaskColumn::from_id("project-rank"), TaskColumn::from_id("")], [None; 3]);
}

/// Covers TASKLIST-061: a column that is not known is refused with a message that names it and those that there are.
#[test]
fn from_argument_when_the_id_is_not_known_should_name_it_and_the_columns_that_there_are() {
    // Arrange
    let unknown = "project-rank";

    // Act
    let refusal = TaskColumn::from_argument(unknown).expect_err("there is no such column");

    // Assert
    assert!(refusal.contains("\"project-rank\""), "{refusal}");
    assert!(TaskColumn::ALL.iter().all(|column| refusal.contains(column.id())), "{refusal}");
    assert_eq!(TaskColumn::from_argument("line"), Ok(TaskColumn::Line));
}

/// Covers TASKLIST-003 and TASKLIST-033: the priority has no heading, and the menu calls it Priority.
#[test]
fn heading_when_the_column_is_the_priority_should_be_empty_and_the_label_otherwise() {
    // Arrange
    let columns = TaskColumn::ALL;

    // Act
    let headings = columns.map(TaskColumn::heading);

    // Assert
    assert_eq!(headings, ["", "Description", "Project", "Path", "File", "Line", "Column"]);
    assert_eq!(TaskColumn::Priority.label(), "Priority");
}

/// Covers TASKLIST-003: Path and Column are hidden until the user shows them.
#[test]
fn shown_when_the_user_arranged_nothing_should_leave_out_the_path_and_the_column() {
    // Arrange
    let arrangement = ColumnArrangement::DEFAULT;

    // Act
    let shown = TaskColumn::shown(&arrangement);

    // Assert
    assert_eq!(shown, [TaskColumn::Priority, TaskColumn::Description, TaskColumn::Project, TaskColumn::File, TaskColumn::Line]);
    assert_eq!(HIDDEN_AT_FIRST, ["path", "column"]);
}

/// Covers TASKLIST-033: choosing a column shows it if it is hidden and hides it if it is shown, whichever it was at first.
#[test]
fn toggled_in_when_run_for_each_column_should_turn_it_around_and_back() {
    for column in TaskColumn::ALL {
        // Arrange
        let at_first = column.is_hidden(&ColumnArrangement::DEFAULT);

        // Act
        let once = column.toggled_in(ColumnArrangement::DEFAULT);
        let twice = column.toggled_in(once.clone());

        // Assert
        assert_eq!((column.is_hidden(&once), column.is_hidden(&twice)), (!at_first, at_first), "column: {column:?}");
        assert_eq!(TaskColumn::shown(&once).contains(&column), at_first, "column: {column:?}");
    }
}
