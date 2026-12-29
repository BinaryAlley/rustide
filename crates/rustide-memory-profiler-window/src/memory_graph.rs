//! The [`MemoryGraph`] type.

use rustide_process_diagnostics::ProcessDiagnosticsEvent;
use rustide_user_interface::{SessionTime, TimeSpan, TimeView};

use crate::{
    memory_area::{AreaSizes, MemoryArea},
    memory_timeline::MemoryTimeline,
};

/// The smallest scale of the graph, in bytes.
const SMALLEST_SCALE: f64 = 1_024.0 * 1_024.0;

/// The graph of the memory of a session: what was measured, the part of the time in view, and the time at the pointer (MEMPROF-018, MEMPROF-021, MEMPROF-022).
/// It knows nothing of windows.
#[derive(Debug)]
pub(crate) struct MemoryGraph {
    /// What was measured.
    timeline: MemoryTimeline,
    /// The part of the time that the graph shows.
    view: TimeView,
    /// The whole time, as the strip below the graph shows it.
    strip: TimeView,
    /// The time for which the legend has the sizes, or `None` for the present.
    pointer: Option<SessionTime>,
    /// Whether what is not managed is shown.
    shows_unmanaged: bool,
    /// Whether more is to come.
    is_running: bool,
}

impl MemoryGraph {
    /// Creates the graph of a program that has just begun to be measured.
    pub(crate) fn new() -> Self {
        Self { timeline: MemoryTimeline::new(), view: TimeView::default(), strip: TimeView::default(), pointer: None, shows_unmanaged: true, is_running: true }
    }

    /// Takes in what was found out about the program, and follows it.
    pub(crate) fn take(&mut self, events: &[ProcessDiagnosticsEvent]) {
        for event in events {
            self.timeline.take(event);
        }
        let now = self.now();
        if self.view.is_whole() {
            self.view.show_whole(now);
        } else {
            self.view.advance(now);
        }
        self.strip.show_whole(now);
    }

    /// Takes note that no more numbers come. Everything that was measured stays.
    pub(crate) const fn stop(&mut self) {
        self.is_running = false;
    }

    /// Returns what was measured.
    pub(crate) const fn timeline(&self) -> &MemoryTimeline {
        &self.timeline
    }

    /// Returns the part of the time in view.
    pub(crate) const fn view(&self) -> &TimeView {
        &self.view
    }

    /// Returns the whole time as the strip shows it.
    pub(crate) const fn strip(&self) -> &TimeView {
        &self.strip
    }

    /// Returns the time up to which anything is known.
    pub(crate) const fn now(&self) -> SessionTime {
        self.timeline.now()
    }

    /// Returns the time at the pointer.
    pub(crate) const fn pointer(&self) -> Option<SessionTime> {
        self.pointer
    }

    /// Returns whether what is not managed is shown.
    pub(crate) const fn shows_unmanaged(&self) -> bool {
        self.shows_unmanaged
    }

    /// Returns whether more is to come.
    pub(crate) const fn is_running(&self) -> bool {
        self.is_running
    }

    /// Takes note that the graph and the strip are drawn `width` pixels wide. Returns whether that is new.
    pub(crate) fn set_width(&mut self, width: f64) -> bool {
        if (self.view.width() - width).abs() < 0.5 && (self.strip.width() - width).abs() < 0.5 {
            return false;
        }
        let now = self.now();
        self.view.set_width(width, now);
        self.strip.set_width(width, now);
        self.strip.show_whole(now);
        true
    }

    /// Makes the part in view `factor` times as long around `time`, or around its middle.
    pub(crate) fn zoom(&mut self, time: Option<SessionTime>, factor: f64) {
        let middle = self.view.time_at(self.view.width() / 2.0);
        self.view.zoom_around(time.unwrap_or(middle), factor);
        self.follow_the_end();
    }

    /// Shows `stretch`.
    pub(crate) fn show_stretch(&mut self, stretch: TimeSpan) {
        self.view.show(stretch);
        self.follow_the_end();
    }

    /// Follows the running program from now on, or shows the last part of one that has ended.
    pub(crate) fn follow(&mut self) {
        let now = self.now();
        if self.is_running {
            self.view.follow(now);
        } else {
            let start = SessionTime::from_milliseconds(self.view.last_start(now));
            self.view.show(TimeSpan::new(start, SessionTime::from_milliseconds(start.milliseconds() + self.view.length())));
        }
    }

    /// Shows the whole time from now on.
    pub(crate) fn show_whole(&mut self) {
        self.view.show_whole(self.now());
    }

    /// Goes on with following when the end of the time is in view (MEMPROF-018).
    fn follow_the_end(&mut self) {
        let now = self.now();
        if self.is_running && self.view.start() <= now && self.view.end() >= now {
            self.view.follow(now);
        }
    }

    /// Lets the legend have the sizes at `time`, or the present ones.
    pub(crate) const fn point_at(&mut self, time: Option<SessionTime>) {
        self.pointer = time;
    }

    /// Shows what is not managed, or takes it out of the graph.
    pub(crate) const fn toggle_unmanaged(&mut self) {
        self.shows_unmanaged = !self.shows_unmanaged;
    }

    /// Returns the sizes that the legend has: those at the pointer, or the present ones.
    pub(crate) fn legend_sizes(&self) -> Option<AreaSizes> {
        self.pointer.map_or_else(|| self.timeline.has_numbers().then(|| self.timeline.present()), |time| self.timeline.sizes_at(time))
    }

    /// Returns the areas that are shown, from below.
    pub(crate) fn areas(&self) -> impl DoubleEndedIterator<Item = MemoryArea> + use<> {
        let shows_unmanaged = self.shows_unmanaged;
        MemoryArea::ALL.into_iter().filter(move |area| shows_unmanaged || *area != MemoryArea::Unmanaged)
    }

    /// Returns how many bytes the graph is high: a round number a little above the highest value in view.
    pub(crate) fn scale(&self) -> f64 {
        round_scale(self.timeline.highest(&self.view, self.shows_unmanaged))
    }

    /// Returns the times of the points that are drawn, at most two for each column of pixels.
    pub(crate) fn drawn_times(&self) -> Vec<SessionTime> {
        let Some((_, series)) = self.timeline.tops().next_back() else { return Vec::new() };
        let mut times: Vec<SessionTime> = series.runs(&self.view).into_iter().flatten().map(|drawn| self.view.time_at(drawn.x)).collect();
        times.dedup();
        times
    }
}

/// Returns the smallest of 1, 2 and 5 MB with any number of zeros that has some room above `highest`.
fn round_scale(highest: f64) -> f64 {
    let wanted = highest * 1.05;
    let mut unit = SMALLEST_SCALE;
    while unit * 5.0 < wanted {
        unit *= 10.0;
    }
    [1.0, 2.0].into_iter().map(|step| unit * step).find(|scale| *scale >= wanted).unwrap_or(unit * 5.0)
}

#[cfg(test)]
#[path = "../tests/unit/memory_graph.rs"]
mod tests;
