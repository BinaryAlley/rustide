//! The [`TimePress`] type: what a press on the time line began, until the button is released (DIAGTOOLS-025, DIAGTOOLS-030, DIAGTOOLS-052).

use rustide_commands::{CommandArguments, CommandId};
use rustide_theme::ThemeMetrics;
use rustide_user_interface::{DRAG_THRESHOLD, ScrollThumb};

use crate::{
    diagnostic_tools::DiagnosticTools,
    graph_kind::GraphKind,
    graph_pointer::GraphPointer,
    session_time::SessionTime,
    time_span::TimeSpan,
    window_commands::{SCROLL_TO, SELECT_STRETCH, SELECT_TIME},
};

/// A press on the ruler, a graph or the scroll bar. Places are in pixels right of the left edge of the graphs, or of the scroll bar.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum TimePress {
    /// One end of a selection follows the pointer.
    Select {
        /// The time at the end that stays.
        fixed: SessionTime,
        /// Where the button was pressed.
        pressed: f64,
        /// How far right of the end that moves the pointer holds it.
        grab: f64,
        /// Whether the pointer has moved so far that this is no click.
        is_dragged: bool,
        /// The event at the end of the bar that a click selects.
        event: Option<u64>,
    },
    /// The thumb of the scroll bar follows the pointer, which is this far right of its left edge.
    Scroll(f64),
}

impl TimePress {
    /// Returns what a press on `graph` at `x` begins: selecting from there on, or a click on a bar.
    pub(crate) fn on_graph(tools: &DiagnosticTools, graph: GraphKind, x: f64) -> Self {
        let event = GraphPointer { graph, x, y: 0.0 }.stretch(tools).map(|stretch| stretch.event);
        Self::Select { fixed: time_at(tools, x), pressed: x, grab: 0.0, is_dragged: false, event }
    }

    /// Returns what a press on the ruler at `x` begins: moving the end whose handle is there, or selecting.
    pub(crate) fn on_ruler(tools: &DiagnosticTools, x: f64, metrics: &ThemeMetrics) -> Self {
        let ends = handle_times(tools);
        let held = [(ends.end(), ends.start()), (ends.start(), ends.end())].into_iter().find_map(|(moved, fixed)| {
            let grab = x - tools.view().x_of(moved);
            (grab.abs() <= f64::from(metrics.diagnostic_handle_width.get())).then_some((fixed.earlier_of(tools.now()), grab))
        });
        let (fixed, grab) = held.unwrap_or_else(|| (time_at(tools, x), 0.0));
        Self::Select { fixed, pressed: x, grab, is_dragged: false, event: None }
    }

    /// Takes the pointer to `x`, and returns the command that this stands for, if any.
    pub(crate) fn drag_to(&mut self, tools: &DiagnosticTools, x: f64, metrics: &ThemeMetrics) -> Option<(CommandId, CommandArguments)> {
        match self {
            Self::Select { fixed, pressed, grab, is_dragged, .. } => {
                *is_dragged |= (x - *pressed).abs() >= f64::from(DRAG_THRESHOLD);
                let stretch = TimeSpan::new(*fixed, time_at(tools, x - *grab));
                // What takes no time cannot be selected, and what is selected already need not be.
                let is_new = stretch.length() > 0.0 && tools.selection() != Some(stretch);
                let ends = CommandArguments::default().with("start", stretch.start().milliseconds().to_string());
                (*is_dragged && is_new).then(|| (SELECT_TIME, ends.with("end", stretch.end().milliseconds().to_string())))
            }
            Self::Scroll(grab) => {
                let track = track_width(tools, metrics);
                let position = f64::from(scroll_thumb(tools, metrics).position_at(to_single(x - *grab), to_single(track)));
                Some(scrolling_to(position * tools.view().last_start(tools.now())))
            }
        }
    }

    /// Returns the command that a release without a drag stands for: a click on a bar.
    pub(crate) fn click(self) -> Option<(CommandId, CommandArguments)> {
        match self {
            Self::Select { is_dragged: false, event: Some(number), .. } => {
                Some((SELECT_STRETCH, CommandArguments::default().with("event", number.to_string())))
            }
            Self::Select { .. } | Self::Scroll(_) => None,
        }
    }
}

/// Returns the times at which the two handles stand: the ends of the selection, or those of the view without one (DIAGTOOLS-030).
pub(crate) fn handle_times(tools: &DiagnosticTools) -> TimeSpan {
    tools.selection().unwrap_or_else(|| TimeSpan::new(tools.view().start(), tools.view().end()))
}

/// Returns how wide the scroll bar is: as wide as the graphs with the room at their sides.
pub(crate) fn track_width(tools: &DiagnosticTools, metrics: &ThemeMetrics) -> f64 {
    f64::from(metrics.diagnostic_graph_side.get()).mul_add(2.0, tools.view().width())
}

/// Returns where the thumb of the scroll bar is (DIAGTOOLS-025).
pub(crate) fn scroll_thumb(tools: &DiagnosticTools, metrics: &ThemeMetrics) -> ScrollThumb {
    let (view, now) = (tools.view(), tools.now());
    let last = view.last_start(now);
    let position = if last > 0.0 { view.start().milliseconds() / last } else { 1.0 };
    let visible = view.length() / now.later_of(view.end()).milliseconds();
    ScrollThumb::new(to_single(position), to_single(visible), to_single(track_width(tools, metrics)), metrics.editor_scroll_bar_width.get())
}

/// Returns the command that a press beside the thumb at `x` stands for: scrolling a page there.
pub(crate) fn page_towards(tools: &DiagnosticTools, x: f64, metrics: &ThemeMetrics) -> (CommandId, CommandArguments) {
    let view = tools.view();
    let is_before = x < f64::from(scroll_thumb(tools, metrics).start);
    scrolling_to(view.start().milliseconds() + if is_before { -view.length() } else { view.length() })
}

/// Returns `number` as the user interface calculates with it.
pub(crate) fn to_single(number: f64) -> f32 {
    gpui::Pixels::from(number).into()
}

/// Returns the command that puts `milliseconds` at the left edge of the view.
fn scrolling_to(milliseconds: f64) -> (CommandId, CommandArguments) {
    (SCROLL_TO, CommandArguments::default().with("start", milliseconds.max(0.0).to_string()))
}

/// Returns the time at `x` of what is in view, and no later than the present.
fn time_at(tools: &DiagnosticTools, x: f64) -> SessionTime {
    tools.view().time_at(x.clamp(0.0, tools.view().width())).earlier_of(tools.now())
}
