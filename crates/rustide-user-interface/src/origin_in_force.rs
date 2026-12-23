//! The [`OriginInForce`] type.

use std::cell::Cell;

use gpui::App;
use rustide_commands::CommandOrigin;

/// On whose behalf what runs on the user interface thread runs right now. [`crate::CommandDispatcher`] keeps one and answers from it.
#[derive(Debug, Default)]
pub(crate) struct OriginInForce {
    /// On whose behalf the work runs that runs right now, or `None` while nobody in particular is behind it.
    of_this_work: Cell<Option<CommandOrigin>>,
}

impl OriginInForce {
    /// Returns on whose behalf what runs right now runs, or `None` while nobody in particular is behind it.
    pub(crate) fn current(&self) -> Option<CommandOrigin> {
        self.of_this_work.get()
    }

    /// Runs `work` on behalf of `origin` and returns what it returns. Afterwards whoever was in force before is in force again.
    pub(crate) fn run_for<T>(&self, app: &mut App, origin: CommandOrigin, work: impl FnOnce(&mut App) -> T) -> T {
        let earlier = self.of_this_work.replace(Some(origin));
        let result = work(app);
        self.of_this_work.set(earlier);
        result
    }
}
