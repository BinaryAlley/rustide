//! The [`OriginInForce`] type.

use std::{cell::Cell, rc::Rc};

use gpui::{App, AppContext as _, EventEmitter};
use rustide_commands::CommandOrigin;

/// On whose behalf what runs on the user interface thread runs right now. [`crate::CommandDispatcher`] keeps one and answers from it, and its documentation
/// says what a feature may rely on. This is how it is done.
///
/// Work for somebody runs inside [`OriginInForce::run_for`]. What that work leaves for the end of the update runs after it has returned: work that it
/// deferred, an event that a subscriber answers, a change that an observer answers. gpui keeps all of that in one queue and runs it in the order in which
/// it was left, and what such work leaves in turn goes to the end of the same queue. So work for an agent is put between two marks: one is left in the
/// queue before the work starts and one after it has ended, and everything that the work left lies between them. The first mark puts the agent in force,
/// and the second one puts back whoever was in force before. What lies outside of marks is nobody's in particular, as what a person's work left is.
///
/// What the work between two marks leaves lands behind the second mark. So each mark, when gpui comes to it, leaves the next one of its kind. The work of
/// the next step then lies exactly between those two, also when work that others left lies before, between or behind them. gpui does not say whether
/// anything lies between two marks, so this cannot end by itself. After [`OriginInForce::STEPS_KEPT_APART`] steps the agent is instead held behind
/// everything else that runs until the update ends ([`OriginInForce::hold_for_the_update`]). From there on an agent's work is still never taken for a
/// person's, but a person's can be taken for an agent's.
///
/// The update ends when gpui's queue is empty, and only then does gpui drop the events that were emitted in the update. A hold that is emitted as an event
/// is therefore dropped exactly when everything has run.
#[derive(Debug, Default)]
pub(crate) struct OriginInForce {
    /// On whose behalf the work runs that runs right now: the work of [`OriginInForce::run_for`], or work that lies between two marks. `None` while it is
    /// nobody's in particular.
    of_this_work: Cell<Option<CommandOrigin>>,
    /// The agent behind everything else that runs until the update ends, or `None` while nobody is held there.
    of_the_rest: Cell<Option<CommandOrigin>>,
    /// How many holds keep an agent behind the rest of the update.
    rest_hold_count: Cell<usize>,
}

impl OriginInForce {
    /// How often work that an agent's work left for the end of the update may leave work again while it is still told apart from what others left in the
    /// same update. It is far more than the work of a feature does, and small enough that the marks of one piece of work cost no time that anybody notices.
    pub(crate) const STEPS_KEPT_APART: usize = 32;

    /// Returns on whose behalf what runs right now runs, or `None` while nobody in particular is behind it.
    pub(crate) fn current(&self) -> Option<CommandOrigin> {
        self.of_this_work.get().or_else(|| self.of_the_rest.get())
    }

    /// Runs `work` on behalf of `origin` and returns what it returns. Afterwards whoever was in force before is in force again, also when `work` panics.
    /// What the work for an agent leaves for the end of the update is the agent's too.
    pub(crate) fn run_for<T>(self: &Rc<Self>, app: &mut App, origin: CommandOrigin, work: impl FnOnce(&mut App) -> T) -> T {
        // Where the agent is in force already, what the work leaves lands between the marks that are there, or in what is held for the agent.
        let is_marked = matches!(origin, CommandOrigin::Agent(_)) && self.current() != Some(origin);
        let marks = is_marked.then(|| LaterWorkMarks::leave_first(self, origin, app));
        let _put_back = PutBack { in_force: self, earlier: self.of_this_work.replace(Some(origin)) };
        let result = work(app);
        if let Some(marks) = marks {
            marks.close(app);
        }
        result
    }

    /// Puts the agent `origin` behind everything that nobody else is behind, until the hold that it returns is dropped. Whoever owns a whole update keeps
    /// the hold until the update has ended. While two agents are held, nobody can tell their work apart there, so it counts as the work of an agent without
    /// a connection, which may use the folders of neither.
    pub(crate) fn hold_for_the_update(self: &Rc<Self>, origin: CommandOrigin) -> RestOfUpdateHold {
        let held = match self.of_the_rest.get() {
            Some(other) if other != origin => CommandOrigin::Agent(None),
            Some(_) | None => origin,
        };
        self.of_the_rest.set(Some(held));
        self.rest_hold_count.set(self.rest_hold_count.get().saturating_add(1));
        RestOfUpdateHold { in_force: Rc::clone(self) }
    }

    /// Puts the agent `origin` behind everything that nobody else is behind until the update of `app` ends, in which this runs or in which what was left
    /// runs. gpui keeps an event that was emitted until it has run everything that was left for the end of the update, so it drops the hold exactly then.
    fn hold_until_the_update_ends(self: &Rc<Self>, origin: CommandOrigin, app: &mut App) {
        let hold = self.hold_for_the_update(origin);
        drop(app.new(|context| {
            context.emit(hold);
            UpdateEndWatcher
        }));
    }
}

/// Keeps an agent behind everything in an update that nobody else is behind ([`OriginInForce::hold_for_the_update`]), until it is dropped.
#[derive(Debug)]
#[must_use]
pub(crate) struct RestOfUpdateHold {
    /// Where the agent is held.
    in_force: Rc<OriginInForce>,
}

impl Drop for RestOfUpdateHold {
    fn drop(&mut self) {
        let hold_count = self.in_force.rest_hold_count.get().saturating_sub(1);
        self.in_force.rest_hold_count.set(hold_count);
        if hold_count == 0 {
            self.in_force.of_the_rest.set(None);
        }
    }
}

/// Emits a [`RestOfUpdateHold`], which gpui then drops when the update has ended. Nothing listens to it.
struct UpdateEndWatcher;

impl EventEmitter<RestOfUpdateHold> for UpdateEndWatcher {}

/// Puts back who was in force before the work of [`OriginInForce::run_for`], when that work ends or panics.
struct PutBack<'in_force> {
    /// Where to put it back.
    in_force: &'in_force OriginInForce,
    /// Who was in force before.
    earlier: Option<CommandOrigin>,
}

impl Drop for PutBack<'_> {
    fn drop(&mut self) {
        self.in_force.of_this_work.set(self.earlier);
    }
}

/// The marks around what one piece of work for an agent left for the end of the update, and around what that leaves, step by step.
struct LaterWorkMarks {
    /// Where the agent is put in force.
    in_force: Rc<OriginInForce>,
    /// The agent whose work left what lies between the marks.
    origin: CommandOrigin,
    /// Who was in force when gpui came to the first mark of a step, to put back at the second one.
    found: Cell<Option<CommandOrigin>>,
    /// Whether the work has ended, so that the second mark of the first step lies in the queue.
    is_closed: Cell<bool>,
    /// Whether gpui came to the first mark before the work had ended.
    was_reached_early: Cell<bool>,
}

impl LaterWorkMarks {
    /// Leaves the first mark in the queue of `app`, before the work for `origin` starts.
    fn leave_first(in_force: &Rc<OriginInForce>, origin: CommandOrigin, app: &mut App) -> Rc<Self> {
        let marks =
            Rc::new(Self { in_force: Rc::clone(in_force), origin, found: Cell::new(None), is_closed: Cell::new(false), was_reached_early: Cell::new(false) });
        marks.leave_begin(1, app);
        marks
    }

    /// Leaves the second mark behind what the work left, now that the work has ended.
    fn close(self: &Rc<Self>, app: &mut App) {
        if self.was_reached_early.get() {
            // gpui ran what the work had left while the work was still running. It does that outside of an update, where each update inside the work is a
            // whole one. What the work left since then lies behind no first mark. Outside of an update the hold runs it at once, with the agent in force.
            self.in_force.hold_until_the_update_ends(self.origin, app);
        } else {
            self.is_closed.set(true);
            self.leave_end(1, app);
        }
    }

    /// Leaves the first mark of the step `step` at the end of the queue.
    fn leave_begin(self: &Rc<Self>, step: usize, app: &mut App) {
        let marks = Rc::clone(self);
        app.defer(move |later_app| marks.begin(step, later_app));
    }

    /// Puts the agent in force for the work of the step `step`, which follows in the queue, and leaves the first mark of the next step behind its second
    /// mark, which lies in the queue already.
    fn begin(self: &Rc<Self>, step: usize, app: &mut App) {
        if self.is_closed.get() && step <= OriginInForce::STEPS_KEPT_APART {
            self.found.set(self.in_force.of_this_work.replace(Some(self.origin)));
            self.leave_begin(step.saturating_add(1), app);
        } else {
            // No second mark follows what lies behind this one: the steps that are kept apart are over, or the work has not ended, because gpui runs this
            // while the work still runs or because the work panicked.
            self.was_reached_early.set(!self.is_closed.get());
            self.in_force.hold_until_the_update_ends(self.origin, app);
        }
    }

    /// Leaves the second mark of the step `step` at the end of the queue.
    fn leave_end(self: &Rc<Self>, step: usize, app: &mut App) {
        let marks = Rc::clone(self);
        app.defer(move |later_app| marks.end(step, later_app));
    }

    /// Puts back who was in force before the work of the step `step`, and leaves the second mark of the next step behind what that work left.
    fn end(self: &Rc<Self>, step: usize, app: &mut App) {
        self.in_force.of_this_work.set(self.found.take());
        if step < OriginInForce::STEPS_KEPT_APART {
            self.leave_end(step.saturating_add(1), app);
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/origin_in_force.rs"]
mod tests;
