//! The [`BarMessage`] and [`BarAction`] types.

use rustide_commands::{CommandArguments, CommandId};
use serde_json::{Value, json};

use crate::{FailureReason, GitMessage, OperationOutcome, operation_kind::OperationKind};

/// A link in the message bar that runs a command, such as "Stage the Rename" (GITCHANGES-066).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BarAction {
    /// The text of the link.
    pub(crate) label: &'static str,
    /// The command it runs.
    pub(crate) command: CommandId,
    /// What the command is run with.
    pub(crate) arguments: CommandArguments,
}

impl BarAction {
    /// Returns the action as automation shows it.
    fn to_json(&self) -> Value {
        let arguments: serde_json::Map<String, Value> =
            self.arguments.names().filter_map(|name| self.arguments.get(name).map(|value| (name.to_owned(), Value::String(value.to_owned())))).collect();
        json!({
            "label": self.label,
            "command": self.command.as_str(),
            "arguments": arguments,
        })
    }
}

/// What the message bar of the Git Changes window says about the last operation (GITBASE-034).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BarMessage {
    /// Whether it is about something that did not work.
    is_warning: bool,
    /// The text, in our own words and, after a failure, with the line that names Git's reason.
    text: String,
    /// Everything that Git and the user's hooks wrote.
    details: Option<GitMessage>,
    /// The link that the message offers, if any.
    action: Option<BarAction>,
}

impl BarMessage {
    /// Creates a message that is about no failure.
    pub(crate) fn information(text: impl Into<String>) -> Self {
        Self { is_warning: false, text: text.into(), details: None, action: None }
    }

    /// Creates a message that is about no failure and offers the link `action`.
    pub(crate) fn information_with_action(text: impl Into<String>, action: BarAction) -> Self {
        Self { is_warning: false, text: text.into(), details: None, action: Some(action) }
    }

    /// Creates a message about something that did not work, which `problem` says in a sentence.
    pub(crate) fn warning(text: impl Into<String>) -> Self {
        Self { is_warning: true, text: text.into(), details: None, action: None }
    }

    /// Creates the message that an operation of `kind` did not work because of `problem`, which is a sentence.
    pub(crate) fn failure(kind: OperationKind, problem: &str) -> Self {
        Self { is_warning: true, text: format!("{}. {problem}", kind.failure()), details: None, action: None }
    }

    /// Returns the message for an operation of `kind` that ended with `outcome`, which is `None` when nobody knows how it ended. Most that succeed have none.
    /// `leaves_changes` says whether the commit finished a merge and left changes out of it (GITCONFLICT-026).
    pub(crate) fn for_outcome(kind: OperationKind, outcome: Option<&OperationOutcome>, leaves_changes: bool) -> Option<Self> {
        match outcome {
            Some(OperationOutcome::Succeeded { commit }) => (kind == OperationKind::Commit).then(|| {
                let created = commit.as_ref().map_or_else(|| "The commit was created.".to_owned(), |id| format!("Commit {id} was created."));
                let rest = if leaves_changes { " Some changes were not staged and are not part of it." } else { "" };
                Self::information(created + rest)
            }),
            Some(OperationOutcome::Cancelled) => {
                Some(Self::information(if kind == OperationKind::Commit { "The commit was cancelled." } else { "The operation was cancelled." }))
            }
            Some(OperationOutcome::Failed { reason, message }) => {
                let cause = if matches!(kind, OperationKind::ApplyStash | OperationKind::PopStash) {
                    stash_refusal_cause(message)
                } else {
                    message.reason().to_owned()
                };
                let cause = cause.as_str();
                let failure = kind.failure();
                let text = match reason {
                    FailureReason::Conflicts => conflict_text(kind),
                    FailureReason::Other => format!("{failure}. {cause}"),
                    FailureReason::UnknownAuthor => {
                        format!("{failure}, because Git does not know the name and e-mail address for your commits. {cause}")
                    }
                    FailureReason::Locked => {
                        let named_cause = if cause.is_empty() { String::new() } else { format!(" {cause}") };
                        format!(
                            "{failure}, because another program is using the repository.{named_cause} The lock file it names may be removed when no Git is running."
                        )
                    }
                    FailureReason::ChangesInTheWay { files } => {
                        let named_cause = if cause.is_empty() { String::new() } else { format!(" {cause}") };
                        format!("{failure}. Commit or undo the changes to these files first: {}.{named_cause}", files.join(", "))
                    }
                };
                Some(Self { is_warning: true, text: text.trim_end().to_owned(), details: Some(message.clone()), action: None })
            }
            None => Some(Self::failure(kind, "Nobody knows how it ended, because Git could not be followed.")),
        }
    }

    /// Returns the text.
    pub(crate) fn text(&self) -> &str {
        &self.text
    }

    /// Returns everything that Git and the user's hooks wrote, when the message is about a failure (GITBASE-035).
    pub(crate) const fn details(&self) -> Option<&GitMessage> {
        self.details.as_ref()
    }

    /// Returns the link that the message offers, if any.
    pub(crate) const fn action(&self) -> Option<&BarAction> {
        self.action.as_ref()
    }

    /// Returns whether the message is about something that did not work, so that it stays when the next operation starts.
    pub(crate) const fn is_warning(&self) -> bool {
        self.is_warning
    }

    /// Returns the message as automation shows it.
    pub(crate) fn to_json(&self) -> Value {
        let mut value = json!({
            "kind": if self.is_warning { "warning" } else { "information" },
            "text": self.text,
            "details": self.details.as_ref().map(GitMessage::as_str),
            "isShortened": self.details.as_ref().is_some_and(GitMessage::is_shortened),
        });
        if let Some(action) = &self.action
            && let Value::Object(fields) = &mut value
        {
            fields.insert("action".to_owned(), action.to_json());
        }
        value
    }
}

/// Returns the first line of what Git said when it refused a stash command, with the files it names after a line about files that would be overwritten
/// (GITSTASH-023).
fn stash_refusal_cause(message: &GitMessage) -> String {
    let mut lines = message.as_str().lines();
    if let Some(header) = lines.find(|line| line.contains("would be overwritten")) {
        let files: Vec<&str> =
            lines.take_while(|line| line.starts_with('\t') || line.starts_with("  ")).map(str::trim).filter(|file| !file.is_empty()).collect();
        if !files.is_empty() {
            return format!("{header} {}", files.join(", "));
        }
    }
    message.reason().to_owned()
}

/// Returns what the message bar says when an operation of `kind` stopped with conflicts (GITCONFLICT-002, GITSTASH-022, GITCONFLICT-031).
fn conflict_text(kind: OperationKind) -> String {
    let text = match kind {
        OperationKind::PopStash => {
            "The stash was kept because its changes conflict with files in your working folder. Resolve the conflicts in Unmerged Changes."
        }
        OperationKind::ApplyStash => "The changes of the stash conflict with files in your working folder. Resolve the conflicts in Unmerged Changes.",
        OperationKind::Stash | OperationKind::DropStash | OperationKind::DropAllStashes | OperationKind::RestoreStash | OperationKind::Checkout => {
            "Changes conflict with files in your working folder. Resolve the conflicts in Unmerged Changes."
        }
        OperationKind::SwitchWithStash => "The changes were not applied and stay in the stash. Resolve the conflicts in Unmerged Changes.",
        OperationKind::Merge => "The merge stopped with conflicts. Resolve them in Unmerged Changes, then commit the merge.",
        OperationKind::Rebase => "The rebase stopped with conflicts. Resolve them in Unmerged Changes, then continue the rebase.",
        OperationKind::Stage
        | OperationKind::Unstage
        | OperationKind::Commit
        | OperationKind::SetIdentity
        | OperationKind::UndoChanges
        | OperationKind::Ignore
        | OperationKind::DeleteFile
        | OperationKind::NewBranch
        | OperationKind::RenameBranch
        | OperationKind::DeleteBranch
        | OperationKind::RestoreBranch => "The operation stopped with conflicts. Resolve them in Unmerged Changes.",
    };
    text.to_owned()
}

#[cfg(test)]
#[path = "../tests/unit/bar_message.rs"]
mod tests;
