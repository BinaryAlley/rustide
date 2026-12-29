//! What stands in the columns of the window (PROCESSES-003, PROCESSES-005, THEMEDARK-724).

use rustide_theme::ThemeMetrics;
use rustide_user_interface::{ColumnListContent, ColumnWidth, ListCell, ListColumn};

use crate::{
    process_column::ProcessColumn,
    process_rows::{CURRENT_MEANING, ProcessRow, ProcessRows},
};

/// The icon of the mark: a white arrow with an empty middle.
const CURRENT_ICON: &str = "current-process";

/// Returns the columns, as wide as `metrics` say, and what the list shows in them.
pub(crate) fn processes_content(metrics: &ThemeMetrics) -> ColumnListContent<ProcessRows> {
    let list_column = |column: ProcessColumn| ListColumn {
        id: column.id(),
        heading: column.heading(),
        width: match column {
            ProcessColumn::Mark => ColumnWidth::Fixed(metrics.processes_mark_width),
            ProcessColumn::Name => ColumnWidth::Fixed(metrics.processes_name_width),
            ProcessColumn::Id => ColumnWidth::Fixed(metrics.processes_id_width),
            ProcessColumn::Path => ColumnWidth::Rest,
            ProcessColumn::State => ColumnWidth::Fixed(metrics.processes_state_width),
            ProcessColumn::Debugging | ProcessColumn::Connection => ColumnWidth::Fixed(metrics.processes_kind_width),
        },
        has_tooltip: matches!(column, ProcessColumn::Name | ProcessColumn::Path),
    };
    ColumnListContent {
        columns: ProcessColumn::ALL.map(list_column).to_vec(),
        cells: |rows, position| rows.row(position).map_or_default(|row| ProcessColumn::ALL.map(|column| cell(row, column)).to_vec()),
        full_text: |rows, position, id| {
            let column = ProcessColumn::from_id(id).filter(|column| matches!(column, ProcessColumn::Name | ProcessColumn::Path))?;
            rows.row(position).map(|row| row.text(column).to_owned().into())
        },
    }
}

/// Returns the cell of `row` in `column`.
fn cell(row: &ProcessRow, column: ProcessColumn) -> ListCell {
    if column == ProcessColumn::Mark && row.has_mark() { ListCell::icon(CURRENT_ICON, CURRENT_MEANING) } else { ListCell::text(row.text(column)) }
}
