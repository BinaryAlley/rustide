//! The columns of the Find Symbol Results window and what stands in them (GODEF-004, GODEF-017, GODEF-018, FINDREF-007 to FINDREF-010).

use std::iter;

use gpui::SharedString;
use rustide_commands::CommandId;
use rustide_theme::ThemeMetrics;
use rustide_user_interface::{ArrangedColumns, ColumnArrangement, ColumnListContent, ColumnWidth, ListCell, ListColumn, RowExpansion, Setting};

use crate::{
    completion_popup::icon_name,
    symbol_result_arrangement::{SymbolResultGroup, kind_text},
    symbol_result_grouping::GroupLevel,
    symbol_results_rows::{SymbolResultEntry, SymbolResultRowRef, SymbolResultsRows},
};

/// How the user arranged the columns (GODEF-021).
pub(crate) const COLUMNS_SETTING: Setting<ColumnArrangement> = Setting {
    name: "symbol-results.columns",
    default: ColumnArrangement::DEFAULT,
    description: "The columns of the Find Symbol Results window: the hidden ones, their order, the widths of those that were dragged, and whether the widths are locked.",
};

/// The columns with the commands that arrange them as the mouse does (LISTCOL-011). Code stays the first one, because the strip of the groups is drawn over it
/// (LISTCOL-009).
pub(crate) const ARRANGED_COLUMNS: ArrangedColumns = ArrangedColumns {
    move_command: (CommandId::new("symbol-results.move-column"), "Move Symbol Results Column"),
    width_command: (CommandId::new("symbol-results.set-column-width"), "Set Width of Symbol Results Column"),
    setting: COLUMNS_SETTING,
    tables: &[&[CODE, FILE, LINE, COLUMN, PROJECT, PATH], &[CODE, FILE, LINE, COLUMN, PROJECT, KIND, PATH]],
    is_first_fixed: true,
};

/// The columns with their headings, as the results of Find All References have them. Those of Go To Implementation have no Kind.
pub(crate) const COLUMNS: [(&str, &str); 7] =
    [(CODE, "Code"), (FILE, "File"), (LINE, "Line"), (COLUMN, "Col"), (PROJECT, "Project"), (KIND, "Kind"), (PATH, "Path")];

/// The column with the declaration's label, or the line of code that uses it.
pub(crate) const CODE: &str = "code";
/// The column with the file's name.
const FILE: &str = "file";
/// The column with the line where the name begins.
const LINE: &str = "line";
/// The column with the column where the name begins.
pub(crate) const COLUMN: &str = "col";
/// The column with the project's name.
const PROJECT: &str = "project";
/// The column with how a place uses the symbol (FINDREF-010).
pub(crate) const KIND: &str = "kind";
/// The only column of the list view, with the whole line of a result.
pub(crate) const TEXT: &str = "text";
/// The only column of the list by file, with the heading of a file or a place (REFHINT-054).
pub(crate) const PLACE: &str = "place";
/// The column with the file's whole path.
const PATH: &str = "path";

/// Returns the columns of the Find Symbol Results window for implementations, as wide as `metrics` say, and what the list shows in them.
pub(crate) fn symbol_results_content(metrics: &ThemeMetrics) -> ColumnListContent<SymbolResultsRows> {
    let mut content = reference_content(metrics);
    content.columns.retain(|column| column.id != KIND);
    ColumnListContent { cells, ..content }
}

/// Returns the columns for references, which have one more (FINDREF-009).
pub(crate) fn reference_content(metrics: &ThemeMetrics) -> ColumnListContent<SymbolResultsRows> {
    let widths = [
        ColumnWidth::Rest,
        ColumnWidth::Fixed(metrics.find_results_file_width),
        ColumnWidth::Fixed(metrics.find_results_number_width),
        ColumnWidth::Fixed(metrics.find_results_number_width),
        ColumnWidth::Fixed(metrics.symbol_results_project_width),
        ColumnWidth::Fixed(metrics.symbol_results_kind_width),
        ColumnWidth::Fixed(metrics.find_results_path_width),
    ];
    let column = |((id, heading), width)| ListColumn { id, heading, width, has_tooltip: [CODE, FILE, PATH].contains(&id) };
    ColumnListContent { columns: COLUMNS.into_iter().zip(widths).map(column).collect(), cells: reference_cells, full_text }
}

/// Returns what the list view shows: one line for each result, as Copy writes it (FINDREF-017).
pub(crate) fn text_content() -> ColumnListContent<SymbolResultsRows> {
    ColumnListContent { columns: vec![ListColumn { id: TEXT, heading: "", width: ColumnWidth::Rest, has_tooltip: false }], cells: text_cells, full_text }
}

/// Returns what the list by file shows: a tree of the files and the places in them (REFHINT-054).
pub(crate) fn file_content() -> ColumnListContent<SymbolResultsRows> {
    ColumnListContent { columns: vec![ListColumn { id: PLACE, heading: "", width: ColumnWidth::Rest, has_tooltip: true }], cells: file_cells, full_text }
}

/// Returns the line that stands for `entry` where there are no columns (FINDREF-017).
pub(crate) fn result_line(rows: &SymbolResultsRows, entry: &SymbolResultEntry) -> String {
    format!("{}({}):{}", entry.file.path_text, rows.span(entry).start.line, entry.code)
}

/// Returns the cells of the row at `position` for implementations: those of [`reference_cells`] without the kind.
fn cells(rows: &SymbolResultsRows, position: usize) -> Vec<ListCell> {
    let of_references = reference_cells(rows, position);
    of_references.into_iter().zip(COLUMNS).filter(|(_, (id, _))| *id != KIND).map(|(cell, _)| cell).collect()
}

/// Returns the cells of the row at `position`, in the order of [`COLUMNS`]. A group's heading shows its expander and its name and count in the first column
/// (GODEF-017, FINDREF-007). A place shows its code under its group, each part in the color of its classification (GODEF-018), with the found name marked
/// (FINDREF-008).
fn reference_cells(rows: &SymbolResultsRows, position: usize) -> Vec<ListCell> {
    match rows.row_at(position) {
        Some(SymbolResultRowRef::Group(group)) => {
            let expansion = if rows.is_collapsed_at(position) { RowExpansion::Collapsed } else { RowExpansion::Expanded };
            let heading = heading_cell(rows, group).bold().at_level(group.level).with_expansion(expansion);
            iter::once(heading).chain(iter::repeat_n(ListCell::text(""), COLUMNS.len().saturating_sub(1))).collect()
        }
        Some(SymbolResultRowRef::Location(entry)) => {
            let start = rows.span(entry).start;
            let mut code = ListCell::classified_text(entry.code_parts.iter().map(|part| (part.text.as_str(), part.classification)));
            if let Some(level) = rows.depth().checked_sub(1) {
                code = code.under_group().at_level(level);
            }
            if let Some(usage) = &entry.usage {
                code = code.with_found_name(usage.name.clone());
            }
            vec![
                code,
                ListCell::text(&entry.file.name),
                ListCell::text(&start.line.to_string()),
                ListCell::text(&start.column.unwrap_or(entry.start_column).to_string()),
                ListCell::text(&entry.project),
                ListCell::text(entry.usage.as_ref().map_or("", |usage| kind_text(usage.kind))),
                ListCell::text(&entry.file.path_text),
            ]
        }
        None => Vec::new(),
    }
}

/// Returns the first cell of the heading of `group`: the name of the project, or the icon and the code of the definition, and how many places it holds.
fn heading_cell(rows: &SymbolResultsRows, group: &SymbolResultGroup) -> ListCell {
    let count = format!(" ({})", group.count);
    let definition = group.definition.filter(|_| group.named == GroupLevel::Definition).and_then(|number| rows.definition(number));
    let Some(shown) = definition else { return ListCell::text(&format!("{}{count}", group.project)) };
    let parts = shown.code.iter().map(|part| (part.text.as_str(), part.classification)).chain(iter::once((count.as_str(), None)));
    let cell = ListCell::classified_text(parts);
    match icon_name(shown.kind) {
        Some(icon) => cell.with_leading_icon(icon),
        None => cell,
    }
}

/// Returns the cell of the list view of the row at `position`, with the found name marked. It has no headings.
fn text_cells(rows: &SymbolResultsRows, position: usize) -> Vec<ListCell> {
    let Some(entry) = rows.entry_at(position) else { return Vec::new() };
    let line = result_line(rows, entry);
    let code_start = line.len().saturating_sub(entry.code.len());
    let cell = ListCell::long_text(&line);
    vec![match &entry.usage {
        Some(usage) => cell.with_found_name(usage.name.start.saturating_add(code_start)..usage.name.end.saturating_add(code_start)),
        None => cell,
    }]
}

/// Returns the cell of the list by file of the row at `position`: a folder with the name of the file in bold and the number of its places, or the icon of the
/// symbol, the line number and the code with the found name marked (REFHINT-054).
fn file_cells(rows: &SymbolResultsRows, position: usize) -> Vec<ListCell> {
    match rows.row_at(position) {
        Some(SymbolResultRowRef::Group(group)) => {
            let expansion = if rows.is_collapsed_at(position) { RowExpansion::Collapsed } else { RowExpansion::Expanded };
            let (folder, name) = rows.shown_path(&group.project);
            let bold = folder.len()..folder.len().saturating_add(name.len());
            vec![ListCell::text(&format!("{folder}{name} ({})", group.count)).with_bold_part(bold).in_tree(expansion)]
        }
        Some(SymbolResultRowRef::Location(entry)) => {
            let before = format!("{} : ", rows.span(entry).start.line);
            let parts = iter::once(before.as_str()).chain(entry.code_parts.iter().map(|part| part.text.as_str()));
            let mut cell = ListCell::classified_text(parts.map(|text| (text, None))).in_tree(RowExpansion::None);
            if let Some(usage) = &entry.usage {
                cell = cell.with_found_name(usage.name.start.saturating_add(before.len())..usage.name.end.saturating_add(before.len()));
                if let Some(icon) = rows.definition(usage.definition).and_then(|definition| icon_name(definition.kind)) {
                    cell = cell.with_leading_icon(icon);
                }
            }
            vec![cell]
        }
        None => Vec::new(),
    }
}

/// Returns the whole text behind the cell in the column with an id, of the place at `position`, or `None` when there is none.
fn full_text(rows: &SymbolResultsRows, position: usize, column: &'static str) -> Option<SharedString> {
    if column == PLACE {
        return match rows.row_at(position)? {
            SymbolResultRowRef::Group(group) => Some(SharedString::from(group.project.clone())),
            // Its lines show in a box of their own (FINDREF-011).
            SymbolResultRowRef::Location(_) => None,
        };
    }
    let entry = rows.entry_at(position)?;
    match column {
        CODE => Some(SharedString::from(entry.code.clone())),
        FILE => Some(SharedString::from(entry.file.name.clone())),
        PATH => Some(SharedString::from(entry.file.path_text.clone())),
        _ => None,
    }
}
