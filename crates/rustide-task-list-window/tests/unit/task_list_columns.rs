//! Unit tests for [`task_list_content`].

use std::{collections::HashSet, path::Path, sync::Arc};

use rustide_theme::Theme;
use rustide_user_interface::{ColumnArrangement, ColumnWidth, ListCell, RowExpansion};

use crate::{
    task_column::TaskColumn,
    task_file::{TaskFile, TaskProject},
    task_grouping::TaskGrouping,
    task_list::{Task, TaskList},
    task_list_columns::{cells, full_text, task_list_content},
    task_rows::{Arrangement, TaskGroup, TaskRows},
    task_token::TaskPriority,
    task_view::{GroupColumn, ScopeFiles, TaskView},
    token_finder::FoundTask,
};

/// Returns the rows of three tasks of the file `Cart.cs` of the project `App`, one of each priority, in the lines 1 to 3: in groups by `columns`, of which
/// the outermost ones of `collapsed` are collapsed, and with the columns `shown`.
fn rows(columns: &[GroupColumn], collapsed: &[&str], shown: &[TaskColumn]) -> TaskRows {
    let folder = Path::new("shop");
    let project = Arc::new(TaskProject::new("App", &folder.join("App.csproj")));
    let file = Arc::new(TaskFile::new(&folder.join("Cart.cs"), Some(project)));
    let task = |id: u64, priority: TaskPriority, description: &str| Task {
        id,
        file: Arc::clone(&file),
        found: FoundTask { token: "TODO".into(), priority, description: description.into(), line: u32::try_from(id).unwrap_or(1), column: 4 },
    };
    let tasks = [task(1, TaskPriority::High, "URGENT: pay"), task(2, TaskPriority::Normal, "TODO: count"), task(3, TaskPriority::Low, "LATER: tidy")];
    let list = Arc::new(TaskList::new(tasks.into_iter(), 0, 0));
    let keys: HashSet<u64> = columns.first().into_iter().flat_map(|column| collapsed.iter().map(|name| TaskGroup::key_of(*column, name))).collect();
    let grouping = columns.iter().fold(TaskGrouping::NONE, |outer, column| outer.with_toggled(*column));
    let view = TaskView { scope: ScopeFiles::All, search: String::new(), shown_columns: shown.to_vec(), sorting: None, grouping, collapsed: Arc::new(keys) };
    let arrangement = Arc::new(Arrangement::new(&list, &view));
    TaskRows::new(list, arrangement, Arc::default())
}

/// Returns the columns that are shown at first.
fn shown_at_first() -> Vec<TaskColumn> {
    TaskColumn::shown(&ColumnArrangement::DEFAULT)
}

/// Covers TASKLIST-003 and TASKLIST-004: the columns in their order, with the widths of the theme, the description taking the rest, and tooltips for the
/// description and the file.
#[test]
fn task_list_content_when_created_should_have_the_columns_with_their_headings_and_widths() {
    // Arrange
    let metrics = Theme::dark().metrics;

    // Act
    let content = task_list_content(&metrics);

    // Assert
    let seen: Vec<_> = content.columns.iter().map(|column| (column.id, column.heading, column.has_tooltip)).collect();
    let expected = [
        ("priority", "", false),
        ("description", "Description", true),
        ("project", "Project", false),
        ("path", "Path", false),
        ("file", "File", true),
        ("line", "Line", false),
        ("column", "Column", false),
    ];
    assert_eq!(seen, expected);
    let widths: Vec<ColumnWidth> = content.columns.iter().map(|column| column.width).collect();
    let expected_widths = [
        ColumnWidth::Fixed(metrics.task_list_priority_width),
        ColumnWidth::Rest,
        ColumnWidth::Fixed(metrics.task_list_project_width),
        ColumnWidth::Fixed(metrics.task_list_path_width),
        ColumnWidth::Fixed(metrics.task_list_file_width),
        ColumnWidth::Fixed(metrics.task_list_line_width),
        ColumnWidth::Fixed(metrics.task_list_column_width),
    ];
    assert_eq!(widths, expected_widths);
}

/// Covers TASKLIST-012: a task has a glyph for High and for Low and none for Normal, and its texts in the other columns.
#[test]
fn cells_when_the_row_is_a_task_should_have_the_glyph_of_its_priority_and_its_texts() {
    // Arrange
    let tasks = rows(&[], &[], &shown_at_first());
    let folder = Path::new("shop").display().to_string();

    // Act
    let of_rows = [0, 1, 2, 3].map(|position| cells(&tasks, position));

    // Assert
    let texts = |description: &str, line: &str| [description, "App", folder.as_str(), "Cart.cs", line, "4"].map(ListCell::text).to_vec();
    let with_glyph = |glyph: ListCell, description: &str, line: &str| [vec![glyph], texts(description, line)].concat();
    let expected = [
        with_glyph(ListCell::icon("priority-high", "High"), "URGENT: pay", "1"),
        with_glyph(ListCell::text(""), "TODO: count", "2"),
        with_glyph(ListCell::icon("priority-low", "Low"), "LATER: tidy", "3"),
        Vec::new(),
    ];
    assert_eq!(of_rows, expected);
}

/// Covers TASKLIST-038: the row of a group has its name and number in bold with its expander across all columns, further right by its level, and the cells
/// of the tasks are as without groups.
#[test]
fn cells_when_the_tasks_are_grouped_should_have_the_name_of_the_group_across_the_columns() {
    // Arrange
    let grouped = rows(&[GroupColumn::Priority, GroupColumn::Project], &["Normal"], &shown_at_first());

    // Act
    let of_rows = [0, 1, 2, 3].map(|position| cells(&grouped, position));

    // Assert
    let [high, inner, task, normal] = of_rows;
    let label = |text: &str, expansion: RowExpansion, level: usize| {
        let name = ListCell::text(text).bold().with_expansion(expansion).at_level(level).across_the_columns();
        [vec![name], vec![ListCell::text(""); TaskColumn::ALL.len() - 1]].concat()
    };
    assert_eq!(high, label("High (1)", RowExpansion::Expanded, 0));
    assert_eq!(inner, label("App (1)", RowExpansion::Expanded, 1));
    assert_eq!(normal, label("Normal (1)", RowExpansion::Collapsed, 0));
    assert_eq!(task, cells(&rows(&[], &[], &shown_at_first()), 0));
}

/// Covers TASKLIST-004 and TASKLIST-038: the whole description, the full path of the file and the whole name of a group show in a tooltip.
#[test]
fn full_text_when_asked_for_a_cell_should_return_the_whole_text_of_the_columns_with_tooltips() {
    // Arrange
    let grouped = rows(&[GroupColumn::Project], &[], &[TaskColumn::Priority, TaskColumn::File]);
    let path = Path::new("shop").join("Cart.cs").display().to_string();

    // Act
    let of_group = full_text(&grouped, 0, "priority").map(|text| text.to_string());
    let of_task = ["description", "file", "project", "line", "no-such-column"].map(|column| full_text(&grouped, 1, column).map(|text| text.to_string()));
    let of_no_row = full_text(&grouped, 9, "description");

    // Assert
    assert_eq!(of_group, Some("App (3)".to_owned()));
    assert_eq!(of_task, [Some("URGENT: pay".to_owned()), Some(path), None, None, None]);
    assert_eq!(of_no_row, None);
}
