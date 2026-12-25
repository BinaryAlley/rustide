//! What stands in the columns of the windows (VARIABLES-002, VARIABLES-004, THEMEDARK-700).

use rustide_theme::ThemeMetrics;
use rustide_user_interface::{CellTone, ColumnListContent, ColumnWidth, ListCell, ListColumn, RowExpansion};

use crate::{
    variable_column::VariableColumn,
    variable_row::{RowContent, VariableRow},
    variable_rows::VariableRows,
};

/// The most characters of a text that a cell is given. It is more than a cell lays out, so that the cell still says that there are more, and so little that a
/// text of a megabyte is as quick to draw as any other.
const MOST_CHARACTERS_OF_A_CELL: usize = 2_000;

/// Returns the columns, as wide as `metrics` say, and what the list shows in them.
pub(crate) fn variables_content(metrics: &ThemeMetrics) -> ColumnListContent<VariableRows> {
    let list_column = |column: VariableColumn| ListColumn {
        id: column.id(),
        heading: column.heading(),
        width: match column {
            VariableColumn::Name => ColumnWidth::Fixed(metrics.variables_name_width),
            VariableColumn::Value => ColumnWidth::Fixed(metrics.variables_value_width),
            VariableColumn::Type => ColumnWidth::Rest,
        },
        has_tooltip: true,
    };
    ColumnListContent {
        columns: VariableColumn::ALL.map(list_column).to_vec(),
        cells: |rows, position| rows.row(position).map_or_default(|row| VariableColumn::ALL.map(|column| cell(row, column, rows.is_hexadecimal())).to_vec()),
        full_text: |rows, position, id| {
            let column = VariableColumn::ALL.into_iter().find(|column| column.id() == id)?;
            Some(rows.row(position)?.shown_text(column, rows.is_hexadecimal(), usize::MAX).into())
        },
    }
}

/// Returns the cell of `row` in `column`.
fn cell(row: &VariableRow, column: VariableColumn, is_hexadecimal: bool) -> ListCell {
    let is_value = column == VariableColumn::Value;
    let is_sentence = matches!(row.content, RowContent::Sentence(_));
    let tone = match (row.is_dimmed || is_sentence, is_value && row.is_changed) {
        (true, _) => CellTone::Faded,
        (false, true) => CellTone::Changed,
        (false, false) => CellTone::Usual,
    };
    let shown = ListCell::text(&row.shown_text(column, is_hexadecimal, MOST_CHARACTERS_OF_A_CELL)).with_tone(tone);
    if column != VariableColumn::Name {
        return shown;
    }
    let expansion = match row.is_expanded {
        Some(true) => RowExpansion::Expanded,
        Some(false) => RowExpansion::Collapsed,
        None => RowExpansion::None,
    };
    let named = shown.in_tree(expansion).at_level(row.level);
    match (is_sentence, row.level) {
        (true, _) => named,
        (false, 0) => named.with_leading_icon("completion-local"),
        // The debugger does not tell a property from a field (VARIABLES-065).
        (false, _) => named.with_leading_icon("completion-field"),
    }
}
