//! Unit tests for [`TaskList`].

use std::{path::Path, sync::Arc};

use rustide_user_interface::SortValue;

use crate::{
    task_column::TaskColumn,
    task_file::{TaskFile, TaskProject},
    task_list::{MOST_TASKS, Task, TaskList, TaskPlace},
    task_token::TaskPriority,
    token_finder::FoundTask,
};

/// Returns the task `id` of the file `Cart.cs` of the project `Shop.App`, which says `description` in the line `line` at the column 5.
fn task(id: u64, description: &str, line: u32) -> Task {
    let folder = Path::new("shop");
    let project = Arc::new(TaskProject::new("Shop.App", &folder.join("Shop.App.csproj")));
    let file = Arc::new(TaskFile::new(&folder.join("Cart.cs"), Some(project)));
    Task { id, file, found: FoundTask { token: "TODO".into(), priority: TaskPriority::High, description: description.into(), line, column: 5 } }
}

#[test]
fn new_when_given_tasks_should_keep_them_in_their_order_and_find_each_by_its_id() {
    // Arrange
    let tasks = [task(7, "TODO: first", 3), task(2, "TODO: second", 1)];

    // Act
    let list = TaskList::new(tasks.clone().into_iter(), 4, 5);

    // Assert
    assert_eq!(list.tasks(), tasks);
    assert_eq!([list.task(2), list.task(7), list.task(3)], [tasks.get(1), tasks.first(), None]);
    assert_eq!([list.at(0), list.at(2)], [tasks.first(), None]);
    assert_eq!((list.unread_files, list.files_left_out, list.is_cut_off), (4, 5, false));
}

/// Covers TASKLIST-014: at most 100,000 tasks are kept, the first ones, and the list says that some are left out.
#[test]
fn new_when_there_are_more_tasks_than_the_list_keeps_should_keep_the_first_and_say_so() {
    // Arrange
    let shared = task(0, "TODO: many", 1);
    let numbered = |count: usize| (0..count).map(|number| Task { id: u64::try_from(number).unwrap_or(u64::MAX), ..shared.clone() });

    // Act
    let exactly = TaskList::new(numbered(MOST_TASKS), 0, 0);
    let one_more = TaskList::new(numbered(MOST_TASKS.saturating_add(1)), 0, 0);

    // Assert
    assert_eq!((exactly.tasks().len(), exactly.is_cut_off), (MOST_TASKS, false));
    assert_eq!((one_more.tasks().len(), one_more.is_cut_off), (MOST_TASKS, true));
    assert!(one_more.task(u64::try_from(MOST_TASKS).unwrap_or(u64::MAX)).is_none(), "the task that was left out is not found");
}

#[test]
fn default_when_created_should_have_no_task() {
    // Arrange
    let list = TaskList::default();

    // Act
    let found = (list.tasks().len(), list.task(1).is_some(), list.is_cut_off);

    // Assert
    assert_eq!(found, (0, false, false));
}

/// Covers TASKLIST-003 and TASKLIST-012: what a task says in each column, with the line and the column of where its token stands now.
#[test]
fn text_when_asked_for_each_column_should_say_what_the_row_shows() {
    // Arrange
    let shown = task(1, "TODO: weigh the parcel", 3);
    let place = TaskPlace { line: 12, column: 9 };

    // Act
    let texts = TaskColumn::ALL.map(|column| shown.text(column, place).into_owned());

    // Assert
    let folder = Path::new("shop").display().to_string();
    assert_eq!(texts, ["High", "TODO: weigh the parcel", "Shop.App", folder.as_str(), "Cart.cs", "12", "9"].map(str::to_owned));
    assert_eq!(shown.found_place(), TaskPlace { line: 3, column: 5 });
}

/// Covers TASKLIST-031: lines and columns sort as numbers, the priority as High, Normal, Low, and the others as texts.
#[test]
fn sort_value_when_asked_for_each_column_should_be_a_number_for_the_places_and_the_priority() {
    // Arrange
    let sorted = task(1, "TODO: weigh the parcel", 30);

    // Act
    let values = TaskColumn::ALL.map(|column| sorted.sort_value(column));

    // Assert
    let folder = Path::new("shop").display().to_string();
    let expected = [
        SortValue::Number(TaskPriority::High.rank()),
        SortValue::Text("TODO: weigh the parcel"),
        SortValue::Text("Shop.App"),
        SortValue::Text(&folder),
        SortValue::Text("Cart.cs"),
        SortValue::Number(30),
        SortValue::Number(5),
    ];
    assert_eq!(values, expected);
}
