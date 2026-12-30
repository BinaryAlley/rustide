//! The [`TimePress`] type: what a press on the time line began, until the button is released (DIAGTOOLS-025, DIAGTOOLS-030, DIAGTOOLS-052).

use rustide_commands::{CommandArguments, CommandId};
use rustide_theme::ThemeMetrics;
use rustide_user_interface::{DRAG_THRESHOLD, SessionTime, TimeSpan};

use crate::{
    diagnostic_tools::DiagnosticTools,
    graph_kind::GraphKind,
    graph_pointer::GraphPointer,
    window_commands::{SELECT_STRETCH, SELECT_TIME},
};

/// A press on the ruler or a graph. Places are in pixels right of the left edge of the graphs.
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
    pub(crate) fn drag_to(&mut self, tools: &DiagnosticTools, x: f64) -> Option<(CommandId, CommandArguments)> {
        let Self::Select { fixed, pressed, grab, is_dragged, .. } = self;
        *is_dragged |= (x - *pressed).abs() >= f64::from(DRAG_THRESHOLD);
        let stretch = TimeSpan::new(*fixed, time_at(tools, x - *grab));
        // What takes no time cannot be selected, and what is selected already need not be.
        let is_new = stretch.length() > 0.0 && tools.selection() != Some(stretch);
        let ends = CommandArguments::default().with("start", stretch.start().milliseconds().to_string());
        (*is_dragged && is_new).then(|| (SELECT_TIME, ends.with("end", stretch.end().milliseconds().to_string())))
    }

    /// Returns the command that a release without a drag stands for: a click on a bar.
    pub(crate) fn click(self) -> Option<(CommandId, CommandArguments)> {
        match self {
            Self::Select { is_dragged: false, event: Some(number), .. } => {
                Some((SELECT_STRETCH, CommandArguments::default().with("event", number.to_string())))
            }
            Self::Select { .. } => None,
        }
    }
}

/// Returns the times at which the two handles stand: the ends of the selection, or those of the view without one (DIAGTOOLS-030).
pub(crate) fn handle_times(tools: &DiagnosticTools) -> TimeSpan {
    tools.selection().unwrap_or_else(|| TimeSpan::new(tools.view().start(), tools.view().end()))
}

/// Returns the time at `x` of what is in view, and no later than the present.
fn time_at(tools: &DiagnosticTools, x: f64) -> SessionTime {
    tools.view().time_at(x.clamp(0.0, tools.view().width())).earlier_of(tools.now())
}
