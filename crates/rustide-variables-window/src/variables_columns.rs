//! What stands in the columns of the windows (VARIABLES-002, VARIABLES-004, THEMEDARK-700).

use gpui::SharedString;
use rustide_theme::{LogicalPixels, ThemeMetrics};
use rustide_user_interface::{CellTone, ColumnListContent, ColumnWidth, ListCell, ListColumn, RowExpansion};

use crate::{
    variable_column::VariableColumn,
    variable_row::{RowContent, VariableRow, VariableRowKey},
    variable_rows::VariableRows,
    variables_window_kind::VariablesWindowKind,
};

/// The most characters of a text that a cell is given. It is more than a cell lays out, so that the cell still says that there are more, and so little that a
/// text of a megabyte is as quick to draw as any other.
const MOST_CHARACTERS_OF_A_CELL: usize = 2_000;

/// What the tooltip of the button says that evaluates a watch again (VARIABLES-117).
const EVALUATE_AGAIN: &str = "Evaluate this expression again. This runs code of the program and can change it.";

/// What the tooltip of a dimmed watch says that has this button.
const OUT_OF_DATE: &str = "This value is of an earlier moment. The button in the Value column evaluates the expression again.";

/// Returns the columns of the window `kind`, as wide as `metrics` say, and what the list shows in them.
pub(crate) fn variables_content(kind: VariablesWindowKind, metrics: &ThemeMetrics) -> ColumnListContent<VariableRows> {
    let (name_width, value_width) = match kind {
        VariablesWindowKind::QuickWatch => (metrics.quick_watch_name_width, metrics.quick_watch_value_width),
        VariablesWindowKind::Locals | VariablesWindowKind::Autos | VariablesWindowKind::Watch(_) => {
            (metrics.variables_name_width, metrics.variables_value_width)
        }
    };
    let list_column = |column: VariableColumn| ListColumn {
        id: column.id(),
        heading: column.heading(),
        width: match column {
            VariableColumn::Name => ColumnWidth::Fixed(name_width),
            VariableColumn::Value => ColumnWidth::Fixed(value_width),
            VariableColumn::Type => ColumnWidth::Rest,
        },
        has_tooltip: true,
    };
    ColumnListContent {
        columns: VariableColumn::ALL.map(list_column).to_vec(),
        cells: |rows, position| rows.row(position).map_or_default(|row| VariableColumn::ALL.map(|column| cell(row, column, rows.is_hexadecimal())).to_vec()),
        full_text,
    }
}

/// The columns of the box with the value at the pointer.
const VALUE_COLUMNS: [VariableColumn; 2] = [VariableColumn::Name, VariableColumn::Value];

/// Returns the columns of the box with the value at the pointer, the names as wide as `name_width`, and what it shows in them (VARIABLES-104).
pub(crate) fn value_content(name_width: LogicalPixels) -> ColumnListContent<VariableRows> {
    let list_column = |column: VariableColumn| ListColumn {
        id: column.id(),
        heading: column.heading(),
        width: if column == VariableColumn::Name { ColumnWidth::Fixed(name_width) } else { ColumnWidth::Rest },
        has_tooltip: true,
    };
    ColumnListContent {
        columns: VALUE_COLUMNS.map(list_column).to_vec(),
        cells: |rows, position| rows.row(position).map_or_default(|row| VALUE_COLUMNS.map(|column| cell(row, column, rows.is_hexadecimal())).to_vec()),
        full_text,
    }
}

/// Returns the whole text of the row at `position` of `rows` in the column `id`.
fn full_text(rows: &VariableRows, position: usize, id: &'static str) -> Option<SharedString> {
    let column = VariableColumn::ALL.into_iter().find(|column| column.id() == id)?;
    Some(rows.row(position)?.shown_text(column, rows.is_hexadecimal(), usize::MAX).into())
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
    if row.key == VariableRowKey::Empty {
        return shown.italic();
    }
    let waits = row.watch.is_some_and(|mark| mark.is_out_of_date && mark.button.is_some());
    let shown = if waits { shown.explained(OUT_OF_DATE) } else { shown };
    if column != VariableColumn::Name {
        let Some(button) = row.watch.filter(|_| is_value).and_then(|mark| mark.button) else { return shown };
        let with_button = shown.with_button(button.icon).with_button_explained(EVALUATE_AGAIN);
        return if button.is_usable { with_button } else { with_button.with_dimmed_button() };
    }
    let shown = if row.is_dimmed { shown.with_dimmed_icons() } else { shown };
    let expansion = match row.is_expanded {
        Some(true) => RowExpansion::Expanded,
        Some(false) => RowExpansion::Collapsed,
        None => RowExpansion::None,
    };
    let named = shown.in_tree(expansion).at_level(row.level);
    if let Some(mark) = row.watch {
        return named.with_leading_icon(mark.icon);
    }
    match (is_sentence, row.is_member) {
        (true, _) => named,
        (false, false) => named.with_leading_icon("completion-local"),
        // The debugger does not tell a property from a field (VARIABLES-065).
        (false, true) => named.with_leading_icon("completion-field"),
    }
}
