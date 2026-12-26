//! The [`LaterRestore`] type.

use rustide_commands::CommandOrigin;
use rustide_workspace::EvaluationClearance;

/// Who wants the packages restored once the restore or build that runs now has ended (RESTORE-045). However many have asked, one restore follows.
#[derive(Debug, Default)]
pub(crate) struct LaterRestore {
    /// Whether a person has asked for it, or Rustide itself.
    is_for_person: bool,
    /// The agent that has asked for it last, with what allowed it then. What the agent needs is asked again before the restore starts (RESTORE-049).
    agent: Option<(CommandOrigin, EvaluationClearance)>,
}

impl LaterRestore {
    /// Returns whether nobody has asked for it.
    pub(crate) const fn is_empty(&self) -> bool {
        !self.is_for_person && self.agent.is_none()
    }

    /// Returns whether a person has asked for it, or Rustide itself.
    pub(crate) const fn is_for_person(&self) -> bool {
        self.is_for_person
    }

    /// Takes note that `origin` has asked for it, as `clearance` allows.
    pub(crate) fn add(&mut self, origin: CommandOrigin, clearance: EvaluationClearance) {
        match origin {
            CommandOrigin::User | CommandOrigin::Rustide => self.is_for_person = true,
            CommandOrigin::Agent(_) => self.agent = Some((origin, clearance)),
        }
    }

    /// Forgets what `origin` may take back by cancelling: everything, or for an agent only what agents have asked for.
    pub(crate) fn cancel(&mut self, origin: CommandOrigin) {
        match origin {
            CommandOrigin::User | CommandOrigin::Rustide => *self = Self::default(),
            CommandOrigin::Agent(_) => self.agent = None,
        }
    }

    /// Adds those who have asked in `other`, which was before.
    pub(crate) fn put_back(&mut self, other: Self) {
        self.is_for_person |= other.is_for_person;
        self.agent = self.agent.take().or(other.agent);
    }

    /// Returns the agent that has asked for it, with what allowed it then.
    pub(crate) fn into_agent(self) -> Option<(CommandOrigin, EvaluationClearance)> {
        self.agent
    }
}

#[cfg(test)]
#[path = "../tests/unit/later_restore.rs"]
mod tests;
