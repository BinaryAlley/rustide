//! The [`OriginInForce`] type.

use std::{cell::Cell, rc::Rc};

use gpui::App;
use rustide_commands::CommandOrigin;

/// On whose behalf what runs on the user interface thread runs right now. [`crate::CommandDispatcher`] keeps one and answers from it.
#[derive(Debug, Default)]
pub(crate) struct OriginInForce {
    /// On whose behalf the work runs that runs right now, or `None` while nobody in particular is behind it.
    of_this_work: Cell<Option<CommandOrigin>>,
}

impl OriginInForce {
    /// How often work that an agent's work left for the end of the update may leave work again while it is still told apart from what others left in the
    /// same update.
    pub(crate) const STEPS_KEPT_APART: usize = 32;

    /// Returns on whose behalf what runs right now runs, or `None` while nobody in particular is behind it.
    pub(crate) fn current(&self) -> Option<CommandOrigin> {
        self.of_this_work.get()
    }

    /// Runs `work` on behalf of `origin` and returns what it returns. Afterwards whoever was in force before is in force again.
    pub(crate) fn run_for<T>(self: &Rc<Self>, app: &mut App, origin: CommandOrigin, work: impl FnOnce(&mut App) -> T) -> T {
        let earlier = self.of_this_work.replace(Some(origin));
        let result = work(app);
        self.of_this_work.set(earlier);
        result
    }

    /// Puts the agent `origin` behind everything that nobody else is behind, until the hold that it returns is dropped.
    pub(crate) fn hold_for_the_update(self: &Rc<Self>, origin: CommandOrigin) -> RestOfUpdateHold {
        RestOfUpdateHold { in_force: Rc::clone(self), origin }
    }
}

/// Keeps an agent behind everything in an update that nobody else is behind ([`OriginInForce::hold_for_the_update`]), until it is dropped.
#[derive(Debug)]
#[must_use]
pub(crate) struct RestOfUpdateHold {
    /// Where the agent is held.
    in_force: Rc<OriginInForce>,
    /// The agent.
    origin: CommandOrigin,
}

#[cfg(test)]
#[path = "../tests/unit/origin_in_force.rs"]
mod tests;
