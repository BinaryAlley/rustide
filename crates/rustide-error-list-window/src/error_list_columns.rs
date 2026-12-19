//! The columns of the Error List and what stands in them (ERRORLIST-003, ERRORLIST-004, ERRORLIST-028).

use std::path::Path;

use gpui::SharedString;
use rustide_theme::ThemeMetrics;
use rustide_user_interface::{ColumnListContent, ColumnWidth, ErrorListRows, ListCell, ListColumn, severity_icon, severity_name};
use rustide_workspace::EntryPlace;

/// The column with the message's text.
const DESCRIPTION: &str = "description";

/// The column with the file's name.
const FILE: &str = "file";

/// Returns the columns, as wide as `metrics` say, and what the list shows in them.
pub(crate) fn error_list_content(metrics: &ThemeMetrics) -> ColumnListContent<ErrorListRows> {
    let column = |id: &'static str, heading: &'static str, width: ColumnWidth| ListColumn { id, heading, width, has_tooltip: false };
    ColumnListContent {
        columns: vec![
            column("severity", "", ColumnWidth::Fixed(metrics.error_list_severity_width)),
            column("code", "Code", ColumnWidth::Fixed(metrics.error_list_code_width)),
            ListColumn { has_tooltip: true, ..column(DESCRIPTION, "Description", ColumnWidth::Rest) },
            column("project", "Project", ColumnWidth::Fixed(metrics.error_list_project_width)),
            ListColumn { has_tooltip: true, ..column(FILE, "File", ColumnWidth::Fixed(metrics.error_list_file_width)) },
            column("line", "Line", ColumnWidth::Fixed(metrics.error_list_line_width)),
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
