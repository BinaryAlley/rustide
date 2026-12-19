//! The [`AgentConnections`] type.

use std::collections::HashSet;

use gpui::{App, Global};
use rustide_commands::{AgentConnectionId, CommandOrigin};

use crate::{AgentFolders, QuestionService};

/// The connections of AI agents that have ended. Automation reports each end, and what waits for an agent looks here whether it still waits for somebody.
#[derive(Debug, Default)]
pub struct AgentConnections {
    /// The connections that have ended.
    ended: HashSet<AgentConnectionId>,
}

impl Global for AgentConnections {}

impl AgentConnections {
    /// Reports that `connection` has ended. If the agent that used it caused the open question, the question gets the way out (QUESTION-065).
    /// The folders that the agent was given end with it ([`AgentFolders`], MCPOPTIONS-059).
    pub fn end(app: &mut App, connection: AgentConnectionId) {
        app.default_global::<Self>().ended.insert(connection);
        AgentFolders::take_back(app, connection);
        if let Some(question) = QuestionService::open(app).filter(|question| question.origin == CommandOrigin::Agent(Some(connection))) {
            QuestionService::withdraw(app, question.id);
        }
    }

    /// Returns whether `origin` is an agent whose connection has ended.
    pub(crate) fn has_ended(app: &App, origin: CommandOrigin) -> bool {
        match origin {
            CommandOrigin::Agent(Some(connection)) => app.try_global::<Self>().is_some_and(|connections| connections.ended.contains(&connection)),
            CommandOrigin::Agent(None) | CommandOrigin::User | CommandOrigin::Rustide => false,
        }
    }
}
