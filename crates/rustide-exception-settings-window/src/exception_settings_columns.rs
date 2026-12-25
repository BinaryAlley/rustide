//! What stands in the columns of the window (DEBUGRUN-064, THEMEDARK-640, THEMEDARK-641).

use rustide_theme::ThemeMetrics;
use rustide_user_interface::{ColumnListContent, ColumnWidth, ListCell, ListColumn, RowExpansion};

use crate::{
    exception_column::ExceptionColumn,
    exception_rows::{ExceptionRow, ExceptionRows},
    window_commands::CONTINUE_LABEL,
};

/// Returns the columns, as wide as `metrics` say, and what the list shows in them.
pub(crate) fn exception_settings_content(metrics: &ThemeMetrics) -> ColumnListContent<ExceptionRows> {
    let list_column = |column: ExceptionColumn| ListColumn {
        id: column.id(),
        heading: column.heading(),
        width: ColumnWidth::Fixed(match column {
            ExceptionColumn::Break => metrics.exception_settings_break_width,
            ExceptionColumn::Conditions => metrics.exception_settings_conditions_width,
            ExceptionColumn::Actions => metrics.exception_settings_actions_width,
        }),
        has_tooltip: true,
    };
    ColumnListContent {
        columns: ExceptionColumn::ALL.map(list_column).to_vec(),
        cells: |rows, position| rows.row(position).map_or_default(|row| ExceptionColumn::ALL.map(|column| cell(row, column)).to_vec()),
        full_text: |rows, position, id| {
            let column = ExceptionColumn::ALL.into_iter().find(|column| column.id() == id)?;
            Some(text(rows.row(position)?, column).to_owned().into())
        },
    }
}

/// Returns the cell of `row` in `column`.
fn cell(row: &ExceptionRow, column: ExceptionColumn) -> ListCell {
    let shown = ListCell::text(text(row, column));
    match (column, row.is_expanded) {
        (ExceptionColumn::Break, Some(true)) => shown.in_tree(RowExpansion::Expanded).with_check(row.check),
        (ExceptionColumn::Break, Some(false)) => shown.in_tree(RowExpansion::Collapsed).with_check(row.check),
        (ExceptionColumn::Break, None) => shown.in_tree(RowExpansion::None).at_level(1).with_check(row.check),
        (ExceptionColumn::Conditions | ExceptionColumn::Actions, _) => shown,
    }
}

/// Returns what `row` says in `column`. No exception has a condition.
pub(crate) fn text(row: &ExceptionRow, column: ExceptionColumn) -> &str {
    match column {
        ExceptionColumn::Break => row.text(),
        ExceptionColumn::Actions if row.continues => CONTINUE_LABEL,
        ExceptionColumn::Conditions | ExceptionColumn::Actions => "",
    }
}
