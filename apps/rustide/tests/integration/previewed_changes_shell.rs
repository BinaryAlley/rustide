//! What the tests for the limits of agents in the dialog Preview Changes do with an [`ActionShell`] (specs/editor/quick-actions.md: QUICKACT-011).

use std::{fs, io, path::Path};

use rustide_automation::RunOutcome;
use rustide_commands::CommandOutcome;
use rustide_language::ChangedFile;
use rustide_testkit::link_folder;
use rustide_user_interface::AgentConnections;
use serde_json::{Value, json};

use crate::{
    mcp_shell::{Agent, ENABLED},
    quick_action_shell::{ActionShell, OPERATIONS, operation_in},
};

/// The command that opens the dialog.
pub(crate) const PREVIEW: &str = "edit.preview-quick-action-changes";

/// The command that selects a row.
pub(crate) const SELECT: &str = "edit.select-previewed-change";

/// The command that folds or unfolds a row.
pub(crate) const TOGGLE: &str = "edit.toggle-previewed-change";

/// The command of the button Apply.
pub(crate) const APPLY: &str = "edit.apply-previewed-changes";

/// The command of the button Cancel.
pub(crate) const CANCEL: &str = "edit.cancel-previewed-changes";

/// The state with the content of the dialog.
pub(crate) const STATE: &str = "editor.previewed-changes";

/// What an agent is told that asks for the dialog when one of the files is closed to it, whatever is at that path (QUICKACT-011, "An agent and a closed file").
pub(crate) const REFUSAL: &str = "The action changes a file that you may not use.";

/// How agents lose what they were allowed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum End {
    /// A person switches MCP off.
    SwitchedOff,
    /// The connection of the agent ends.
    Disconnected,
}

/// Works with the dialog Preview Changes, as a person or as the agent.
pub(crate) trait PreviewedChanges {
    /// Runs `id` as the agent, and lets everything happen that comes of it.
    fn run_by_agent(&self, id: &str, arguments: &[(&str, &str)]) -> Option<RunOutcome>;

    /// Asks for the dialog for the first action of `Cart.cs`, as the agent or as a person. The answer is what an agent gets, and `None` for a person.
    fn ask_for_dialog(&self, is_by_the_agent: bool) -> Option<RunOutcome>;

    /// Opens the dialog for the first action of `Cart.cs`, which also changes `others`, as the agent or as a person.
    ///
    /// # Errors
    ///
    /// Returns that it has not opened.
    fn open_dialog(&self, is_by_the_agent: bool, others: Vec<ChangedFile>) -> Result<(), String>;

    /// Opens the dialog as [`Self::open_dialog`] does, as `agent`.
    ///
    /// # Errors
    ///
    /// Returns that it has not opened.
    fn open_dialog_as(&self, agent: &Agent, others: Vec<ChangedFile>) -> Result<(), String>;

    /// Returns the state of the dialog as a person reads it.
    fn dialog(&self) -> Value;

    /// Lets the agent lose what it was allowed, in the way `end`, and returns whether it has.
    fn end(&self, end: End) -> bool;

    /// Returns how what `outcome` started has ended, as a person reads it, which also works when no agent is answered any more.
    fn ending_for_a_person(&self, outcome: Option<&RunOutcome>) -> Value;
}

impl PreviewedChanges for ActionShell {
    fn run_by_agent(&self, id: &str, arguments: &[(&str, &str)]) -> Option<RunOutcome> {
        let outcome = self.shell.run_as(&self.agent, id, arguments);
        self.shell.settle();
        outcome
    }

    fn ask_for_dialog(&self, is_by_the_agent: bool) -> Option<RunOutcome> {
        let (path, list) = (self.cart().to_string_lossy().into_owned(), self.list_of(&self.cart()));
        let arguments = [("path", path.as_str()), ("list", list.as_str()), ("action", "1")];
        if is_by_the_agent {
            return self.run_by_agent(PREVIEW, &arguments);
        }
        self.shell.run(PREVIEW, &arguments);
        self.shell.settle();
        None
    }

    fn open_dialog(&self, is_by_the_agent: bool, others: Vec<ChangedFile>) -> Result<(), String> {
        let call = self.calls();
        let outcome = self.ask_for_dialog(is_by_the_agent);
        self.answer(call, [self.cart_change(call)].into_iter().chain(others).collect());
        if self.dialog().get("rowCount").is_some() { Ok(()) } else { Err(format!("no dialog: {outcome:?}, {}", self.shell.state("shell.status-bar"))) }
    }

    fn open_dialog_as(&self, agent: &Agent, others: Vec<ChangedFile>) -> Result<(), String> {
        let call = self.calls();
        let (path, list) = (self.cart().to_string_lossy().into_owned(), self.list_of(&self.cart()));
        let outcome = self.shell.run_as(agent, PREVIEW, &[("path", &path), ("list", &list), ("action", "1")]);
        self.shell.settle();
        self.answer(call, [self.cart_change(call)].into_iter().chain(others).collect());
        if self.dialog().get("rowCount").is_some() { Ok(()) } else { Err(format!("no dialog: {outcome:?}, {}", self.shell.state(OPERATIONS))) }
    }

    fn dialog(&self) -> Value {
        self.shell.state(STATE)
    }

    fn end(&self, end: End) -> bool {
        match end {
            End::SwitchedOff => self.shell.home.edit(&json!({ ENABLED: false })).is_ok() && self.shell.wait_until(|own| own.icon().is_null()),
            End::Disconnected => {
                self.shell.context.update(AgentConnections::end_all);
                self.shell.wait_until(|own| own.connection_count() == Some(0))
            }
        }
    }

    fn ending_for_a_person(&self, outcome: Option<&RunOutcome>) -> Value {
        match outcome {
            Some(RunOutcome::Started { operation }) => operation_in(&self.shell.state(OPERATIONS), *operation),
            _ => self.ending(outcome),
        }
    }
}

/// Lets `link` lead to `target`, wherever it led before.
///
/// # Errors
///
/// Returns why the link could not be changed.
pub(crate) fn lead(link: &Path, target: &Path) -> io::Result<()> {
    if fs::symlink_metadata(link).is_ok() {
        fs::remove_dir(link).or_else(|_| fs::remove_file(link))?;
    }
    link_folder(target, link)
}

/// Returns whether `outcome` says that a command was refused, and why.
pub(crate) fn is_refused(outcome: Option<&RunOutcome>) -> bool {
    matches!(outcome, Some(RunOutcome::Failed { message }) if !message.is_empty())
}

/// Returns whether a person's command was refused, and why.
pub(crate) fn is_refused_to_a_person(outcome: &CommandOutcome) -> bool {
    matches!(outcome, CommandOutcome::Failed { message } if !message.is_empty())
}
