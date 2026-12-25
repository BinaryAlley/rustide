//! The [`GraphPointer`] type: the pointer over a graph, and what the box beside it says (DIAGTOOLS-047, DIAGTOOLS-051, DIAGTOOLS-132).

use rustide_theme::ThemeMetrics;
use rustide_user_interface::FileAccess;

use crate::{
    diagnostic_tools::DiagnosticTools,
    graph_kind::GraphKind,
    pause::EventPlace,
    run_stretches::RunStretch,
    time_text::{exact_time, long_duration, long_time},
};

/// Where the pointer is over a graph.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct GraphPointer {
    /// The graph.
    pub(crate) graph: GraphKind,
    /// How many pixels right of the graph's left edge it is.
    pub(crate) x: f64,
    /// How many pixels below the graph's upper edge it is.
    pub(crate) y: f64,
}

impl GraphPointer {
    /// Returns the lines of the box for the one with `access`, or `None` where there is nothing to say: beside the bars, and where no value came.
    pub(crate) fn box_lines(self, tools: &DiagnosticTools, metrics: &ThemeMetrics, access: &FileAccess) -> Option<Vec<String>> {
        let time = tools.view().time_at(self.x);
        match self.graph {
            GraphKind::Events => self.stretch(tools).map(|stretch| {
                let place = tools.told_place(stretch.event, stretch.place.as_ref(), access).map(EventPlace::text);
                let texts = [format!("Time: {}", long_time(stretch.span.start())), format!("Duration: {}", long_duration(stretch.span.length()))];
                [DiagnosticTools::pause_label(stretch).to_owned()].into_iter().chain(place).chain(texts).collect()
            }),
            GraphKind::Memory if self.y < f64::from(metrics.diagnostic_collection_height.get()) => {
                let tolerance = f64::from(metrics.diagnostic_collection_width.get()) * tools.view().milliseconds_per_pixel();
                let mark = tools.collections().nearest(time, tolerance);
                let lines = |generation: u8, at: String| vec!["Garbage collection".to_owned(), format!("Generation: {generation}"), format!("Time: {at}")];
                mark.map(|found| lines(found.generation, exact_time(found.time))).or_else(|| self.value_lines(tools))
            }
            GraphKind::Memory | GraphKind::Processor => self.value_lines(tools),
        }
    }

    /// Returns the value of the graph under the pointer.
    pub(crate) fn value(self, tools: &DiagnosticTools) -> Option<f64> {
        tools.measurement(self.graph)?.values.value_at(tools.view().time_at(self.x))
    }

    /// Returns the bar under the pointer.
    pub(crate) fn stretch(self, tools: &DiagnosticTools) -> Option<&RunStretch> {
        if self.graph == GraphKind::Events { tools.stretches().at(tools.view().time_at(self.x)) } else { None }
    }

    /// Returns the time and the value under the pointer.
    fn value_lines(self, tools: &DiagnosticTools) -> Option<Vec<String>> {
        let unit = if self.graph == GraphKind::Memory { " MB" } else { "%" };
        let value = self.value(tools)?;
        Some(vec![format!("Time: {}", exact_time(tools.view().time_at(self.x))), format!("Value: {value:.0}{unit}")])
    }
}
