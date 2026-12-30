//! The [`WritingStart`] type.

use std::sync::Arc;

use gpui::{App, Subscription};
use parking_lot::Mutex;
use rustide_commands::{AgentPermission, CommandOrigin};

use crate::{AgentConnections, AgentPermissions, CommandDispatcher, FileChangesError, SettingsRegistry};

/// Why nothing is written any more for an agent whose connection has ended, as a sentence.
pub(crate) const AGENT_IS_GONE: &str = "The agent that wanted this is gone.";

/// The moment at which files on disk begin to be changed, shared by the threads that change them and the user interface thread, which can forbid it until then.
///
/// Threads that are to write wait for their turn in the background, for as long as other work keeps them from it. What was allowed when they were asked for can
/// be forbidden by the time they get there. Of beginning and forbidding, what comes first counts, so nothing is stopped halfway (RENAME-034, MCPOPTIONS-041).
#[derive(Debug, Clone, Default)]
pub struct WritingStart(Arc<Mutex<StartState>>);

impl WritingStart {
    /// Returns the start of something that `origin` wants, for which an agent needs `needs`. It is forbidden as soon as the user takes one of them or MCP away,
    /// or the connection of the agent ends, for as long as the returned subscriptions live (FILEOP-218). A person is never stopped.
    ///
    /// # Errors
    ///
    /// Returns that one of these has happened already.
    pub(crate) fn with_needs(
        app: &mut App,
        origin: CommandOrigin,
        needs: Vec<&'static AgentPermission>,
    ) -> Result<(Self, Vec<Subscription>), FileChangesError> {
        if AgentConnections::has_ended(app, origin) {
            return Err(FileChangesError::GivenUp);
        }
        AgentPermissions::check_going_on_for(app, origin, &needs).map_err(|refusal| FileChangesError::Refused { refusal })?;
        Ok(Self::with_check(app, origin, move |check_app| AgentPermissions::check_going_on(check_app, &needs)))
    }

    /// Returns the start of something that `origin` wants, which `check`, called on behalf of that one whenever the user changes what agents may do, forbids
    /// with what it returns. So does the end of the agent's connection. Both hold for as long as the returned subscriptions live, and neither for a person.
    pub(crate) fn with_check(app: &mut App, origin: CommandOrigin, check: impl Fn(&mut App) -> Result<(), String> + 'static) -> (Self, Vec<Subscription>) {
        let start = Self::default();
        if !matches!(origin, CommandOrigin::Agent(_)) {
            return (start, Vec::new());
        }
        let (switched, left) = (start.clone(), start.clone());
        let switching = app.observe_global::<SettingsRegistry>(move |settings_app| {
            if let Err(refusal) = CommandDispatcher::run_for(settings_app, origin, &check) {
                switched.forbid(refusal);
            }
        });
        let leaving = app.observe_global::<AgentConnections>(move |ending_app| {
            if AgentConnections::has_ended(ending_app, origin) {
                left.give_up();
            }
        });
        (start, vec![switching, leaving])
    }

    /// Does what [`Self::try_begin`] does, for whoever has to say why it is forbidden.
    ///
    /// # Errors
    ///
    /// Returns that, as a sentence.
    pub fn begin(&self) -> Result<(), String> {
        if self.try_begin() { Ok(()) } else { Err(self.refusal().unwrap_or_else(|| AGENT_IS_GONE.to_owned())) }
    }

    /// Begins to write, or goes on with it, and returns whether that is so. It is not once somebody has forbidden it.
    pub(crate) fn try_begin(&self) -> bool {
        let mut state = self.0.lock();
        if matches!(*state, StartState::Waiting) {
            *state = StartState::Begun;
        }
        matches!(*state, StartState::Begun)
    }

    /// Forbids to begin because of `refusal`, which is what the agent is told. This does nothing when the writing has begun or was forbidden before.
    pub(crate) fn forbid(&self, refusal: String) {
        let mut state = self.0.lock();
        if matches!(*state, StartState::Waiting) {
            *state = StartState::Forbidden(refusal);
        }
    }

    /// Forbids to begin because nobody is there any more who wants it. This does nothing when the writing has begun or was forbidden before.
    fn give_up(&self) {
        let mut state = self.0.lock();
        if matches!(*state, StartState::Waiting) {
            *state = StartState::GivenUp;
        }
    }

    /// Returns what the agent is told when the writing was forbidden before it began, and nothing when the agent is gone.
    pub(crate) fn refusal(&self) -> Option<String> {
        match &*self.0.lock() {
            StartState::Forbidden(refusal) => Some(refusal.clone()),
            StartState::Waiting | StartState::Begun | StartState::GivenUp => None,
        }
    }
}

/// How far the writing is.
#[derive(Debug, Default)]
enum StartState {
    /// Nothing was changed yet.
    #[default]
    Waiting,
    /// Some thread has begun.
    Begun,
    /// Nobody may begin any more, for the reason given.
    Forbidden(String),
    /// Nobody may begin any more, because the agent that wanted it is gone.
    GivenUp,
}

#[cfg(test)]
#[path = "../tests/unit/writing_start.rs"]
mod tests;
