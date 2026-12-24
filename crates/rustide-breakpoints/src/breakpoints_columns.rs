//! What stands in the columns of the Breakpoints window (BREAKPOINT-060, BREAKPOINT-066, THEMEDARK-660).

use rustide_theme::ThemeMetrics;
use rustide_user_interface::{ColumnListContent, ColumnWidth, ListCell, ListColumn, RowExpansion};

use crate::{
    breakpoint_column::BreakpointColumn,
    breakpoint_rows::{BreakpointRow, BreakpointRows},
};

/// The icon of a group.
const GROUP_ICON: &str = "breakpoint-group";

/// Returns the columns, as wide as `metrics` say, and what the list shows in them.
pub(crate) fn breakpoints_content(metrics: &ThemeMetrics) -> ColumnListContent<BreakpointRows> {
    let list_column = |column: BreakpointColumn| ListColumn {
        id: column.id(),
        heading: column.heading(),
        width: ColumnWidth::Fixed(match column {
            BreakpointColumn::Name => metrics.breakpoints_name_width,
            BreakpointColumn::Labels => metrics.breakpoints_labels_width,
            BreakpointColumn::Condition => metrics.breakpoints_condition_width,
            BreakpointColumn::HitCount => metrics.breakpoints_hit_count_width,
            BreakpointColumn::File => metrics.breakpoints_file_width,
        }),
        has_tooltip: true,
    };
    ColumnListContent {
        columns: BreakpointColumn::ALL.map(list_column).to_vec(),
        cells: |rows, position| rows.row(position).map_or_default(|(row, is_member)| BreakpointColumn::ALL.map(|column| cell(row, is_member, column)).to_vec()),
        full_text: |rows, position, id| {
            let column = BreakpointColumn::from_argument(id).ok()?;
            Some(rows.row(position)?.0.text(column).into())
        },
    }
}

/// Returns the cell of `row`, which `is_member` of a group or not, in `column`.
fn cell(row: &BreakpointRow, is_member: bool, column: BreakpointColumn) -> ListCell {
    let shown = ListCell::text(&row.text(column));
    if column != BreakpointColumn::Name {
        return shown;
    }
    let (expansion, icon) = match row {
        BreakpointRow::Breakpoint { icon, .. } => (RowExpansion::None, *icon),
        BreakpointRow::Group { is_open: true, .. } => (RowExpansion::Expanded, GROUP_ICON),
        BreakpointRow::Group { is_open: false, .. } => (RowExpansion::Collapsed, GROUP_ICON),
    };
    shown.in_tree(expansion).at_level(usize::from(is_member)).with_check(row.check()).with_leading_icon(icon)
}
