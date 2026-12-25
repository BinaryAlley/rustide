//! What the list of a document shows of a table.

use rustide_theme::ThemeMetrics;
use rustide_user_interface::{ColumnListContent, ListCell};

use crate::{
    table_kind::{TableColumn, TableKind},
    table_rows::{CellValue, TableRows},
};

/// Returns the columns of a table of `kind`, as wide as `metrics` say, and what the list shows in them.
pub(crate) fn table_content(kind: TableKind, metrics: &ThemeMetrics) -> ColumnListContent<TableRows> {
    ColumnListContent {
        columns: kind.list_columns(metrics),
        cells: |rows, position| rows.content().kind().columns().iter().map(|column| cell(rows, position, *column)).collect(),
        full_text: |rows, position, id| {
            let column = rows.content().kind().column(id)?;
            match rows.value_at(position, column)? {
                CellValue::Type(text) => Some(text.full_name.into()),

                value => Some(value.text().into()),
            }
        },
    }
}

/// Returns the cell of the row at `position` in `column`.
fn cell(rows: &TableRows, position: usize, column: TableColumn) -> ListCell {
    let Some(value) = rows.value_at(position, column) else { return ListCell::text("") };
    let shown = ListCell::text(&value.text()).with_matches(rows.matches_at(position, column));
    match value {
        CellValue::Type(text) if !text.namespace.is_empty() => shown.with_faded_ending(text.namespace_start()),
        CellValue::Type(_) => shown,
        CellValue::Text(_) if matches!(column, TableColumn::Process | TableColumn::Address) => shown.aligned_right(),
        CellValue::Text(_) => shown,
        CellValue::Number(_) | CellValue::Difference(_) => shown.aligned_right(),
    }
}
