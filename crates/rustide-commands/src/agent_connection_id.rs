//! The [`AgentConnectionId`] type.

/// The number of one connection of an AI agent to Rustide, from when it connects until it ends. No two connections of a process have the same number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AgentConnectionId(u64);

impl AgentConnectionId {
    /// Returns the identifier of the connection numbered `number`.
    pub const fn new(number: u64) -> Self {
        Self(number)
    }

    /// Returns the connection's number.
    pub const fn get(self) -> u64 {
        self.0
    }
}

#[cfg(test)]
#[path = "../tests/unit/agent_connection_id.rs"]
mod tests;
