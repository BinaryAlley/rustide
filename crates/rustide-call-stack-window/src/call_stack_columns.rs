//! What stands in the columns of the window (DEBUGRUN-050, DEBUGRUN-051, THEMEDARK-721).

use rustide_theme::ThemeMetrics;
use rustide_user_interface::{CellTone, ColumnListContent, ColumnWidth, ListCell, ListColumn};

use crate::{
    call_column::CallColumn,
    call_rows::{CallRow, CallRows},
};

/// Returns the columns, as wide as `metrics` say, and what the list shows in them.
pub(crate) fn call_stack_content(metrics: &ThemeMetrics) -> ColumnListContent<CallRows> {
    let list_column = |column: CallColumn| ListColumn {
        id: column.id(),
        heading: column.heading(),
        width: match column {
            CallColumn::Mark => ColumnWidth::Fixed(metrics.call_stack_mark_width),
            CallColumn::Name => ColumnWidth::Rest,
            CallColumn::Language => ColumnWidth::Fixed(metrics.call_stack_language_width),
        },
        has_tooltip: column == CallColumn::Name,
    };
    ColumnListContent {
        columns: CallColumn::ALL.map(list_column).to_vec(),
        cells: |rows, position| rows.row(position).map_or_default(|row| CallColumn::ALL.map(|column| cell(row, column)).to_vec()),
        full_text: |rows, position, id| (id == CallColumn::Name.id()).then(|| rows.row(position).map(|row| row.name.clone().into())).flatten(),
    }
}

/// Returns the cell of `row` in `column`.
fn cell(row: &CallRow, column: CallColumn) -> ListCell {
    let text = match (column, row.mark) {
        (CallColumn::Mark, Some(mark)) => return ListCell::icon(mark.icon(), mark.meaning()),
        (CallColumn::Mark, None) => "",
        (CallColumn::Name, _) => &row.name,
        (CallColumn::Language, _) => row.language,
    };
    ListCell::text(text).with_tone(if row.is_faded { CellTone::Faded } else { CellTone::Usual })
}
