//! The columns of the Error List and what stands in them (ERRORLIST-003, ERRORLIST-004, ERRORLIST-028).

use std::path::Path;

use gpui::SharedString;
use rustide_commands::CommandId;
use rustide_theme::ThemeMetrics;
use rustide_user_interface::{
    ArrangedColumns, ColumnArrangement, ColumnListContent, ColumnWidth, ErrorListRows, ListCell, ListColumn, Setting, severity_icon, severity_name,
};
use rustide_workspace::EntryPlace;

/// How the user arranged the columns (ERRORLIST-018).
pub(crate) const COLUMNS_SETTING: Setting<ColumnArrangement> = Setting {
    name: "error-list.columns",
    default: ColumnArrangement::DEFAULT,
    description: "The columns of the Error List: their order and the widths of those that were dragged.",
};

/// The columns with the commands that arrange them as the mouse does (ERRORLIST-061, LISTCOL-011).
pub(crate) const ARRANGED_COLUMNS: ArrangedColumns = ArrangedColumns {
    move_command: (CommandId::new("error-list.move-column"), "Move Error List Column"),
    width_command: (CommandId::new("error-list.set-column-width"), "Set Width of Error List Column"),
    setting: COLUMNS_SETTING,
    tables: &[&[SEVERITY, CODE, DESCRIPTION, PROJECT, FILE, LINE]],
    is_first_fixed: false,
};

/// The column with the glyph of the severity.
pub(crate) const SEVERITY: &str = "severity";

/// The column with the code.
const CODE: &str = "code";

/// The column with the project's name.
const PROJECT: &str = "project";

/// The column with the line.
const LINE: &str = "line";

/// The column with the message's text.
pub(crate) const DESCRIPTION: &str = "description";

/// The column with the file's name.
const FILE: &str = "file";

/// Returns the columns, as wide as `metrics` say, and what the list shows in them.
pub(crate) fn error_list_content(metrics: &ThemeMetrics) -> ColumnListContent<ErrorListRows> {
    let column = |id: &'static str, heading: &'static str, width: ColumnWidth| ListColumn { id, heading, width, has_tooltip: false };
    ColumnListContent {
        columns: vec![
            column(SEVERITY, "", ColumnWidth::Fixed(metrics.error_list_severity_width)),
            column(CODE, "Code", ColumnWidth::Fixed(metrics.error_list_code_width)),
            ListColumn { has_tooltip: true, ..column(DESCRIPTION, "Description", ColumnWidth::Rest) },
            column(PROJECT, "Project", ColumnWidth::Fixed(metrics.error_list_project_width)),
            ListColumn { has_tooltip: true, ..column(FILE, "File", ColumnWidth::Fixed(metrics.error_list_file_width)) },
            column(LINE, "Line", ColumnWidth::Fixed(metrics.error_list_line_width)),
        ],
        cells,
        full_text,
    }
}

/// Returns the cells of the entry at `position`, in the order of the columns. What an entry does not have is empty.
fn cells(rows: &ErrorListRows, position: usize) -> Vec<ListCell> {
    let Some(listed) = rows.entry_at(position) else { return Vec::new() };
    let entry = &*listed.entry;
    let place = entry.place.as_ref();
    let line = place.and_then(|known| known.start).map_or_else(String::new, |start| start.line.to_string());
    vec![
        ListCell::icon(severity_icon(entry.severity), severity_name(entry.severity)),
        ListCell::text(entry.code.as_deref().unwrap_or_default()),
        ListCell::text(&entry.description),
        ListCell::text(entry.project.as_ref().map_or("", |project| project.name.as_str())),
        ListCell::text(&place.map_or_else(String::new, file_name)),
        ListCell::text(&line),
    ]
}

/// Returns the whole description of the entry at `position`, or the full path of its file, for their columns.
fn full_text(rows: &ErrorListRows, position: usize, column: &'static str) -> Option<SharedString> {
    let entry = &rows.entry_at(position)?.entry;
    match column {
        DESCRIPTION => Some(SharedString::from(entry.description.clone())),
        FILE => entry.place.as_ref().map(|place| SharedString::from(place.path.display().to_string())),
        _ => None,
    }
}

/// Returns the name of the file at `place` without its folder, or the whole path when it does not end in a name.
fn file_name(place: &EntryPlace) -> String {
    let path: &Path = &place.path;
    path.file_name().map_or_else(|| path.display().to_string(), |name| name.to_string_lossy().into_owned())
}
