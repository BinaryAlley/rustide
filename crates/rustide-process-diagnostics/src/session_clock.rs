//! The [`SessionClock`] and [`SessionMoment`] types.

use std::{
    collections::VecDeque,
    sync::Arc,
    time::{Duration, Instant},
};

use parking_lot::{Condvar, Mutex};

/// How many stretches of running and pausing are remembered. Only what a runtime tells a moment late needs any but the last.
const MAXIMUM_STRETCHES: usize = 1_000;

/// The clock of a debugging session. It goes while the program runs and stands still while it is paused (DIAGTOOLS-048).
///
/// Clones are the same clock. Every method returns at once and can be called on any thread.
#[derive(Debug, Clone)]
pub struct SessionClock {
    /// What the clones share.
    state: Arc<ClockState>,
}

/// What the clones of a [`SessionClock`] share.
#[derive(Debug)]
struct ClockState {
    /// When the program ran and paused.
    timeline: Mutex<Timeline>,
    /// Wakes the threads that wait for a change.
    changed: Condvar,
}

/// When the program ran and paused.
#[derive(Debug)]
struct Timeline {
    /// The stretches in the order of their time. There is always one, and the last one goes on.
    stretches: VecDeque<Stretch>,
    /// Grows whenever a waiting thread should look again.
    change_count: u64,
}

/// A stretch of time in which the program only ran or only paused.
#[derive(Debug, Clone, Copy)]
struct Stretch {
    /// When it began.
    begin: Instant,
    /// The session time at which it began.
    moment: SessionMoment,
}

/// What a [`SessionClock`] shows at one instant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SessionMoment {
    /// The session time.
    pub(crate) session_time: Duration,
    /// Whether the program runs.
    pub(crate) is_running: bool,
}

impl SessionClock {
    /// Creates a clock that goes from now on, at session time 0.
    pub fn start() -> Self {
        let first = Stretch { begin: Instant::now(), moment: SessionMoment { session_time: Duration::ZERO, is_running: true } };
        let timeline = Timeline { stretches: VecDeque::from([first]), change_count: 0 };
        Self { state: Arc::new(ClockState { timeline: Mutex::new(timeline), changed: Condvar::new() }) }
    }

    /// Returns the session time now.
    pub fn session_time(&self) -> Duration {
        self.moment().session_time
    }

    /// Returns whether the clock goes.
    pub fn is_running(&self) -> bool {
        self.moment().is_running
    }

    /// Stops the clock because the program has paused, and returns the session time of the pause. A clock that stands still already is left as it is.
    pub fn pause(&self) -> Duration {
        self.set_running(false)
    }

    /// Lets the clock go on because the program does, and returns the session time from which it goes on. A clock that goes already is left as it is.
    pub fn resume(&self) -> Duration {
        self.set_running(true)
    }

    /// Returns what the clock shows now.
    pub(crate) fn moment(&self) -> SessionMoment {
        let timeline = self.state.timeline.lock();
        timeline.moment_at(Instant::now())
    }

    /// Returns what the clock showed at `instant`. Before the session, that was 0.
    pub(crate) fn moment_at(&self, instant: Instant) -> SessionMoment {
        self.state.timeline.lock().moment_at(instant)
    }

    /// Returns the number that grows with each pause, each end of a pause and each call of [`Self::wake`].
    pub(crate) fn change_count(&self) -> u64 {
        self.state.timeline.lock().change_count
    }

    /// Waits until [`Self::change_count`] is no longer `seen`, at most until `deadline`, and returns it.
    pub(crate) fn wait_for_change(&self, seen: u64, deadline: Instant) -> u64 {
        let mut timeline = self.state.timeline.lock();
        while timeline.change_count == seen {
            if self.state.changed.wait_until(&mut timeline, deadline).timed_out() {
                break;
            }
        }
        timeline.change_count
    }

    /// Ends the waiting of every thread that waits for a change, without one.
    pub(crate) fn wake(&self) {
        self.state.timeline.lock().change_count += 1;
        self.state.changed.notify_all();
    }

    /// Lets the clock go or stand still, and returns the session time.
    fn set_running(&self, is_running: bool) -> Duration {
        let mut timeline = self.state.timeline.lock();
        let now = Instant::now();
        let moment = timeline.moment_at(now);
        if moment.is_running != is_running {
            timeline.stretches.push_back(Stretch { begin: now, moment: SessionMoment { is_running, ..moment } });
            if timeline.stretches.len() > MAXIMUM_STRETCHES {
                timeline.stretches.pop_front();
            }
            timeline.change_count += 1;
            self.state.changed.notify_all();
        }
        moment.session_time
    }
}

impl Timeline {
    /// Returns what the clock showed at `instant`. An instant before all stretches counts as the beginning of the first.
    fn moment_at(&self, instant: Instant) -> SessionMoment {
        let stretch = self.stretches.iter().rev().find(|stretch| stretch.begin <= instant).or_else(|| self.stretches.front());
        stretch.map_or(SessionMoment { session_time: Duration::ZERO, is_running: true }, |stretch| {
            let passed = if stretch.moment.is_running { instant.saturating_duration_since(stretch.begin) } else { Duration::ZERO };
            SessionMoment { session_time: stretch.moment.session_time.saturating_add(passed), ..stretch.moment }
        })
    }
}

#[cfg(test)]
#[path = "../tests/unit/session_clock.rs"]
mod tests;
