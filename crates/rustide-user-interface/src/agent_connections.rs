//! The [`AgentConnections`] type.

use std::collections::HashSet;

use gpui::{App, Global};
use rustide_commands::{AgentConnectionId, CommandOrigin};
use serde_json::{Value, json};

use crate::{AgentFolders, QuestionService};

/// The connections of AI agents: which are there, which have ended, and whether agents can connect at all. Automation reports all of it, and what waits for an
/// agent looks here whether it still waits for somebody.
#[derive(Debug, Default)]
pub struct AgentConnections {
    /// The agents that are connected.
    connected: HashSet<AgentConnectionId>,
    /// The connections that have ended.
    ended: HashSet<AgentConnectionId>,
    /// Whether agents can connect.
    acceptance: AgentAcceptance,
}

/// Whether AI agents can reach this Rustide now, which follows what the user chose a moment later, or not at all (MCPOPTIONS-016).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum AgentAcceptance {
    /// They cannot.
    #[default]
    Off,
    /// They can.
    On,
    /// They cannot although the user wants it, for this reason, a sentence.
    Failed(String),
}

impl Global for AgentConnections {}

impl AgentConnections {
    /// Reports that an agent works through `connection` from now on, once it has proved that it may.
    pub fn connect(app: &mut App, connection: AgentConnectionId) {
        let connections = app.default_global::<Self>();
        if !connections.ended.contains(&connection) && connections.connected.insert(connection) {
            app.refresh_windows();
        }
    }

    /// Reports whether agents can reach this Rustide now.
    pub fn set_acceptance(app: &mut App, acceptance: AgentAcceptance) {
        app.default_global::<Self>().acceptance = acceptance;
        app.refresh_windows();
    }

    /// Returns whether agents can reach this Rustide now.
    pub(crate) fn acceptance(app: &App) -> AgentAcceptance {
        app.try_global::<Self>().map_or_default(|connections| connections.acceptance.clone())
    }

    /// Returns how many agents are connected.
    pub(crate) fn count(app: &App) -> usize {
        app.try_global::<Self>().map_or(0, |connections| connections.connected.len())
    }

    /// Returns how many agents are connected, as a sentence (MCPOPTIONS-013).
    pub(crate) fn sentence(app: &App) -> String {
        match Self::count(app) {
            0 => "No agent is connected.".to_owned(),
            1 => "1 agent is connected.".to_owned(),
            count => format!("{count} agents are connected."),
        }
    }

    /// Returns the value of the state `mcp.connections` (MCPOPTIONS-056).
    pub(crate) fn state(app: &App) -> Value {
        json!({ "count": Self::count(app) })
    }

    /// Reports that all connections have ended, because Rustide accepts no agents any more.
    pub fn end_all(app: &mut App) {
        let connected = app.try_global::<Self>().map_or_default(|connections| connections.connected.clone());
        for connection in connected {
            Self::end(app, connection);
        }
    }

    /// Reports that `connection` has ended. If the agent that used it caused the open question, the question gets the way out (QUESTION-065).
    /// The folders that the agent was given end with it ([`AgentFolders`], MCPOPTIONS-059).
    pub fn end(app: &mut App, connection: AgentConnectionId) {
        let connections = app.default_global::<Self>();
        connections.ended.insert(connection);
        if connections.connected.remove(&connection) {
            app.refresh_windows();
        }
        AgentFolders::take_back(app, connection);
        if let Some(question) = QuestionService::open(app).filter(|question| question.origin == CommandOrigin::Agent(Some(connection))) {
            QuestionService::withdraw(app, question.id);
        }
    }

    /// Returns whether `origin` is an agent whose connection has ended.
    pub fn has_ended(app: &App, origin: CommandOrigin) -> bool {
        match origin {
            CommandOrigin::Agent(Some(connection)) => app.try_global::<Self>().is_some_and(|connections| connections.ended.contains(&connection)),
            CommandOrigin::Agent(None) | CommandOrigin::User | CommandOrigin::Rustide => false,
        }
    }
}
