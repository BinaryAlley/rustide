//! The [`ToldProgram`] type.

use std::mem;

use rustide_workspace::{DebugSession, DebugSessionState, DebugStepKind};

use crate::DebuggedProgramEvent;

/// What the subscribers of the debug service were told of a session so far, which says what is news to them.
#[derive(Debug, Default)]
pub(crate) struct ToldProgram {
    /// Whether they know that the session has begun.
    has_begun: bool,
    /// Whether they know that it has ended.
    has_ended: bool,
    /// Whether the program runs, as far as they know.
    is_running: bool,
    /// The process that they were told.
    process_id: Option<u32>,
    /// The number of the pause that they were told last.
    pause_count: u64,
    /// The step that the program was asked for since it was let run last.
    asked_step: Option<DebugStepKind>,
}

impl ToldProgram {
    /// Takes note that the program was asked to take `step`, or to run on without one.
    pub(crate) const fn ask(&mut self, step: Option<DebugStepKind>) {
        self.asked_step = step;
    }

    /// Returns what is news about `session`, in the order in which it happened, and counts it as told. The debugger can tell of the end of a step before it
    /// has confirmed the step: then the program ran all the same.
    pub(crate) fn news(&mut self, session: &DebugSession) -> Vec<DebuggedProgramEvent> {
        let mut news = Vec::new();
        if !session.has_begun() {
            return news;
        }
        if !mem::replace(&mut self.has_begun, true) {
            news.push(DebuggedProgramEvent::SessionBegan);
        }
        if let Some(process_id) = session.process_id().filter(|known| self.process_id != Some(*known)) {
            self.process_id = Some(process_id);
            news.push(DebuggedProgramEvent::ProcessKnown { process_id });
        }
        match session.state() {
            DebugSessionState::Starting => {}
            DebugSessionState::Running => news.extend(self.run()),
            DebugSessionState::Paused { reason, thread_id, .. } => {
                if self.pause_count != session.pause_count() {
                    self.pause_count = session.pause_count();
                    news.extend(self.run());
                }
                // The debugger can take back that the program runs, and then it is in the pause of before (DEBUGRUN-076).
                if mem::take(&mut self.is_running) {
                    news.push(DebuggedProgramEvent::Paused { reason: *reason, thread_id: *thread_id });
                }
            }
            DebugSessionState::Ended(_) => {
                if !mem::replace(&mut self.has_ended, true) {
                    news.push(DebuggedProgramEvent::SessionEnded);
                }
            }
        }
        news
    }

    /// Takes that the program is not told of any more, because another one is the current one now (DEBUGRUN-153), and returns whether the subscribers have to
    /// be told that its session is over for them. When it is told of again, everything about it is news.
    pub(crate) fn leave(&mut self) -> bool {
        let left = mem::take(self);
        left.has_begun && !left.has_ended
    }

    /// Returns that the program runs, unless that is known.
    fn run(&mut self) -> Option<DebuggedProgramEvent> {
        (!mem::replace(&mut self.is_running, true)).then(|| DebuggedProgramEvent::Ran { step: self.asked_step.take() })
    }
}
