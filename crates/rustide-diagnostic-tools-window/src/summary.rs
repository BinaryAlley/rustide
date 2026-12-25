//! The tab Summary: headings with links below them (DIAGTOOLS-060).

use gpui::{App, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _, StatefulInteractiveElement as _, Styled, div};
use rustide_commands::{CommandArguments, CommandId};
use rustide_theme::Theme;
use rustide_user_interface::{ActiveTheme, CommandDispatcher, to_color, to_pixels};
use serde_json::{Value, json};

use crate::{
    diagnostic_tools::DiagnosticTools,
    window_commands::{RECORD_CPU_PROFILE, SHOW_COUNTERS, SHOW_EVENTS, TAKE_SNAPSHOT, run},
};

/// A heading of Summary with its link.
#[derive(Debug, Clone, PartialEq, Eq)]
struct SummaryPart {
    /// The heading.
    heading: &'static str,
    /// What the link runs.
    command: CommandId,
    /// What the link says.
    label: String,
}

/// Returns what Summary has of what `tools` have collected.
fn parts(tools: &DiagnosticTools) -> [SummaryPart; 4] {
    let events = tools.events();
    let part = |heading: &'static str, command: CommandId, label: &str| SummaryPart { heading, command, label: label.to_owned() };
    [
        part("Events", SHOW_EVENTS, &format!("Show Events ({} of {})", events.count_in(tools.selection()), events.count_in(None))),
        part(".NET Counters", SHOW_COUNTERS, "View Performance Counters"),
        part("Memory Usage", TAKE_SNAPSHOT, "Take Snapshot"),
        part("CPU Usage", RECORD_CPU_PROFILE, "Record CPU Profile"),
    ]
}

/// Returns Summary as state.
pub(crate) fn summary_state(tools: &DiagnosticTools, app: &App) -> Value {
    let part_state = |part: SummaryPart| {
        let is_implemented = CommandDispatcher::is_implemented(app, part.command);
        json!({ "heading": part.heading, "links": [{ "command": part.command.as_str(), "label": part.label, "isImplemented": is_implemented }] })
    };
    Value::Array(parts(tools).map(part_state).into())
}

/// Returns Summary as it is drawn. A link whose command is not implemented is red (AGENTS.md rule 30).
pub(crate) fn render_summary(tools: &DiagnosticTools, app: &App) -> impl IntoElement + use<> {
    let theme = ActiveTheme::of(app);
    let rows = parts(tools).map(|part| render_part(part, &theme, app));
    div().id("diagnostic-tools-summary").size_full().overflow_y_scroll().children(rows)
}

/// Returns one heading with its link below it.
fn render_part(part: SummaryPart, theme: &Theme, app: &App) -> impl IntoElement + use<> {
    let (colors, metrics) = (&theme.colors, &theme.metrics);
    let command = part.command;
    let color = if CommandDispatcher::is_implemented(app, command) { colors.link_text } else { colors.not_implemented_text };
    let link = div()
        .id(command.as_str())
        .debug_selector(move || format!("{command}-link"))
        .text_color(to_color(color))
        .hover(Styled::underline)
        .on_click(move |_, _, click_app| run(command, &CommandArguments::default(), click_app))
        .child(part.label);
    let row = || div().flex().items_center().px(to_pixels(metrics.list_cell_inset)).border_b_1().border_color(to_color(colors.pane_border));
    let heading = row().h(to_pixels(metrics.diagnostic_summary_heading_height)).font_weight(FontWeight::BOLD).child(part.heading);
    div().flex().flex_col().flex_none().child(heading).child(row().h(to_pixels(metrics.diagnostic_summary_link_height)).child(link))
}
