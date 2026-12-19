//! The [`CommandOrigin`] type.

use crate::AgentConnectionId;

/// On whose behalf something happens, such as a command that runs (QUESTION-065).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CommandOrigin {
    /// The user, through a menu, a key, a button or anything else in a window.
    User,
    /// An AI agent, with the connection it uses; `None` when a request came without one.
    Agent(Option<AgentConnectionId>),
    /// Rustide itself, such as when it notices that a file has changed on the disk.
    Rustide,
}
