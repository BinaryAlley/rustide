//! The [`OpenMenu`] type.

use gpui::App;
use rustide_commands::{MenuCommandRow, MenuItem};

use crate::{
    diagnostic_tool::DiagnosticTool,
    diagnostic_tools::DiagnosticTools,
    window_commands::{RESET_VIEW, SETTINGS, TOGGLE_COUNTERS, TOGGLE_CPU_USAGE, TOGGLE_EVENT_KIND, TOGGLE_MEMORY_USAGE, ZOOM_IN, ZOOM_OUT, ZOOM_TO_SELECTION},
};

/// A menu of the window, which a command opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OpenMenu {
    /// Select Tools (DIAGTOOLS-013).
    Tools,
    /// The context menu of the graphs (DIAGTOOLS-028).
    Graphs,
    /// Filter, of the tab Events (DIAGTOOLS-074).
    Filter,
}

impl OpenMenu {
    /// Returns the name of the menu in the window's state.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Tools => "tools",
            Self::Graphs => "graphs",
            Self::Filter => "filter",
        }
    }

    /// Returns the rows of the menu, as they are now for what `tools` have collected.
    pub(crate) fn rows(self, tools: &DiagnosticTools, app: &App) -> Vec<MenuItem> {
        let tool_row = |command, tool: DiagnosticTool| MenuItem::CommandRow(MenuCommandRow::new(command).with_check_mark(tool.is_chosen(app)));
        match self {
            Self::Tools => vec![
                tool_row(TOGGLE_CPU_USAGE, DiagnosticTool::CpuUsage),
                MenuItem::Command(TOGGLE_COUNTERS),
                tool_row(TOGGLE_MEMORY_USAGE, DiagnosticTool::MemoryUsage),
                MenuItem::Separator,
                MenuItem::Command(SETTINGS),
            ],
            Self::Graphs => [ZOOM_IN, ZOOM_TO_SELECTION, ZOOM_OUT, RESET_VIEW].map(MenuItem::Command).to_vec(),
            Self::Filter => filter_rows(tools),
        }
    }
}

/// Returns a row with a box for each kind that has events, and how many it has, or one dimmed row without any.
fn filter_rows(tools: &DiagnosticTools) -> Vec<MenuItem> {
    let kinds = tools.event_kinds().map(|(kind, count, is_shown)| {
        let row = MenuCommandRow::new(TOGGLE_EVENT_KIND).with_argument("kind", kind.name());
        MenuItem::CommandRow(row.with_own_label(format!("{} ({count})", kind.label())).with_check_mark(is_shown))
    });
    let rows: Vec<MenuItem> = kinds.collect();
    if rows.is_empty() {
        return vec![MenuItem::CommandRow(MenuCommandRow::new(TOGGLE_EVENT_KIND).with_label("No events to filter").available_when(false))];
    }
    rows
}
