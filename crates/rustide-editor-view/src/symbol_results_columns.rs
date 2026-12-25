//! The columns of the Find Symbol Results window and what stands in them (GODEF-004, GODEF-017, GODEF-018).

use gpui::SharedString;
use rustide_commands::CommandId;
use rustide_theme::ThemeMetrics;
use rustide_user_interface::{ArrangedColumns, ColumnArrangement, ColumnListContent, ColumnWidth, ListCell, ListColumn, RowExpansion, Setting};

use crate::symbol_results_rows::{SymbolResultRowRef, SymbolResultsRows};

/// How the user arranged the columns (GODEF-021).
pub(crate) const COLUMNS_SETTING: Setting<ColumnArrangement> = Setting {
    name: "symbol-results.columns",
    default: ColumnArrangement::DEFAULT,
    description: "The columns of the Find Symbol Results window: their order and the widths of those that were dragged.",
};

/// The columns with the commands that arrange them as the mouse does (LISTCOL-011). Code stays the first one, because the strip of the groups is drawn over it
/// (LISTCOL-009).
pub(crate) const ARRANGED_COLUMNS: ArrangedColumns = ArrangedColumns {
    move_command: (CommandId::new("symbol-results.move-column"), "Move Symbol Results Column"),
    width_command: (CommandId::new("symbol-results.set-column-width"), "Set Width of Symbol Results Column"),
    setting: COLUMNS_SETTING,
    tables: &[&[CODE, FILE, LINE, COLUMN, PROJECT, PATH]],
    is_first_fixed: true,
};

/// The column with the declaration's label.
pub(crate) const CODE: &str = "code";
/// The column with the file's name.
const FILE: &str = "file";
/// The column with the line where the name begins.
const LINE: &str = "line";
/// The column with the column where the name begins.
const COLUMN: &str = "col";
/// The column with the project's name.
const PROJECT: &str = "project";
/// The column with the file's whole path.
const PATH: &str = "path";

/// Returns the columns of the Find Symbol Results window, as wide as `metrics` say, and what the list shows in them.
pub(crate) fn symbol_results_content(metrics: &ThemeMetrics) -> ColumnListContent<SymbolResultsRows> {
    let column = |id: &'static str, heading: &'static str, width: ColumnWidth, has_tooltip: bool| ListColumn { id, heading, width, has_tooltip };
    ColumnListContent {
        columns: vec![
            column(CODE, "Code", ColumnWidth::Rest, true),
            column(FILE, "File", ColumnWidth::Fixed(metrics.find_results_file_width), true),
            column(LINE, "Line", ColumnWidth::Fixed(metrics.find_results_number_width), false),
            column(COLUMN, "Col", ColumnWidth::Fixed(metrics.find_results_number_width), false),
            column(PROJECT, "Project", ColumnWidth::Fixed(metrics.symbol_results_project_width), false),
            column(PATH, "Path", ColumnWidth::Fixed(metrics.find_results_path_width), true),
        ],
        cells,
        full_text,
    }
}

/// Returns the cells of the row at `position`, in the order of the columns. A group's heading shows its expander and its name and count in the first
/// column (GODEF-017). A place shows its code under its group, each part in the color of its classification (GODEF-018).
fn cells(rows: &SymbolResultsRows, position: usize) -> Vec<ListCell> {
    let empty = || ListCell::text("");
    match rows.row_at(position) {
        Some(SymbolResultRowRef::Group(group)) => {
            let expansion = if rows.is_collapsed_at(position) { RowExpansion::Collapsed } else { RowExpansion::Expanded };
            let name = ListCell::text(&format!("{} ({})", group.project, group.count)).bold().with_expansion(expansion);
            vec![name, empty(), empty(), empty(), empty(), empty()]
        }
        Some(SymbolResultRowRef::Location(entry)) => vec![
            ListCell::classified_text(entry.code_parts.iter().map(|part| (part.text.as_str(), part.classification))).under_group(),
            ListCell::text(&entry.file_name),
            ListCell::text(&entry.start_line.to_string()),
            ListCell::text(&entry.start_column.to_string()),
            ListCell::text(&entry.project),
            ListCell::text(&entry.path_text),
        ],
        None => Vec::new(),
    }
}

/// Returns the whole text behind the cell in the column with an id, of the place at `position`, or `None` when there is none.
fn full_text(rows: &SymbolResultsRows, position: usize, column: &'static str) -> Option<SharedString> {
    let entry = rows.entry_at(position)?;
    match column {
        CODE => Some(SharedString::from(entry.code.clone())),
        FILE => Some(SharedString::from(entry.file_name.clone())),
        PATH => Some(SharedString::from(entry.path_text.clone())),
        _ => None,
    }
}
