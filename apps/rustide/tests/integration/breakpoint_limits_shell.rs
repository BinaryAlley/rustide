//! [`BreakpointLimitsShell`]: the workbench of [`DebugLimitsShell`] with breakpoints that run code of the program or belong to a group, for the tests of what an
//! agent may do with them.

use std::{fs, ops::Deref};

use rustide_automation::RunOutcome;
use rustide_commands::{CommandOrigin, CommandOutcome};
use rustide_debug_adapter::fixtures::FakeDebuggedProgram;
use rustide_user_interface::RUN_PROGRAMS;
use serde_json::{Value, json};

use crate::{
    debug_limits_shell::{AGENT, BREAKPOINTS, DebugLimitsShell},
    edit_shell::{told_by, wait_for_the_end_of_the_language_host},
    mcp_shell::refused_for,
};

/// The file in the solution's folder, whose lines 5, 6 and 7 are statements.
pub(crate) const PIER: &str = "work/Pier.cs";

/// The file outside the folders of an agent, whose line 937 is a statement.
pub(crate) const ZEBRA: &str = "elsewhere/Zebra.cs";

/// A file outside the folders of an agent that does not exist.
pub(crate) const OKAPI: &str = "elsewhere/Okapi.cs";

/// The state of the Breakpoints window.
pub(crate) const WINDOW: &str = "breakpoints.window";

/// Sets or clears the conditions of a breakpoint.
pub(crate) const CONDITIONS: &str = "debug.set-breakpoint-conditions";

/// Sets or clears the message of a breakpoint.
pub(crate) const ACTION: &str = "debug.set-breakpoint-action";

/// Says whether a breakpoint is switched off once hit.
pub(crate) const ONCE_HIT: &str = "debug.set-breakpoint-once-hit";

/// Says which breakpoint has to be hit before.
pub(crate) const DEPENDENCY: &str = "debug.set-breakpoint-dependency";

/// The word that is in every expression and message here, and in nothing else.
pub(crate) const SECRET: &str = "walrus";

/// A command that gives a breakpoint a setting, with its arguments besides the place.
pub(crate) type BreakpointSetting = (&'static str, &'static [(&'static str, &'static str)]);

/// An expression that has to be true.
pub(crate) const EXPRESSION: BreakpointSetting = (CONDITIONS, &[("expression", "walrusCount == 3")]);

/// A message after which the program goes on.
pub(crate) const MESSAGE: BreakpointSetting = (ACTION, &[("message", "a walrus {walrusCount}")]);

/// Every kind of setting that runs code of the program (BREAKPOINT-088).
pub(crate) const RUNS_CODE: [BreakpointSetting; 5] = [
    EXPRESSION,
    (CONDITIONS, &[("expression", "walrusCount"), ("when", "hasChanged"), ("hits", "atLeast"), ("count", "2")]),
    MESSAGE,
    (ACTION, &[("message", "a walrus"), ("continue", "false")]),
    (ACTION, &[("message", "a walrus in $FUNCTION")]),
];

/// The settings that run none.
pub(crate) const RUNS_NOTHING: [BreakpointSetting; 2] = [(CONDITIONS, &[("hits", "multiple"), ("count", "3")]), (ONCE_HIT, &[("on", "true")])];

/// The workbench of [`DebugLimitsShell`], with what a person does to breakpoints in it. Places are named as [`DebugLimitsShell::path`] takes them.
pub(crate) struct BreakpointLimitsShell {
    /// The workbench.
    limits: DebugLimitsShell,
}

impl BreakpointLimitsShell {
    /// Creates the workbench, without a breakpoint.
    ///
    /// # Errors
    ///
    /// Returns what could not be set up.
    pub(crate) fn new() -> Result<Self, String> {
        let limits = DebugLimitsShell::new()?;
        // Otherwise the status bar can say at any time that the language host has stopped.
        wait_for_the_end_of_the_language_host(&limits.context, &limits.path("work"))?;
        limits.settle();
        Ok(Self { limits })
    }

    /// Creates the workbench with a program that is paused, as [`DebugLimitsShell::paused_at`] does.
    ///
    /// # Errors
    ///
    /// Returns what could not be set up or did not happen.
    pub(crate) fn paused_at(place: &str, line: u64, reason: &str) -> Result<(Self, FakeDebuggedProgram), String> {
        let (limits, program) = DebugLimitsShell::paused_at(place, line, reason)?;
        Ok((Self { limits }, program))
    }

    /// Runs the command `id` with `pairs` as a person does.
    ///
    /// # Errors
    ///
    /// Returns what the command said when it did not do what it does.
    pub(crate) fn prepare(&self, id: &'static str, pairs: &[(&str, &str)]) -> Result<(), String> {
        let outcome = self.run_as_a_person(id, pairs);
        if outcome == CommandOutcome::Completed { Ok(()) } else { Err(format!("a person runs {id}: {}", told_by(&outcome))) }
    }

    /// Runs the command `id` for the line `line` of the file at `place` as a person does, with the arguments `pairs` besides.
    ///
    /// # Errors
    ///
    /// Returns what the command said when it did not do what it does.
    pub(crate) fn prepare_at(&self, id: &'static str, place: &str, line: u64, pairs: &[(&str, &str)]) -> Result<(), String> {
        let (file, line_text) = (self.argument(place), line.to_string());
        let mut all = vec![("file", file.as_str()), ("line", line_text.as_str())];
        all.extend_from_slice(pairs);
        self.prepare(id, &all)
    }

    /// Sets a breakpoint at the line `line` of the file at `place` as a person does, gives it `settings`, and waits until it is there.
    ///
    /// # Errors
    ///
    /// Returns what did not work.
    pub(crate) fn put(&self, place: &str, line: u64, settings: &[BreakpointSetting]) -> Result<(), String> {
        self.prepare_at("debug.set-breakpoint", place, line, &[])?;
        if !self.wait_until(|_| self.entry(place, line).is_object()) {
            return Err(format!("there is no breakpoint at {place}, line {line}: {}", self.state(BREAKPOINTS)));
        }
        settings.iter().try_for_each(|(id, pairs)| self.prepare_at(id, place, line, pairs))
    }

    /// Sets a breakpoint as [`Self::put`] does and switches it off.
    ///
    /// # Errors
    ///
    /// Returns what did not work.
    pub(crate) fn put_switched_off(&self, place: &str, line: u64, settings: &[BreakpointSetting]) -> Result<(), String> {
        self.put(place, line, settings)?;
        self.prepare_at("debug.disable-breakpoint", place, line, &[])
    }

    /// Lets the breakpoint at the line `line` of the file at `place` wait for the one at the line `awaited_line` of the file at `awaited_place`.
    ///
    /// # Errors
    ///
    /// Returns what the command said when it did not do what it does.
    pub(crate) fn let_wait(&self, (place, line): (&str, u64), (awaited_place, awaited_line): (&str, u64)) -> Result<(), String> {
        let (awaited_file, awaited_line_text) = (self.argument(awaited_place), awaited_line.to_string());
        self.prepare_at(DEPENDENCY, place, line, &[("awaitedFile", &awaited_file), ("awaitedLine", &awaited_line_text)])
    }

    /// Puts the breakpoint at the line `line` of the file at `place` into the group `name`, which is made when there is none.
    ///
    /// # Errors
    ///
    /// Returns what did not work.
    pub(crate) fn put_into_group(&self, place: &str, line: u64, name: &str) -> Result<(), String> {
        self.prepare_at("debug.add-to-new-breakpoint-group", place, line, &[])?;
        self.prepare("breakpoints.set-dialog-text", &[("text", name)])?;
        self.prepare("breakpoints.confirm-dialog", &[])?;
        let is_in_the_group = self.entry(place, line).get("group") == Some(&json!(name));
        if is_in_the_group { Ok(()) } else { Err(format!("the breakpoint is not in the group: {}", self.state(BREAKPOINTS))) }
    }

    /// Writes `text` into the file at `place`, creating its folders.
    ///
    /// # Errors
    ///
    /// Returns why it could not be written.
    pub(crate) fn write(&self, place: &str, text: &[u8]) -> Result<(), String> {
        let path = self.path(place);
        fs::create_dir_all(path.parent().unwrap_or(&path)).and_then(|()| fs::write(&path, text)).map_err(|error| error.to_string())
    }

    /// Runs the command `id` for the line `line` of the file at `place` as an agent while exactly `permissions` are on, with the arguments `pairs` besides.
    pub(crate) fn run_at_as_an_agent(
        &self,
        permissions: &[&'static str],
        id: &'static str,
        (place, line): (&str, u64),
        pairs: &[(&str, &str)],
    ) -> CommandOutcome {
        let (file, line_text) = (self.argument(place), line.to_string());
        let mut all = vec![("file", file.as_str()), ("line", line_text.as_str())];
        all.extend_from_slice(pairs);
        self.run_as_an_agent(permissions, id, &all)
    }

    /// Returns the name of every permission but Run Programs.
    pub(crate) fn every_other_permission(&self) -> Vec<&'static str> {
        self.every_permission().into_iter().filter(|name| *name != RUN_PROGRAMS.name).collect()
    }

    /// Returns what the person's window has of the breakpoint at the line `line` of the file at `place`, or null when there is none.
    pub(crate) fn entry(&self, place: &str, line: u64) -> Value {
        self.entry_for(CommandOrigin::User, place, line)
    }

    /// Returns what `origin` reads of the breakpoint at the line `line` of the file at `place`, or null when it reads of none.
    pub(crate) fn entry_for(&self, origin: CommandOrigin, place: &str, line: u64) -> Value {
        let name = place.rsplit('/').next().unwrap_or(place);
        let state = self.state_for(origin, BREAKPOINTS);
        let entries = state.get("breakpoints").and_then(Value::as_array).cloned().unwrap_or_default();
        let is_there =
            |entry: &Value| entry.get("file").and_then(Value::as_str).is_some_and(|file| file.ends_with(name)) && entry.get("line") == Some(&json!(line));
        entries.into_iter().find(is_there).unwrap_or_default()
    }

    /// Returns whether the breakpoint at the line `line` of the file at `place` is on, or `None` when there is none.
    pub(crate) fn is_on(&self, place: &str, line: u64) -> Option<bool> {
        self.entry(place, line).get("isEnabled").and_then(Value::as_bool)
    }

    /// Returns all that an agent is told after a command of its own with the outcome `outcome`: the outcome, its message and the text of the status bar. The
    /// folder of the test, which is another one each time, is left out.
    pub(crate) fn said(&self, outcome: &CommandOutcome) -> String {
        let status_bar = self.state_for(AGENT, "shell.status-bar");
        let status = status_bar.get("text").and_then(Value::as_str).unwrap_or_default();
        format!("{}, status bar: {status}", told_by(outcome)).replace(&*self.path("").to_string_lossy(), "")
    }

    /// Returns what a refused command must leave as it is, with the Breakpoints window.
    pub(crate) fn kept(&self) -> (Vec<Value>, Vec<&'static str>) {
        let (mut states, permissions) = self.left_alone();
        states.push(self.state(WINDOW));
        (states, permissions)
    }
}

impl Deref for BreakpointLimitsShell {
    type Target = DebugLimitsShell;

    fn deref(&self) -> &Self::Target {
        &self.limits
    }
}

/// Returns the outcome of a command that needs Run Programs, which is off (MCPOPTIONS-043).
pub(crate) fn needs_run_programs() -> CommandOutcome {
    let RunOutcome::Failed { message } = refused_for(RUN_PROGRAMS.name) else { return CommandOutcome::Unknown };
    CommandOutcome::Failed { message }
}
