//! [`VariablesLimitsShell`]: a workbench whose debugged program is paused with variables that the test gives, for the tests of what an agent learns from Locals
//! and Autos and of what a hostile debugger can do to them.

use std::{
    collections::{BTreeMap, BTreeSet},
    thread,
    time::Duration,
};

use gpui::ClipboardItem;
use rustide_automation::{AutomationClient as _, AutomationRequest, AutomationResponse, ChannelAutomationClient, RunOutcome, start_automation};
use rustide_commands::CommandOutcome;
use rustide_debug_adapter::{AdapterRequest, fixtures::FakeDebuggedProgram};
use rustide_user_interface::{CommandDispatcher, StatePart, StateRegistry, fixtures::with_mcp_on};
use serde_json::{Value, json};

use crate::debug_limits_shell::{AGENT, DebugLimitsShell, is_of_the_clipboard};

/// The state of the window Locals.
pub(crate) const LOCALS: &str = "debug.locals";

/// The state of the window Autos.
pub(crate) const AUTOS: &str = "debug.autos";

/// The number of the set that holds the variables of the frame, for the fake debugger.
pub(crate) const FRAME_SET: u32 = 1;

/// The workbench with a program that is paused in the solution's folder, at the statement `Nail();`.
pub(crate) struct VariablesLimitsShell {
    /// The workbench.
    pub(crate) shell: DebugLimitsShell,
    /// The program that is debugged.
    pub(crate) program: FakeDebuggedProgram,
}

impl VariablesLimitsShell {
    /// Opens the workbench and lets the program pause with `variables` in its current frame, each as the protocol writes it.
    ///
    /// # Errors
    ///
    /// Returns what could not be set up or did not happen.
    pub(crate) fn paused_with(variables: Vec<Value>) -> Result<Self, String> {
        let (shell, program) = DebugLimitsShell::paused_at("work/Pier.cs", 6, "breakpoint")?;
        shell.fake_adapter.set_variables(FRAME_SET, variables);
        let paused = Self { shell, program };
        paused.pause()?;
        Ok(paused)
    }

    /// Lets the program pause again, and waits until nothing is fetched any more.
    ///
    /// # Errors
    ///
    /// Returns that the pause or its variables do not come.
    pub(crate) fn pause(&self) -> Result<(), String> {
        self.begin_pause()?;
        if self.wait_until(Self::is_settled) { Ok(()) } else { Err(format!("something is still fetched: {}", self.told(LOCALS))) }
    }

    /// Lets the program pause again, and waits until Rustide knows of it.
    ///
    /// # Errors
    ///
    /// Returns that the pause does not come.
    pub(crate) fn begin_pause(&self) -> Result<(), String> {
        let count = |waiting: &Self| waiting.shell.state("debug.session").get("pauseCount").and_then(Value::as_u64).unwrap_or_default();
        let before = count(self);
        self.program.pause("breakpoint");
        if self.wait_until(|waiting| count(waiting) > before) { Ok(()) } else { Err(format!("no pause: {}", self.shell.state("debug.session"))) }
    }

    /// Returns whether neither window waits for the debugger: nothing is fetched, no row is of an earlier pause, and none stands for one that is to come.
    pub(crate) fn is_settled(&self) -> bool {
        let is_waiting = |row: &Value| is_true(row, "isDimmed") || text_in(row, "name").contains("Loading");
        [LOCALS, AUTOS].iter().all(|state| !is_true(&self.shell.state(state), "isFetching") && !self.rows(state).iter().any(is_waiting))
    }

    /// Waits as [`DebugLimitsShell::wait_until`] does.
    pub(crate) fn wait_until(&self, is_met: impl Fn(&Self) -> bool) -> bool {
        self.shell.wait_until(|_| is_met(self))
    }

    /// Returns all rows of the state `state` as the person has them, in as many answers as they take (LONGSTATE-012).
    pub(crate) fn rows(&self, state: &str) -> Vec<Value> {
        rows_in(&self.shell.state(state))
    }

    /// Returns the first row of Locals whose name holds `name`, or null.
    pub(crate) fn row(&self, name: &str) -> Value {
        self.rows(LOCALS).into_iter().find(|row| text_in(row, "name").contains(name)).unwrap_or_default()
    }

    /// Returns what the commands call the first row of Locals whose name holds `name`, or an empty text.
    pub(crate) fn id_of(&self, name: &str) -> String {
        text_in(&self.row(name), "id").to_owned()
    }

    /// Returns how many rows Locals says that it has.
    pub(crate) fn row_count(&self) -> u64 {
        self.shell.state(LOCALS).get("rowCount").and_then(Value::as_u64).unwrap_or(u64::MAX)
    }

    /// Returns the state `state` as the person has it as a text for a message, cut where it gets long.
    pub(crate) fn told(&self, state: &str) -> String {
        self.shell.state(state).to_string().chars().take(2_000).collect()
    }

    /// Opens or closes the row `id` of Locals as a person, and waits until what it fetches has come.
    pub(crate) fn toggle(&self, id: &str) -> (CommandOutcome, bool) {
        let outcome = self.shell.run_as_a_person("variables.toggle-row", &[("row", id), ("window", "locals")]);
        (outcome, self.wait_until(Self::is_settled))
    }

    /// Returns the part of the state `state` with at most `count` items from `start` on, as an agent reads it while exactly `permissions` are on. Without both
    /// it is what a read gives that asks for no part.
    pub(crate) fn part_for_an_agent(&self, permissions: &[&'static str], state: &str, start: Option<usize>, count: Option<usize>) -> Value {
        let names_on: BTreeSet<&'static str> = permissions.iter().copied().collect();
        let read = self.shell.context.update(|app| {
            CommandDispatcher::run_with_permissions(app, AGENT, names_on, |agent_app| {
                StateRegistry::read_part(agent_app, state, StatePart::new(start, count)).or_else(|| StateRegistry::read(agent_app, state))
            })
        });
        read.unwrap_or_default()
    }

    /// Returns every registered state with its value as an agent reads it while exactly `permissions` are on, but for the history of the clipboard when one of
    /// them is for that.
    pub(crate) fn states_for_an_agent(&self, permissions: &[&'static str]) -> Vec<(&'static str, Value)> {
        let all: Vec<&'static str> = self.shell.context.read(|app| StateRegistry::states(app).into_iter().map(|(id, _)| id).collect());
        let others = all.into_iter().filter(|id| !is_of_the_clipboard(id, permissions));
        others.map(|id| (id, self.part_for_an_agent(permissions, id, None, None))).collect()
    }

    /// Lets the debugger give the answers that it has held back, and waits until Rustide has read what the program writes after them, so that they have come.
    /// Returns whether that happens.
    pub(crate) fn answer_late(&self) -> bool {
        self.program.answer_late();
        self.program.write("stdout", "written after the late answer\n");
        let has_come = self.wait_until(|waiting| waiting.shell.state("output.text").to_string().contains("written after the late answer"));
        self.shell.settle();
        has_come
    }

    /// Returns how many requests the debugger has received so far.
    pub(crate) fn request_count(&self) -> usize {
        self.program.requests().len()
    }

    /// Returns the first and the count of each request so far for variables of the set with the number `set`.
    pub(crate) fn parts_asked(&self, set: u32) -> Vec<(u32, u32)> {
        let part = |request| {
            if let AdapterRequest::Variables { set: asked_for, first, count } = request { (asked_for.get() == set).then_some((first, count)) } else { None }
        };
        self.program.requests().into_iter().filter_map(part).collect()
    }

    /// Returns the text on the clipboard.
    pub(crate) fn clipboard(&self) -> String {
        self.shell.context.read_from_clipboard().and_then(|item| item.text()).unwrap_or_default()
    }

    /// Puts `text` on the clipboard, as the person does in another program.
    pub(crate) fn copy_elsewhere(&self, text: &str) {
        self.shell.context.write_to_clipboard(ClipboardItem::new_string(text.to_owned()));
    }

    /// Connects an agent.
    pub(crate) fn connect(&self) -> ChannelAutomationClient {
        let (client, answering) = self.shell.context.update(with_mcp_on(start_automation));
        answering.detach();
        client
    }

    /// Sends `request` through `client` and returns the answer, or `None` when none comes.
    pub(crate) fn ask(&self, client: &ChannelAutomationClient, request: AutomationRequest) -> Option<AutomationResponse> {
        let (sender, answer) = async_channel::bounded(1);
        let asking = client.clone();
        let _asker = thread::spawn(move || sender.send_blocking(asking.send(request).ok()).is_ok());
        self.wait_until(|_| !answer.is_empty());
        answer.try_recv().ok().flatten()
    }

    /// Gives the setting `setting` of the options page `page` the value `is_on`, as the user does: in the options window, with OK.
    ///
    /// # Errors
    ///
    /// Returns the step that did not work.
    pub(crate) fn switch(&self, page: &str, setting: &str, is_on: bool) -> Result<(), String> {
        let value = if is_on { "true" } else { "false" };
        let steps: [(&'static str, &[(&str, &str)]); 3] =
            [("tools.options", &[("page", page)]), ("options.set-value", &[("setting", setting), ("value", value)]), ("options.accept", &[])];
        for (id, pairs) in steps {
            let outcome = self.shell.run_as_a_person(id, pairs);
            if outcome != CommandOutcome::Completed {
                return Err(format!("{setting} with {id}: {outcome:?}"));
            }
            thread::park_timeout(Duration::from_millis(1));
        }
        Ok(())
    }
}

/// Reads the state `state` through the connection `client`, with at most `count` rows from the first on, or whole.
pub(crate) fn read_over(paused: &VariablesLimitsShell, client: &ChannelAutomationClient, state: &str, count: Option<usize>) -> Value {
    let answer = paused.ask(client, AutomationRequest::ReadState { state: state.to_owned(), start: count.map(|_| 0), count });
    if let Some(AutomationResponse::State { value, .. }) = answer { value } else { Value::Null }
}

/// Runs the command `id` with the arguments `pairs` through the connection `client`, and returns what it ended with.
pub(crate) fn run_over(paused: &VariablesLimitsShell, client: &ChannelAutomationClient, id: &str, pairs: &[(&str, &str)]) -> Option<RunOutcome> {
    let arguments: BTreeMap<String, String> = pairs.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect();
    let answer = paused.ask(client, AutomationRequest::RunCommand { command: id.to_owned(), arguments });
    if let Some(AutomationResponse::CommandRun { outcome }) = answer { Some(outcome) } else { None }
}

/// Returns a variable without members, as the protocol writes it.
pub(crate) fn plain(name: &str, value: &str, type_name: &str) -> Value {
    json!({"name": name, "value": value, "type": type_name, "evaluateName": name, "variablesReference": 0})
}

/// Returns a variable whose `count` members are the set with the number `set`, as the protocol writes it. Its value and its type are `type_name`.
pub(crate) fn with_members(name: &str, type_name: &str, set: u32, count: usize) -> Value {
    json!({"name": name, "value": format!("{{{type_name}}}"), "type": type_name, "evaluateName": name, "variablesReference": set, "namedVariables": count})
}

/// Returns the rows that `state` holds.
pub(crate) fn rows_in(state: &Value) -> Vec<Value> {
    state.get("rows").and_then(Value::as_array).cloned().unwrap_or_default()
}

/// Returns the text in the field `field` of `value`, or an empty one.
pub(crate) fn text_in<'value>(value: &'value Value, field: &str) -> &'value str {
    value.get(field).and_then(Value::as_str).unwrap_or_default()
}

/// Returns whether the field `field` of `value` is true.
pub(crate) fn is_true(value: &Value, field: &str) -> bool {
    value.get(field) == Some(&Value::Bool(true))
}
