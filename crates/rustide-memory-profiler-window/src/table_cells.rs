//! What the list of a document shows of a table.

use std::cmp::Ordering;

use rustide_theme::ThemeMetrics;
use rustide_user_interface::{CellTone, ColumnListContent, ListCell, ListRows as _};

use crate::{
    numbers::{exact_size_text, signed_text, size_text},
    table_content::TableContent,
    table_kind::{TableColumn, TableKind},
    table_rows::{CellValue, RowKey, TableRows},
};

/// Returns the columns of a table of `kind`, as wide as `metrics` say, and what the list shows in them.
pub(crate) fn table_content(kind: TableKind, metrics: &ThemeMetrics) -> ColumnListContent<TableRows> {
    ColumnListContent {
        columns: kind.list_columns(metrics),
        cells: |rows, position| rows.content().kind().columns().iter().map(|column| cell(rows, position, *column)).collect(),
        full_text: |rows, position, id| {
            let column = rows.content().kind().column(id)?;
            let value = rows.value_at(position, column)?;
            let CellValue::Type(named) = value else { return Some(value.text().into()) };
            Some(rows.text_at(position).map_or_else(|| named.full_name.clone(), |text| format!("{}  {text}", named.full_name)).into())
        },
    }
}

/// Returns whether the number in `column` of the row at `position` opens the objects that it counts (MEMPROF-042, MEMPROF-043).
fn is_link(rows: &TableRows, position: usize, column: TableColumn) -> bool {
    // The sums of all types can be opened by what has become of the objects (MEMPROF-043).
    column.compared_set().is_some()
        || matches!(column, TableColumn::ObjectsBefore | TableColumn::ObjectsAfter) && matches!(rows.key_at(position), Some(RowKey::Compared(_)))
}

/// Returns the place of the color that the row at `position` has in the chart beside the table (MEMPROF-071).
fn chart_color(rows: &TableRows, position: usize) -> Option<usize> {
    let (TableContent::Dominators(tree), Some(RowKey::Node(number))) = (rows.content(), rows.key_at(position)) else { return None };
    tree.chart().color_of(number)
}

/// Returns what a person reads of `value` in `column`, where `write` writes a size (MEMPROF-008).
fn value_text(value: &CellValue, column: TableColumn, write: fn(u64) -> String) -> String {
    match value {
        CellValue::Number(Some(bytes)) if column.is_size() => write(*bytes),
        CellValue::Difference(bytes) if column.is_size() => signed_text(*bytes, &write(bytes.unsigned_abs())),
        CellValue::Type(_) | CellValue::Text(_) | CellValue::Number(_) | CellValue::Difference(_) | CellValue::Share(_) => value.text(),
    }
}

/// Returns the cell of the row at `position` in `column`. A size has its exact number as the tooltip.
fn cell(rows: &TableRows, position: usize, column: TableColumn) -> ListCell {
    let Some(value) = rows.value_at(position, column) else { return ListCell::text("") };
    let shown = value_cell(rows, position, column, &value);
    let is_known_size = column.is_size() && matches!(value, CellValue::Number(Some(_)) | CellValue::Difference(_));
    if is_known_size { shown.explained(value_text(&value, column, exact_size_text)) } else { shown }
}

/// Returns the cell with `value`, which the row at `position` has in `column`. A string has the beginning of its text behind the name of its type.
fn value_cell(rows: &TableRows, position: usize, column: TableColumn, value: &CellValue) -> ListCell {
    let quoted = if column == TableColumn::Name { rows.text_at(position) } else { None };
    let text = match (value, &quoted) {
        (CellValue::Type(kind), Some(quoted)) => kind.shown_with(quoted),
        _ => value_text(value, column, size_text),
    };
    let shown = ListCell::text(&text).with_matches(rows.matches_at(position, column));
    let shown = match rows.tree_place(position).filter(|_| column == TableColumn::Name) {
        Some((level, expansion)) => shown.at_level(level).in_tree(expansion),
        None => shown,
    };
    let shown = match chart_color(rows, position).filter(|_| column == TableColumn::Name) {
        Some(place) => shown.with_chart_mark(place),
        None => shown,
    };
    match value {
        CellValue::Type(kind) if !kind.namespace.is_empty() => {
            let start = kind.namespace_start();
            shown.with_faded_ending(quoted.map_or(start, |words| start.saturating_add(words.len()).saturating_add(2)))
        }
        CellValue::Text(_) if matches!(column, TableColumn::Process | TableColumn::Address) => shown.aligned_right(),
        CellValue::Type(_) | CellValue::Text(_) => shown,
        CellValue::Number(Some(count)) if *count > 0 && is_link(rows, position, column) => shown.aligned_right().linked(),
        CellValue::Number(_) | CellValue::Share(_) => shown.aligned_right(),
        CellValue::Difference(difference) => {
            // An arrow says it too, for whoever cannot tell the colors apart (DIAGTOOLS-082).
            let (mark, tone) = match difference.cmp(&0) {
                Ordering::Less => (" \u{2193}", CellTone::Shrunk),
                Ordering::Equal => ("", CellTone::Usual),
                Ordering::Greater => (" \u{2191}", CellTone::Grown),
            };
            ListCell::text(&format!("{text}{mark}")).aligned_right().with_tone(tone)
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/table_cells.rs"]
mod tests;
