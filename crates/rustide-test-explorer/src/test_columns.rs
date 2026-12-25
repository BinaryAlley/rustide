//! The columns of the Test Explorer's list and what stands in them (TESTEXP-021 to TESTEXP-024).

use gpui::SharedString;
use rustide_commands::CommandId;
use rustide_theme::ThemeMetrics;
use rustide_user_interface::{ArrangedColumns, CellTone, ColumnArrangement, ColumnListContent, ColumnWidth, ListCell, ListColumn, Setting};

use crate::{
    TestItem, TestState,
    test_duration::{duration_text, is_slow},
    test_progress::TestProgress,
    test_rows::TestRows,
};

/// How the user arranged the columns (TESTEXP-049).
pub(crate) const COLUMNS_SETTING: Setting<ColumnArrangement> = Setting {
    name: "test-explorer.columns",
    default: ColumnArrangement::DEFAULT,
    description: "The columns of the Test Explorer: their order and the widths of those that were dragged.",
};

/// The columns with the commands that arrange them as the mouse does (TESTEXP-113, LISTCOL-011).
pub(crate) const ARRANGED_COLUMNS: ArrangedColumns = ArrangedColumns {
    move_command: (CommandId::new("test.move-column"), "Move Test Explorer Column"),
    width_command: (CommandId::new("test.set-column-width"), "Set Width of Test Explorer Column"),
    setting: COLUMNS_SETTING,
    tables: &[&[TEST, DURATION, TRAITS, MESSAGE]],
    is_first_fixed: false,
};

/// The column with how long the tests ran.
const DURATION: &str = "duration";

/// The column with the traits of the tests.
const TRAITS: &str = "traits";

/// The column with the names of the groups and the tests.
const TEST: &str = "test";

/// The column with the first line of a test's message.
const MESSAGE: &str = "message";

/// Returns the columns, as wide as `metrics` say, and what the list shows in them.
pub(crate) fn test_content(metrics: &ThemeMetrics) -> ColumnListContent<TestRows> {
    let column = |id: &'static str, heading: &'static str, width: ColumnWidth| ListColumn { id, heading, width, has_tooltip: false };
    ColumnListContent {
        columns: vec![
            ListColumn { has_tooltip: true, ..column(TEST, "Test", ColumnWidth::Rest) },
            column(DURATION, "Duration", ColumnWidth::Fixed(metrics.test_explorer_duration_width)),
            column(TRAITS, "Traits", ColumnWidth::Fixed(metrics.test_explorer_traits_width)),
            ListColumn { has_tooltip: true, ..column(MESSAGE, "Error Message", ColumnWidth::Fixed(metrics.test_explorer_message_width)) },
        ],
        cells,
        full_text,
    }
}

/// Returns the cells of the row at `position`, in the order of the columns. A row that is not run, or whose results are outdated, is written faded
/// (TESTEXP-024), and the duration of a slow test whose result is not outdated in the color of a warning (TESTEXP-022).
fn cells(rows: &TestRows, position: usize) -> Vec<ListCell> {
    let Some(row) = rows.rows().get(position) else { return Vec::new() };
    let tone = if row.state == TestState::NotRun || row.is_outdated { CellTone::Faded } else { CellTone::Usual };
    let is_slow_test = row.test.is_some() && !row.is_outdated && row.duration_microseconds.is_some_and(is_slow);
    let duration = row.duration_microseconds.map_or_else(String::new, duration_text);
    let traits = row.test.as_deref().map_or_else(String::new, traits_text);
    // While the row waits or runs in the run that goes on, the clock or the ring stands in place of its state (TESTEXP-024).
    let icon = row.progress.map_or_else(|| row.state.icon(row.is_outdated), TestProgress::icon);
    vec![
        ListCell::text(&row.name).at_level(row.level).in_tree(row.expansion).with_leading_icon(icon).with_tone(tone),
        ListCell::text(&duration).aligned_right().with_tone(if is_slow_test { CellTone::Warning } else { tone }),
        ListCell::text(&traits).with_tone(tone),
        ListCell::text(row.message().unwrap_or_default()).with_tone(tone),
    ]
}

/// Returns the traits of `test` as their column writes them: each as its name, a colon and its value, with commas between them.
fn traits_text(test: &TestItem) -> String {
    let written: Vec<String> = test.traits.iter().map(|(name, value)| format!("{name}: {value}")).collect();
    written.join(", ")
}

/// Returns the whole name of the row at `position`, or the first line of its message, for the tooltips of their columns.
fn full_text(rows: &TestRows, position: usize, column: &'static str) -> Option<SharedString> {
    let row = rows.rows().get(position)?;
    match column {
        TEST => Some(SharedString::from(row.name.clone())),
        MESSAGE => row.message().map(|message| SharedString::from(message.to_owned())),
        _ => None,
    }
}
