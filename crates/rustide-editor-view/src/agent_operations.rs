//! What became of the last commands of agents that act only after a look at the disk or an answer about quick actions, as the state `editor.agent-commands`
//! tells it (COMPARE-105, GITLINK-041).

use std::{collections::VecDeque, mem, rc::Rc};

use gpui::{App, Global};
use rustide_commands::CommandOrigin;
use rustide_user_interface::{AgentConnections, CommandDispatcher, FileAccess, StateRegistry, TextByReader};
use serde_json::{Value, json};

/// The state that has the last operations.
const AGENT_COMMANDS_STATE: &str = "editor.agent-commands";

/// How many operations of each agent that are over the state keeps.
const KEPT_OPERATIONS: usize = 10;

/// How many operations of each agent that still run the state keeps, so that an agent that starts one after the other takes no memory without end.
const MAXIMUM_RUNNING_OPERATIONS: usize = 100;

/// What tells an agent where it reads how a command ended that answered with an operation.
pub const AGENT_OPERATION_NOTE: &str = "When it answers with an operation, the state editor.agent-commands says under that number how it ended.";

/// How far an operation has come.
#[derive(Debug, Clone, PartialEq, Eq)]
enum AgentOperationStatus {
    /// It is looked up where the files lie.
    Running,
    /// The command did what it does.
    Finished,
    /// It changed nothing, for the reason in the message.
    Failed(TextByReader),
}

/// One command of an agent.
#[derive(Debug)]
struct AgentOperation {
    /// Its number, which the command returned.
    number: u64,
    /// The agent that ran it, the only one that reads of it.
    origin: CommandOrigin,
    /// How far it is.
    status: AgentOperationStatus,
}

/// The last commands of agents that began with a look at the disk, oldest first. Whoever runs such a command calls [`Self::start`] and answers with the number,
/// and calls [`Self::end`] once it is over. The reason of a failure is told to that agent alone, so it is the one that the agent would get as an answer. One
/// that can name a file goes to [`Self::end_by_reader`].
#[derive(Debug, Default)]
pub struct AgentOperations {
    /// The number of the last one.
    last_number: u64,
    /// The last ones.
    kept: VecDeque<AgentOperation>,
}

impl Global for AgentOperations {}

impl AgentOperations {
    /// Registers the state.
    ///
    /// # Errors
    ///
    /// Returns the identifier of the state when it is already registered.
    pub(crate) fn register(app: &mut App) -> Result<(), &'static str> {
        StateRegistry::register(
            app,
            AGENT_COMMANDS_STATE,
            "The last commands of the agent that reads this which looked at the disk before they opened a comparison, or acted on one, on a text with notes beside its lines or on the list of files of commits, that asked for quick actions or chose one, or that inserted a file, oldest first: the number that the command returned as its operation, its status (running, finished or failed), and why nothing changed when it failed. A person reads those of every agent.",
            Rc::new(Self::state),
        )
    }

    /// Adds an operation of whoever is behind what runs now, and returns its number.
    pub fn start(app: &mut App) -> u64 {
        let origin = CommandDispatcher::origin(app);
        let mut kept = mem::take(&mut app.default_global::<Self>().kept);
        kept.retain(|operation| !AgentConnections::has_ended(app, operation.origin));
        let operations = app.default_global::<Self>();
        operations.kept = kept;
        operations.last_number = operations.last_number.saturating_add(1);
        operations.kept.push_back(AgentOperation { number: operations.last_number, origin, status: AgentOperationStatus::Running });
        operations.keep_last(MAXIMUM_RUNNING_OPERATIONS, |operation| operation.origin == origin && operation.status == AgentOperationStatus::Running);
        operations.last_number
    }

    /// Records how the operation `number` ended: `outcome` is the reason when it changed nothing.
    pub fn end(app: &mut App, number: u64, outcome: Result<(), String>) {
        Self::end_by_reader(app, number, outcome.map_err(TextByReader::new));
    }

    /// Does what [`Self::end`] does with a reason that can tell something which is kept from the agent. What the agent reads of it is decided whenever it reads
    /// the state.
    pub(crate) fn end_by_reader(app: &mut App, number: u64, outcome: Result<(), TextByReader>) {
        let operations = app.default_global::<Self>();
        let Some(found) = operations.kept.iter_mut().find(|operation| operation.number == number) else { return };
        found.status = outcome.map_or_else(AgentOperationStatus::Failed, |()| AgentOperationStatus::Finished);
        let origin = found.origin;
        operations.keep_last(KEPT_OPERATIONS, |operation| operation.origin == origin && operation.status != AgentOperationStatus::Running);
    }

    /// Lets go of the oldest operations of those that `is_counted` picks until at most `maximum` of them are left. It picks those of one agent, so none
    /// pushes out what another has not read yet, and either those that run or those that are over.
    fn keep_last(&mut self, maximum: usize, is_counted: impl Fn(&AgentOperation) -> bool) {
        let count = self.kept.iter().filter(|operation| is_counted(operation)).count();
        let mut left_over = count.saturating_sub(maximum);
        self.kept.retain(|operation| {
            let goes = left_over > 0 && is_counted(operation);
            left_over = left_over.saturating_sub(usize::from(goes));
            !goes
        });
    }

    /// Returns the state as whoever asks right now may read it.
    fn state(app: &App) -> Value {
        let (reader, access) = (CommandDispatcher::origin(app), FileAccess::now(app));
        let is_told = |operation: &&AgentOperation| !matches!(reader, CommandOrigin::Agent(_)) || operation.origin == reader;
        let entry = |operation: &AgentOperation| {
            let (status, message) = match &operation.status {
                AgentOperationStatus::Running => ("running", None),
                AgentOperationStatus::Finished => ("finished", None),
                AgentOperationStatus::Failed(message) => ("failed", Some(message.for_reader(&access))),
            };
            json!({ "operation": operation.number, "status": status, "message": message })
        };
        let entries: Vec<Value> = app.try_global::<Self>().map_or_default(|operations| operations.kept.iter().filter(is_told).map(entry).collect());
        json!({ "operations": entries })
    }
}
