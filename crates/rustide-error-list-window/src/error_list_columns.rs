//! What the list control shows in the columns of the Error List (ERRORLIST-003, ERRORLIST-004, ERRORLIST-022, ERRORLIST-028).

use gpui::SharedString;
use rustide_commands::CommandId;
use rustide_theme::ThemeMetrics;
use rustide_user_interface::{
    ArrangedColumns, ColumnListContent, ColumnWidth, ERROR_COLUMNS_SETTING, ErrorColumn, ErrorListRows, ErrorListService, ListCell, ListColumn, severity_icon,
    severity_name,
};

/// The columns with the commands that arrange them as the mouse does (ERRORLIST-061, LISTCOL-011).
pub(crate) const ARRANGED_COLUMNS: ArrangedColumns = ArrangedColumns {
    move_command: (CommandId::new("error-list.move-column"), "Move Error List Column"),
    width_command: (CommandId::new("error-list.set-column-width"), "Set Width of Error List Column"),
    setting: ERROR_COLUMNS_SETTING,
    tables: &[ErrorColumn::IDS],
    is_first_fixed: false,
};

/// Returns the columns, as wide as `metrics` say, and what the list shows in them.
pub(crate) fn error_list_content(metrics: &ThemeMetrics) -> ColumnListContent<ErrorListRows> {
    let column = |column: ErrorColumn| {
        let (width, has_tooltip) = match column {
            ErrorColumn::Severity => (ColumnWidth::Fixed(metrics.error_list_severity_width), false),
            ErrorColumn::Code => (ColumnWidth::Fixed(metrics.error_list_code_width), false),
            ErrorColumn::Description => (ColumnWidth::Rest, true),
            ErrorColumn::Project => (ColumnWidth::Fixed(metrics.error_list_project_width), false),
            ErrorColumn::File => (ColumnWidth::Fixed(metrics.error_list_file_width), true),
            ErrorColumn::Line => (ColumnWidth::Fixed(metrics.error_list_line_width), false),
        };
        ListColumn { id: column.id(), heading: column.heading(), width, has_tooltip }
    };
    ColumnListContent { columns: ErrorColumn::ALL.map(column).to_vec(), cells, full_text }
}

/// Returns the cells of the entry at `position`, in the order of the columns. What an entry does not have is empty. The text that was searched for stands out.
fn cells(rows: &ErrorListRows, position: usize) -> Vec<ListCell> {
    let Some(listed) = rows.entry_at(position) else { return Vec::new() };
    let cell = |column: ErrorColumn| {
        if column == ErrorColumn::Severity {
            return ListCell::icon(severity_icon(listed.entry.severity), severity_name(listed.entry.severity));
        }
        let text = column.text(listed);
        let shown = ListCell::text(&text).with_search(rows.search());
        if column == ErrorColumn::Code && ErrorListService::has_help(listed) { shown.linked() } else { shown }
    };
    ErrorColumn::ALL.map(cell).to_vec()
}

/// Returns the whole description of the entry at `position`, or the full path of its file, for their columns.
fn full_text(rows: &ErrorListRows, position: usize, column: &'static str) -> Option<SharedString> {
    let entry = &rows.entry_at(position)?.entry;
    match ErrorColumn::from_id(column)? {
        ErrorColumn::Description => Some(SharedString::from(entry.description.clone())),
        ErrorColumn::File => entry.place.as_ref().map(|place| SharedString::from(place.path.display().to_string())),
        ErrorColumn::Severity | ErrorColumn::Code | ErrorColumn::Project | ErrorColumn::Line => None,
    }
}
