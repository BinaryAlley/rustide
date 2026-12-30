//! The columns of the table of classes and what stands in them (COVERAGE-053).

use gpui::SharedString;
use rustide_commands::CommandId;
use rustide_theme::ThemeMetrics;
use rustide_user_interface::{
    ArrangedColumns, ColumnArrangement, ColumnListContent, ColumnWidth, ListCell, ListColumn, Setting, ShareBar, SortValue, group_digits,
};

use crate::{
    coverage_results::CoverageNumbers,
    coverage_rows::{CoverageRow, CoverageRows},
};

/// The column with the groups and the classes.
pub(crate) const NAME: &str = "name";
/// The column with the lines that ran.
const COVERED_LINES: &str = "covered-lines";
/// The column with the lines that did not run.
const UNCOVERED_LINES: &str = "uncovered-lines";
/// The column with the lines that can run.
const COVERABLE_LINES: &str = "coverable-lines";
/// The column with all lines.
const TOTAL_LINES: &str = "total-lines";
/// The column with the share of the lines.
pub(crate) const LINE_COVERAGE: &str = "line-coverage";
/// The column with the branches that were taken.
const COVERED_BRANCHES: &str = "covered-branches";
/// The column with all branches.
const TOTAL_BRANCHES: &str = "total-branches";
/// The column with the share of the branches.
pub(crate) const BRANCH_COVERAGE: &str = "branch-coverage";

/// The columns, from left to right.
pub(crate) const COLUMNS: &[&str] =
    &[NAME, COVERED_LINES, UNCOVERED_LINES, COVERABLE_LINES, TOTAL_LINES, LINE_COVERAGE, COVERED_BRANCHES, TOTAL_BRANCHES, BRANCH_COVERAGE];

/// How the user arranged the columns.
pub(crate) const COLUMNS_SETTING: Setting<ColumnArrangement> = Setting {
    name: "code-coverage.columns",
    default: ColumnArrangement::DEFAULT,
    description: "The columns of the Code Coverage window: their order and the widths of those that were dragged.",
};

/// The columns with the commands that arrange them as the mouse does (LISTCOL-011).
pub(crate) const ARRANGED_COLUMNS: ArrangedColumns = ArrangedColumns {
    move_command: (CommandId::new("code-coverage.move-column"), "Move Code Coverage Column"),
    width_command: (CommandId::new("code-coverage.set-column-width"), "Set Width of Code Coverage Column"),
    setting: COLUMNS_SETTING,
    tables: &[COLUMNS],
    is_first_fixed: false,
};

/// Returns the columns, as wide as `metrics` say, and what the list shows in them.
pub(crate) fn coverage_content(metrics: &ThemeMetrics) -> ColumnListContent<CoverageRows> {
    let (number, share) = (ColumnWidth::Fixed(metrics.coverage_number_width), ColumnWidth::Fixed(metrics.coverage_share_width));
    let column = |id: &'static str, heading: &'static str, width: ColumnWidth| ListColumn { id, heading, width, has_tooltip: id == NAME };
    ColumnListContent {
        columns: vec![
            column(NAME, "Name", ColumnWidth::Rest),
            column(COVERED_LINES, "Covered", number),
            column(UNCOVERED_LINES, "Uncovered", number),
            column(COVERABLE_LINES, "Coverable", number),
            column(TOTAL_LINES, "Total", number),
            column(LINE_COVERAGE, "Line coverage", share),
            column(COVERED_BRANCHES, "Covered", number),
            column(TOTAL_BRANCHES, "Total", number),
            column(BRANCH_COVERAGE, "Branch coverage", share),
        ],
        cells,
        full_text,
    }
}

/// Returns the share that `part` is of `whole`, in percent and cut to one decimal, which is left out when it is zero, or `None` without a whole. So only the
/// whole is 100%.
pub(crate) fn share_text(part: u64, whole: u64) -> Option<String> {
    let thousandths = u128::from(part.min(whole)).saturating_mul(1000).checked_div(u128::from(whole))?;
    let (percent, decimal) = (thousandths / 10, thousandths % 10);
    Some(if decimal == 0 { format!("{percent}%") } else { format!("{percent}.{decimal}%") })
}

/// Returns `number` as the table writes it.
pub(crate) fn number_text(number: u64) -> String {
    group_digits(&number.to_string())
}

/// Returns what a row with `name` and `numbers` has in `column`, to sort by. Rows without a share come before all others.
pub(crate) fn sort_value<'row>(column: &str, name: &'row str, numbers: CoverageNumbers) -> SortValue<'row> {
    // Fine enough that two different shares hardly ever count as the same.
    let share = |part: u64, whole: u64| {
        let scaled = u128::from(part).saturating_mul(1_000_000_000).checked_div(u128::from(whole));
        scaled.map_or(0, |found| u64::try_from(found).unwrap_or(u64::MAX).saturating_add(1))
    };
    match column {
        COVERED_LINES => SortValue::Number(numbers.covered_lines),
        UNCOVERED_LINES => SortValue::Number(numbers.uncovered_lines()),
        COVERABLE_LINES => SortValue::Number(numbers.coverable_lines),
        TOTAL_LINES => SortValue::Number(numbers.total_lines),
        LINE_COVERAGE => SortValue::Number(share(numbers.covered_lines, numbers.coverable_lines)),
        COVERED_BRANCHES => SortValue::Number(numbers.covered_branches),
        TOTAL_BRANCHES => SortValue::Number(numbers.branches),
        BRANCH_COVERAGE => SortValue::Number(share(numbers.covered_branches, numbers.branches)),
        _ => SortValue::Text(name),
    }
}

/// Returns the text of `row` in its first column.
pub(crate) fn name_text(row: &CoverageRow) -> String {
    if row.is_file_changed { format!("{} (file has changed since the run)", row.name) } else { row.name.clone() }
}

/// Returns the cells of the row at `position`, in the order of the columns. Those of a group are bold.
fn cells(rows: &CoverageRows, position: usize) -> Vec<ListCell> {
    let Some(row) = rows.row(position) else { return Vec::new() };
    let numbers = row.numbers;
    let number = |value: u64| ListCell::text(&number_text(value)).aligned_right();
    let share = |part: u64, whole: u64| ListCell::text(&share_text(part, whole).unwrap_or_default()).aligned_right().with_share_bar(ShareBar::of(part, whole));
    let name = ListCell::text(&name_text(row)).at_level(row.level).in_tree(row.expansion);
    let cells = vec![
        if row.class.is_some() { name.with_search(rows.filter()) } else { name },
        number(numbers.covered_lines),
        number(numbers.uncovered_lines()),
        number(numbers.coverable_lines),
        number(numbers.total_lines),
        share(numbers.covered_lines, numbers.coverable_lines),
        number(numbers.covered_branches),
        number(numbers.branches),
        share(numbers.covered_branches, numbers.branches),
    ];
    if row.class.is_some() { cells } else { cells.into_iter().map(ListCell::bold).collect() }
}

/// Returns the whole name of the row at `position`, for the tooltip of a name that is cut off.
fn full_text(rows: &CoverageRows, position: usize, column: &'static str) -> Option<SharedString> {
    rows.row(position).filter(|_| column == NAME).map(|row| SharedString::from(name_text(row)))
}

#[cfg(test)]
#[path = "../tests/unit/coverage_columns.rs"]
mod tests;
