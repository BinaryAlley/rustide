//! The [`BarMessage`] and [`BarAction`] types.

use rustide_commands::{CommandArguments, CommandId};
use serde_json::{Value, json};

use crate::{FailureReason, GitMessage, OperationOutcome, OperationReport, changes_model::shown_in_lines, operation_kind::OperationKind};

/// The sentence that the message bar adds when no credential helper or SSH key could answer (GITBASE-041, GITBASE-042).
const CREDENTIAL_HELP: &str = "Set up a credential helper for this server, or an SSH key that the ssh-agent knows.";

/// What in Git's output shows that it needed credentials that no helper or key could give (GITBASE-041, GITBASE-042).
const CREDENTIAL_HINTS: [&str; 14] = [
    "could not read username",
    "could not read password",
    "terminal prompts disabled",
    "authentication failed",
    "permission denied (publickey",
    "host key verification failed",
    "remote host identification has changed",
    "the authenticity of host",
    "http basic: access denied",
    "support for password authentication was removed",
    "returned error: 401",
    "returned error: 403",
    "invalid username or password",
    "access denied",
];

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
    /// Whether Rustide takes the message away once no file is in conflict any more (GITCONFLICT-002).
    clears_when_conflicts_are_gone: bool,
    /// The short id of the commit that a message about a new commit names, which is shown as a link (GITCHANGES-037, GITCHANGES-071).
    commit_link: Option<String>,
}

impl BarMessage {
    /// Creates a message that is about no failure.
    pub(crate) fn information(text: impl Into<String>) -> Self {
        Self { is_warning: false, text: text.into(), details: None, action: None, clears_when_conflicts_are_gone: false, commit_link: None }
    }

    /// Creates a message that is about no failure and offers the link `action`.
    pub(crate) fn information_with_action(text: impl Into<String>, action: BarAction) -> Self {
        Self { is_warning: false, text: text.into(), details: None, action: Some(action), clears_when_conflicts_are_gone: false, commit_link: None }
    }

    /// Creates a message about something that did not work, which `problem` says in a sentence.
    pub(crate) fn warning(text: impl Into<String>) -> Self {
        Self { is_warning: true, text: text.into(), details: None, action: None, clears_when_conflicts_are_gone: false, commit_link: None }
    }

    /// Returns the message offering the link `action`, which the user can click.
    pub(crate) fn with_action(mut self, action: BarAction) -> Self {
        self.action = Some(action);
        self
    }

    /// Returns the message with `commit` as the short id that it shows as a link to the commit.
    pub(crate) fn with_commit_link(mut self, commit: Option<String>) -> Self {
        self.commit_link = commit;
        self
    }

    /// Returns the short id of the commit that the message names as a link, if it names one (GITCHANGES-037).
    pub(crate) fn commit_link(&self) -> Option<&str> {
        self.commit_link.as_deref()
    }

    /// Creates the message that an operation of `kind` did not work because of `problem`, which is a sentence.
    pub(crate) fn failure(kind: OperationKind, problem: &str) -> Self {
        Self {
            is_warning: true,
            text: format!("{}. {problem}", kind.failure()),
            details: None,
            action: None,
            clears_when_conflicts_are_gone: false,
            commit_link: None,
        }
    }

    /// Returns the message for an operation of `kind` that stopped with conflicts, which `conflicts` files are (GITREMOTE-034, GITCONFLICT-002).
    pub(crate) fn stopped(kind: OperationKind, conflicts: usize) -> Self {
        let files = if conflicts == 1 { "1 file has conflicts".to_owned() } else { format!("{conflicts} files have conflicts") };
        let text = match kind {
            OperationKind::Pull => format!("Pull stopped: {files}."),
            OperationKind::Sync => format!("Pull stopped: {files}. Nothing was pushed."),
            OperationKind::CommitAndSync => format!("The commit was created, but the pull stopped: {files}. Nothing was pushed."),
            OperationKind::ContinueOperation
            | OperationKind::SkipCommit
            | OperationKind::Stage
            | OperationKind::Unstage
            | OperationKind::Commit
            | OperationKind::SetIdentity
            | OperationKind::UndoChanges
            | OperationKind::Ignore
            | OperationKind::DeleteFile
            | OperationKind::Fetch
            | OperationKind::Push
            | OperationKind::PushTags
            | OperationKind::ForcePush
            | OperationKind::CommitAndPush
            | OperationKind::AbortOperation
            | OperationKind::ResolveConflict
            | OperationKind::AcceptMerge
            | OperationKind::AddRemote
            | OperationKind::EditRemote
            | OperationKind::RemoveRemote
            | OperationKind::DeleteRemoteBranch
            | OperationKind::Stash
            | OperationKind::ApplyStash
            | OperationKind::PopStash
            | OperationKind::DropStash
            | OperationKind::DropAllStashes
            | OperationKind::RestoreStash
            | OperationKind::Merge
            | OperationKind::Rebase
            | OperationKind::SwitchWithStash
            | OperationKind::Checkout
            | OperationKind::NewBranch
            | OperationKind::RenameBranch
            | OperationKind::DeleteBranch
            | OperationKind::RestoreBranch
            | OperationKind::CheckoutCommit
            | OperationKind::RevertCommit
            | OperationKind::ResetBranch
            | OperationKind::CherryPick
            | OperationKind::Squash
            | OperationKind::NewTag
            | OperationKind::DeleteTag
            | OperationKind::PushTag
            | OperationKind::UnsetUpstream
            | OperationKind::AmendMessage
            | OperationKind::UndoBranchChange => format!("The operation stopped: {files}."),
        };
        Self { is_warning: true, text, details: None, action: None, clears_when_conflicts_are_gone: true, commit_link: None }
    }

    /// Returns the message for an operation of `kind` that ended with `outcome`, which is `None` when nobody knows how it ended. Most that succeed have none.
    /// `leaves_changes` says whether the commit finished a merge and left changes out of it (GITCONFLICT-026).
    #[expect(clippy::too_many_lines, reason = "every ending of every operation becomes its message in one place, which reads best in order")]
    pub(crate) fn for_outcome(kind: OperationKind, outcome: Option<&OperationOutcome>, leaves_changes: bool) -> Option<Self> {
        match outcome {
            Some(OperationOutcome::Succeeded { commit }) => match kind {
                OperationKind::Commit => {
                    let created = commit.as_ref().map_or_else(|| "The commit was created.".to_owned(), |id| format!("Commit {id} was created."));
                    let rest = if leaves_changes { " Some changes were not staged and are not part of it." } else { "" };
                    Some(Self::information(created + rest).with_commit_link(commit.clone()))
                }
                OperationKind::RevertCommit | OperationKind::CherryPick | OperationKind::Squash => {
                    let created = commit.as_ref().map_or_else(|| "The commit was created.".to_owned(), |id| format!("Commit {id} was created."));
                    Some(Self::information(created).with_commit_link(commit.clone()))
                }
                OperationKind::ResetBranch => {
                    Some(Self::information(commit.as_ref().map_or_else(|| "The branch was reset.".to_owned(), |id| format!("The branch was reset to {id}."))))
                }
                OperationKind::UndoBranchChange => Some(Self::information(
                    commit.as_ref().map_or_else(|| "The branch was moved back.".to_owned(), |id| format!("The branch was moved back to {id}.")),
                )),
                OperationKind::AmendMessage => Some(
                    Self::information(commit.as_ref().map_or_else(|| "The commit was amended.".to_owned(), |id| format!("Commit {id} was amended.")))
                        .with_commit_link(commit.clone()),
                ),
                OperationKind::Stage
                | OperationKind::Unstage
                | OperationKind::SetIdentity
                | OperationKind::UndoChanges
                | OperationKind::Ignore
                | OperationKind::DeleteFile
                | OperationKind::CheckoutCommit
                | OperationKind::NewTag
                | OperationKind::DeleteTag
                | OperationKind::PushTag
                | OperationKind::UnsetUpstream
                | OperationKind::Stash
                | OperationKind::ApplyStash
                | OperationKind::PopStash
                | OperationKind::DropStash
                | OperationKind::DropAllStashes
                | OperationKind::RestoreStash
                | OperationKind::Merge
                | OperationKind::Rebase
                | OperationKind::SwitchWithStash
                | OperationKind::Checkout
                | OperationKind::NewBranch
                | OperationKind::RenameBranch
                | OperationKind::DeleteBranch
                | OperationKind::RestoreBranch
                | OperationKind::Fetch
                | OperationKind::Pull
                | OperationKind::Push
                | OperationKind::PushTags
                | OperationKind::ForcePush
                | OperationKind::Sync
                | OperationKind::CommitAndPush
                | OperationKind::CommitAndSync
                | OperationKind::AbortOperation
                | OperationKind::ContinueOperation
                | OperationKind::SkipCommit
                | OperationKind::ResolveConflict
                | OperationKind::AcceptMerge
                | OperationKind::AddRemote
                | OperationKind::EditRemote
                | OperationKind::RemoveRemote
                | OperationKind::DeleteRemoteBranch => None,
            },
            Some(OperationOutcome::Reported { report }) => Some(Self::information(report_text(report))),
            Some(OperationOutcome::Stopped) => None,
            Some(OperationOutcome::Cancelled) => Some(if kind == OperationKind::Commit {
                Self::information("The commit was cancelled.")
            } else {
                Self::information(format!("{} was cancelled.", kind.activity()))
            }),
            Some(OperationOutcome::Failed { reason, message }) => {
                let text = failure_text(kind, reason, message);
                let clears_when_conflicts_are_gone = matches!(reason, FailureReason::Conflicts);
                Some(Self { is_warning: true, text, details: Some(message.clone()), action: None, clears_when_conflicts_are_gone, commit_link: None })
            }
            None => Some(Self::failure(kind, "Nobody knows how it ended, because Git could not be followed.")),
        }
    }

    /// Returns the text.
    pub(crate) fn text(&self) -> &str {
        &self.text
    }

    /// Returns the text as the bar draws it, in which no name from the repository changes how it is written (GITBASE-090).
    pub(crate) fn shown_text(&self) -> String {
        shown_in_lines(&self.text)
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

    /// Returns whether Rustide takes the message away once no file is in conflict any more (GITCONFLICT-002).
    pub(crate) const fn clears_when_conflicts_are_gone(&self) -> bool {
        self.clears_when_conflicts_are_gone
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
        | OperationKind::RestoreBranch
        | OperationKind::Fetch
        | OperationKind::Pull
        | OperationKind::Push
        | OperationKind::PushTags
        | OperationKind::Sync
        | OperationKind::ForcePush
        | OperationKind::CommitAndPush
        | OperationKind::CommitAndSync
        | OperationKind::AbortOperation
        | OperationKind::ContinueOperation
        | OperationKind::SkipCommit
        | OperationKind::ResolveConflict
        | OperationKind::AcceptMerge
        | OperationKind::AddRemote
        | OperationKind::EditRemote
        | OperationKind::RemoveRemote
        | OperationKind::DeleteRemoteBranch
        | OperationKind::CheckoutCommit
        | OperationKind::RevertCommit
        | OperationKind::ResetBranch
        | OperationKind::CherryPick
        | OperationKind::Squash
        | OperationKind::NewTag
        | OperationKind::DeleteTag
        | OperationKind::PushTag
        | OperationKind::UnsetUpstream
        | OperationKind::AmendMessage
        | OperationKind::UndoBranchChange => "The operation stopped with conflicts. Resolve them in Unmerged Changes.",
    };
    text.to_owned()
}

/// Returns the sentence that the message bar says about an operation of `kind` that failed with `reason` and `message`: why, and what to do.
#[expect(clippy::too_many_lines, reason = "the sentence of every failure and every operation is written in one place, which reads best in order")]
fn failure_text(kind: OperationKind, reason: &FailureReason, message: &GitMessage) -> String {
    let refusal = matches!(kind, OperationKind::ApplyStash | OperationKind::PopStash).then(|| stash_refusal_cause(message));
    let cause = refusal.as_deref().unwrap_or_else(|| message.reason());
    let failure = kind.failure();
    let text = match reason {
        FailureReason::Conflicts => conflict_text(kind),
        FailureReason::Other => format!("{failure}. {cause}"),
        FailureReason::UnknownAuthor => format!("{failure}, because Git does not know the name and e-mail address for your commits. {cause}"),
        FailureReason::Locked => {
            let named_cause = if cause.is_empty() { String::new() } else { format!(" {cause}") };
            format!("{failure}, because another program is using the repository.{named_cause} The lock file it names may be removed when no Git is running.")
        }
        FailureReason::ChangesInTheWay { files } => {
            let names: Vec<String> = if files.is_empty() { local_change_files(message.as_str()) } else { files.clone() };
            let listed = if names.is_empty() { cause.to_owned() } else { names.join(", ") };
            let unpushed = if kind == OperationKind::Sync { " Nothing was pushed." } else { "" };
            format!("{failure}. The changes to {listed} must be committed or undone first.{unpushed}")
        }
        FailureReason::AfterCommit => match kind {
            OperationKind::CommitAndPush => format!("The commit was created, but the push failed. {cause}"),
            OperationKind::CommitAndSync => format!("The commit was created, but the sync failed. {cause}"),
            OperationKind::Stage
            | OperationKind::Unstage
            | OperationKind::Commit
            | OperationKind::SetIdentity
            | OperationKind::UndoChanges
            | OperationKind::Ignore
            | OperationKind::DeleteFile
            | OperationKind::Stash
            | OperationKind::ApplyStash
            | OperationKind::PopStash
            | OperationKind::DropStash
            | OperationKind::DropAllStashes
            | OperationKind::RestoreStash
            | OperationKind::Merge
            | OperationKind::Rebase
            | OperationKind::SwitchWithStash
            | OperationKind::Checkout
            | OperationKind::NewBranch
            | OperationKind::RenameBranch
            | OperationKind::DeleteBranch
            | OperationKind::RestoreBranch
            | OperationKind::Fetch
            | OperationKind::Pull
            | OperationKind::Push
            | OperationKind::PushTags
            | OperationKind::Sync
            | OperationKind::ForcePush
            | OperationKind::AbortOperation
            | OperationKind::ContinueOperation
            | OperationKind::SkipCommit
            | OperationKind::ResolveConflict
            | OperationKind::AcceptMerge
            | OperationKind::AddRemote
            | OperationKind::EditRemote
            | OperationKind::RemoveRemote
            | OperationKind::DeleteRemoteBranch
            | OperationKind::CheckoutCommit
            | OperationKind::RevertCommit
            | OperationKind::ResetBranch
            | OperationKind::CherryPick
            | OperationKind::Squash
            | OperationKind::NewTag
            | OperationKind::DeleteTag
            | OperationKind::PushTag
            | OperationKind::UnsetUpstream
            | OperationKind::AmendMessage
            | OperationKind::UndoBranchChange => format!("{failure}. {cause}"),
        },
    };
    if needs_credentials(message.as_str()) { format!("{} {CREDENTIAL_HELP}", text.trim_end()) } else { text.trim_end().to_owned() }
}

/// Returns what the message bar says about `report`, in our own words (GITREMOTE-030, GITREMOTE-040, GITREMOTE-046).
fn report_text(report: &OperationReport) -> String {
    match report {
        OperationReport::Fetched { remote, branch, new_commits } => {
            if *new_commits == 0 {
                format!("Fetched from {remote}: nothing new.")
            } else {
                let commits = if *new_commits == 1 { "commit" } else { "commits" };
                match branch {
                    Some(branch) => format!("Fetched from {remote}: {new_commits} new {commits} for {branch}."),
                    None => format!("Fetched from {remote}: {new_commits} new {commits}."),
                }
            }
        }
        OperationReport::Pushed { branch, remote, after_commit } => match after_commit {
            Some(id) => format!("Commit {id} was created. Pushed {branch} to {remote}."),
            None => format!("Pushed {branch} to {remote}."),
        },
        OperationReport::TagsPushed { remote } => format!("Pushed the tags to {remote}."),
        OperationReport::RemoteBranchDeleted { remote, branch } => format!("Deleted the branch {branch} on {remote}."),
    }
}

/// Returns the files that Git says have local changes in the way of an operation (GITREMOTE-033).
fn local_change_files(message: &str) -> Vec<String> {
    let mut files = Vec::new();
    let mut is_listing = false;
    for line in message.lines() {
        let is_header = line.contains("would be overwritten by") || line.contains("following files would be overwritten");
        if is_header {
            is_listing = true;
            continue;
        }
        if is_listing {
            if line.starts_with('\t') || line.starts_with("  ") {
                let trimmed = line.trim();
                if !trimmed.is_empty() {
                    files.push(trimmed.to_owned());
                }
            } else {
                is_listing = false;
            }
        }
    }
    files
}

/// Returns whether `message` from Git shows that it needed credentials that no helper or key could give (GITBASE-041, GITBASE-042).
fn needs_credentials(message: &str) -> bool {
    let lower = message.to_ascii_lowercase();
    CREDENTIAL_HINTS.iter().any(|hint| lower.contains(hint))
}

#[cfg(test)]
#[path = "../tests/unit/bar_message.rs"]
mod tests;
