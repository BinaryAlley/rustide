//! The [`StepGoal`] and [`StepCourse`] types.

use rustide_debug_adapter::DebuggedThreadId;

use crate::DebugStepKind;

/// The step that the user has asked for, while the program runs. The debugger forgets a step when a breakpoint interrupts it, so a session that lets the
/// program go on from there takes it to where the step would have ended (BREAKPOINT-082).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct StepGoal {
    /// The kind of the step.
    kind: DebugStepKind,
    /// The thread that takes it.
    thread_id: DebuggedThreadId,
    /// How many calls were on the thread's call stack when it began, as far as that is known.
    begun_at: Option<u64>,
    /// Whether the program takes a step now that only leads out of a call that a breakpoint was in.
    is_way_back: bool,
}

/// How a step goes on after a breakpoint has interrupted it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StepCourse {
    /// The program is where the step ends.
    Ended,
    /// The debugger has to take a step.
    Take {
        /// Its kind.
        kind: DebugStepKind,
        /// Whether that step only leads back, so that where it ends the step of the user has not ended yet.
        is_way_back: bool,
    },
    /// Nobody can say, because the debugger did not tell how many calls there are.
    Lost,
}

impl StepGoal {
    /// Creates the goal of a step of `kind` that `thread_id` takes when `begun_at` calls are on its call stack.
    pub(crate) const fn new(kind: DebugStepKind, thread_id: DebuggedThreadId, begun_at: Option<u64>) -> Self {
        Self { kind, thread_id, begun_at, is_way_back: false }
    }

    /// Returns the thread that takes the step.
    pub(crate) const fn thread_id(self) -> DebuggedThreadId {
        self.thread_id
    }

    /// Returns whether the program takes a step now that only leads back.
    pub(crate) const fn is_way_back(self) -> bool {
        self.is_way_back
    }

    /// Takes that the program takes a step now that only leads back, or no such step.
    pub(crate) const fn set_way_back(&mut self, is_way_back: bool) {
        self.is_way_back = is_way_back;
    }

    /// Takes that `count` calls were on the call stack when the step began, when that was not known.
    pub(crate) const fn set_begun_at(&mut self, count: Option<u64>) {
        if self.begun_at.is_none() {
            self.begun_at = count;
        }
    }

    /// Returns whether the step, which has ended where its thread has `depth` calls on its call stack, ended at the start of a statement. A step that has led
    /// back to the caller ends in the middle of the caller's statement.
    pub(crate) fn does_end_at_statement(self, depth: Option<u64>) -> bool {
        let has_left = self.begun_at.zip(depth).is_some_and(|(begun_at, depth)| depth < begun_at);
        self.kind != DebugStepKind::Out && !has_left
    }

    /// Returns how the step goes on from where its thread has `depth` calls on its call stack. `is_at_statement` says whether the thread is at the start of a
    /// statement, as at a breakpoint, or still in the middle of one, as after a call has returned.
    pub(crate) fn course_from(self, depth: Option<u64>, is_at_statement: bool) -> StepCourse {
        let (Some(begun_at), Some(depth)) = (self.begun_at, depth) else { return StepCourse::Lost };
        let is_deep = match self.kind {
            DebugStepKind::Over | DebugStepKind::Into => depth > begun_at,
            DebugStepKind::Out => depth >= begun_at,
        };
        if is_deep {
            StepCourse::Take { kind: DebugStepKind::Out, is_way_back: true }
        } else if depth == begun_at && !is_at_statement {
            StepCourse::Take { kind: self.kind, is_way_back: false }
        } else {
            StepCourse::Ended
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/step_goal.rs"]
mod tests;
