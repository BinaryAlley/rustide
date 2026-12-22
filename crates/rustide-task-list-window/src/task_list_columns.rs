//! The columns of the Task List's window and what stands in them (TASKLIST-003, TASKLIST-004, TASKLIST-012, TASKLIST-038).

use gpui::SharedString;
use rustide_theme::ThemeMetrics;
use rustide_user_interface::{ColumnListContent, ColumnWidth, ListCell, ListColumn, RowExpansion};

use crate::{
    task_column::TaskColumn,
    task_rows::{TaskRow, TaskRows},
    task_token::TaskPriority,
};

/// Returns the columns, as wide as `metrics` say, and what the list shows in them.
pub(crate) fn task_list_content(metrics: &ThemeMetrics) -> ColumnListContent<TaskRows> {
    let width = |column: TaskColumn| match column {
        TaskColumn::Priority => ColumnWidth::Fixed(metrics.task_list_priority_width),
        TaskColumn::Description => ColumnWidth::Rest,
        TaskColumn::Project => ColumnWidth::Fixed(metrics.task_list_project_width),
        TaskColumn::Path => ColumnWidth::Fixed(metrics.task_list_path_width),
        TaskColumn::File => ColumnWidth::Fixed(metrics.task_list_file_width),
        TaskColumn::Line => ColumnWidth::Fixed(metrics.task_list_line_width),
        TaskColumn::Column => ColumnWidth::Fixed(metrics.task_list_column_width),
    };
    let list_column = |column: TaskColumn| ListColumn {
        id: column.id(),
        heading: column.heading(),
        width: width(column),
        has_tooltip: matches!(column, TaskColumn::Description | TaskColumn::File),
    };
    ColumnListContent { columns: TaskColumn::ALL.map(list_column).to_vec(), cells, full_text }
}

/// Returns the cells of the row at `position`, in the order of the columns. The row of a group has its name, in bold and with its expander, in one column
/// and nothing in the others, and the tasks of a group begin further right in that column.
fn cells(rows: &TaskRows, position: usize) -> Vec<ListCell> {
    let in_label_column = |column: TaskColumn| rows.label_column() == Some(column);
    match rows.row(position) {
        None => Vec::new(),
        Some(TaskRow::Group(group)) => {
            let expansion = if group.is_expanded { RowExpansion::Expanded } else { RowExpansion::Collapsed };
            let cell = |column: TaskColumn| {
                if in_label_column(column) { ListCell::text(&group.text()).bold().with_expansion(expansion) } else { ListCell::text("") }
            };
            TaskColumn::ALL.map(cell).to_vec()
        }
        Some(TaskRow::Task { task, place, level }) => {
            let cell = |column: TaskColumn| match column {
                TaskColumn::Priority => priority_cell(task.found.priority),
                TaskColumn::Description | TaskColumn::Project | TaskColumn::Path | TaskColumn::File | TaskColumn::Line | TaskColumn::Column => {
                    ListCell::text(&task.text(column, place)).at_level(if in_label_column(column) { level } else { 0 })
                }
            };
            TaskColumn::ALL.map(cell).to_vec()
        }
    }
}

/// Returns the cell with the glyph of `priority`. A task of the priority Normal has none (TASKLIST-012).
fn priority_cell(priority: TaskPriority) -> ListCell {
    match priority {
        TaskPriority::High => ListCell::icon("priority-high", priority.label()),
        TaskPriority::Normal => ListCell::text(""),
        TaskPriority::Low => ListCell::icon("priority-low", priority.label()),
    }
}

/// Returns the whole description of the task at `position`, or the full path of its file, for their columns (TASKLIST-004), and the whole name of a group.
fn full_text(rows: &TaskRows, position: usize, id: &'static str) -> Option<SharedString> {
    let column = TaskColumn::from_id(id)?;
    match (rows.row(position)?, column) {
        (TaskRow::Group(group), _) => (rows.label_column() == Some(column)).then(|| group.text().into()),
        (TaskRow::Task { task, .. }, TaskColumn::Description) => Some(SharedString::from(task.found.description.to_string())),
        (TaskRow::Task { task, .. }, TaskColumn::File) => Some(task.file.path.display().to_string().into()),
        (TaskRow::Task { .. }, TaskColumn::Priority | TaskColumn::Project | TaskColumn::Path | TaskColumn::Line | TaskColumn::Column) => None,
    }
}

#[cfg(test)]
#[path = "../tests/unit/task_list_columns.rs"]
mod tests;
