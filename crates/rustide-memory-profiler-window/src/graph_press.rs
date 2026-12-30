//! The [`GraphPress`] type.

use rustide_user_interface::{SessionTime, TimeSpan};

use crate::memory_graph::MemoryGraph;

/// What the mouse has taken hold of in the graph or in the strip with the whole time (MEMPROF-018, MEMPROF-090).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum GraphPress {
    /// The graph, at this time.
    Graph(SessionTime),
    /// The stretch of which the allocations are asked, which has one end at this time.
    Stretch(SessionTime),
    /// The frame in the strip, so many milliseconds behind its start.
    Frame(f64),
    /// One end of the frame. The other one stays at this time.
    End(SessionTime),
}

impl GraphPress {
    /// Returns what a press in the strip at `x` takes hold of, when an end of the frame is `handle` pixels wide. Beside the frame that is nothing.
    pub(crate) fn in_strip(graph: &MemoryGraph, x: f64, handle: f64) -> Option<Self> {
        let (view, strip) = (graph.view(), graph.strip());
        let (left, right) = (strip.x_of(view.start()).max(0.0), strip.x_of(view.end()).min(strip.width()));
        // Both ends of a very narrow frame are at the same place, so that the nearer one is taken.
        if (x - right).abs() <= handle && (x - right).abs() <= (x - left).abs() {
            Some(Self::End(view.start()))
        } else if (x - left).abs() <= handle {
            Some(Self::End(view.end()))
        } else {
            (left..right).contains(&x).then(|| Self::Frame(strip.time_at(x).milliseconds() - view.start().milliseconds()))
        }
    }

    /// Returns the stretch that comes into view when the pointer is dragged to `x`, or the one that is selected then. That ends at the edges of the graph and
    /// at the present.
    pub(crate) fn drag_to(self, graph: &MemoryGraph, x: f64) -> TimeSpan {
        let (view, strip) = (graph.view(), graph.strip());
        match self {
            Self::Graph(time) => beginning_at(graph, x.mul_add(-view.milliseconds_per_pixel(), time.milliseconds())),
            Self::Stretch(time) => TimeSpan::new(time, view.time_at(x.clamp(0.0, view.width())).earlier_of(graph.now())),
            Self::Frame(offset) => beginning_at(graph, strip.time_at(x).milliseconds() - offset),
            Self::End(other) => TimeSpan::new(other, strip.time_at(x.clamp(0.0, strip.width()))),
        }
    }
}

/// Returns the stretch around the time at `x` in the strip, as long as the view of `graph` is (MEMPROF-018).
pub(crate) fn centered_at(graph: &MemoryGraph, x: f64) -> TimeSpan {
    beginning_at(graph, graph.strip().time_at(x).milliseconds() - graph.view().length() / 2.0)
}

/// Returns the stretch from `start` on, as long as the view of `graph` is. It begins neither before the session nor behind its end.
fn beginning_at(graph: &MemoryGraph, start: f64) -> TimeSpan {
    let first = SessionTime::from_milliseconds(start.min(graph.view().last_start(graph.now())));
    TimeSpan::new(first, SessionTime::from_milliseconds(first.milliseconds() + graph.view().length()))
}

#[cfg(test)]
#[path = "../tests/unit/graph_press.rs"]
mod tests;
