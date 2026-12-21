//! The [`OperationCommand`] type.

use rustide_commands::{AgentAccess, Command, CommandArguments, CommandId, CommandParameter, ParameterKind, PermissionNeed};
use rustide_user_interface::{DELETE_FILES, DISCARD_UNSAVED_WORK};

use crate::{
    BranchReference, ChangeKind, ChangeSection, ChangedFile, CommitScope, GitOperation, IdentityScope, OngoingOperationKind, RepositoryPath,
    RepositorySnapshot, Stash, StashApplyMode, StashKind,
    changes_filter::ChangesFilter,
    changes_selection::{SelectedPath, SelectedRows},
    git_commands::NEEDS_COMMIT,
    identity_form::identity_text,
    ignore_rules::{extension_pattern, path_pattern},
    operation_kind::OperationKind,
    repository_state::{FileCounts, RepositoryState},
};

/// What a command takes that acts on everything there is.
const NOTHING: &[CommandParameter] = &[];

/// The file or folder that a command acts on; without it, the selected row of the section that the command is for.
const PATH: &[CommandParameter] = &[CommandParameter {
    name: "path",
    description: "The absolute path of a changed file, or of a folder whose changed files are meant; the selected row when left out.",
    kind: ParameterKind::Path,
    is_required: false,
}];

/// The file or folder and the pattern of Ignore this Extension, either of which can be left out.
const PATH_AND_PATTERN: &[CommandParameter] = &[
    CommandParameter {
        name: "path",
        description: "The absolute path of a changed file, or of a file whose extension is ignored; the selected row when left out.",
        kind: ParameterKind::Path,
        is_required: false,
    },
    CommandParameter {
        name: "pattern",
        description: "The .gitignore pattern for the extension, such as *.log; derived from the file of the selected row when left out.",
        kind: ParameterKind::Text,
        is_required: false,
    },
];

/// The old and the new path of a renamed file, for staging the rename (GITCHANGES-066).
const STAGE_RENAME_PATHS: &[CommandParameter] = &[
    CommandParameter {
        name: "oldPath",
        description: "The absolute path of the file before the rename; the pending rename of Rustide when left out.",
        kind: ParameterKind::Path,
        is_required: false,
    },
    CommandParameter {
        name: "path",
        description: "The absolute path of the file after the rename; the pending rename of Rustide when left out.",
        kind: ParameterKind::Path,
        is_required: false,
    },
];

/// The message of a stash, which is the message box's text when left out (GITSTASH-011).
const STASH_MESSAGE: &[CommandParameter] = &[CommandParameter {
    name: "message",
    description: "The message of the stash; the message box when left out, and Git's own description when that is empty.",
    kind: ParameterKind::Text,
    is_required: false,
}];

/// The stash that a command acts on, by its commit, and how what was staged comes back (GITSTASH-021, GITSTASH-025).
const STASH_AND_INDEX: &[CommandParameter] = &[
    CommandParameter {
        name: "stash",
        description: "The commit id of the stash; the selected stash row when left out.",
        kind: ParameterKind::Text,
        is_required: false,
    },
    CommandParameter {
        name: "index",
        description: "true to restore what was staged as staged (--index); false, the default, brings everything back unstaged.",
        kind: ParameterKind::Text,
        is_required: false,
    },
];

/// The branch that a command of the picker acts on, named as the picker shows it (GITBRANCH-070).
pub(crate) const BRANCH: &[CommandParameter] =
    &[CommandParameter { name: "branch", description: "The branch's name as the picker shows it.", kind: ParameterKind::Text, is_required: true }];

/// The arguments of `git.new-branch`, all optional: without `name` the dialog opens (GITBRANCH-070).
pub(crate) const NEW_BRANCH: &[CommandParameter] = &[
    CommandParameter { name: "name", description: "The new branch's name; without it the dialog opens.", kind: ParameterKind::Text, is_required: false },
    CommandParameter {
        name: "based-on",
        description: "The branch it starts at, as the picker shows it; the current branch when left out.",
        kind: ParameterKind::Text,
        is_required: false,
    },
    CommandParameter {
        name: "checkout",
        description: "Whether the new branch is checked out: true (the default) or false.",
        kind: ParameterKind::Text,
        is_required: false,
    },
    CommandParameter {
        name: "track",
        description: "Whether it follows the remote branch it starts at; by default when its name matches that branch's name.",
        kind: ParameterKind::Text,
        is_required: false,
    },
];

/// The stash that a command acts on, by its commit (GITSTASH-025).
const STASH: &[CommandParameter] = &[CommandParameter {
    name: "stash",
    description: "The commit id of the stash; the selected stash row when left out.",
    kind: ParameterKind::Text,
    is_required: false,
}];

/// The arguments of `git.rename-branch`: the branch, and its new name, without which the dialog opens (GITBRANCH-070).
pub(crate) const RENAME_BRANCH: &[CommandParameter] = &[
    CommandParameter { name: "branch", description: "The local branch's name as the picker shows it.", kind: ParameterKind::Text, is_required: true },
    CommandParameter { name: "name", description: "The new name; without it the dialog opens.", kind: ParameterKind::Text, is_required: false },
];

/// The key context in which the Delete key drops the selected stash (GITSTASH-020).
pub(crate) const STASHES_KEY_CONTEXT: &str = "GitStashes";

/// The name and the e-mail address for commits, and where Git keeps them.
const IDENTITY: &[CommandParameter] = &[
    CommandParameter { name: "name", description: "The name that your commits show.", kind: ParameterKind::Text, is_required: true },
    CommandParameter { name: "email", description: "The e-mail address that your commits show.", kind: ParameterKind::Text, is_required: true },
    CommandParameter {
        name: "scope",
        description: "Where Git stores the name and e-mail address: all for every repository (the default), or repository for this repository only.",
        kind: ParameterKind::Text,
        is_required: false,
    },
];

/// What agents need for a command that changes `.gitignore`, which is harmless while that file is open in the editor (ADR 0006).
const EDITS_GITIGNORE: AgentAccess =
    AgentAccess::DependsOnState { explanation: "It needs the permission Change Closed Files unless .gitignore is open in Rustide." };

/// What [`OperationCommand::operation`] needs besides the repository and the command's arguments.
pub(crate) struct OperationContext<'a> {
    /// The message of a commit.
    pub(crate) message: String,
    /// Whether Commit All commits new files too.
    pub(crate) includes_new_files: bool,
    /// The rows that the sections have selected.
    pub(crate) selected: &'a SelectedRows,
    /// The text of the filter box, which Stage All and Unstage All act on (GITCHANGES-060).
    pub(crate) filter: &'a str,
    /// Whether the Amend check box is ticked and applies (GITCHANGES-072).
    pub(crate) is_amend_ticked: bool,
    /// The text of the message box that a stash takes as its message (GITSTASH-011).
    pub(crate) stash_message: String,
    /// The commit of the stash row that is selected in the Git Changes window (GITSTASH-030).
    pub(crate) selected_stash: Option<String>,
    /// The stash that was dropped last and can be restored: its commit and its reflog subject (GITSTASH-024).
    pub(crate) dropped_stash: Option<(String, String)>,
    /// Whether a merge makes its commit by itself when it has no conflict (GITBRANCH-060).
    pub(crate) commits_after_merge: bool,
}

/// A command that starts an operation (GITCHANGES-090, GITBASE-096).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OperationCommand {
    /// Stages a file, or the files of a folder.
    Stage,
    /// Stages the whole section Changes.
    StageAll,
    /// Unstages a file, or the files of a folder.
    Unstage,
    /// Unstages everything.
    UnstageAll,
    /// Commits all changes, while nothing is staged.
    CommitAll,
    /// Commits what is staged.
    CommitStaged,
    /// Sets who makes commits.
    SetIdentity,
    /// Undoes the changes of files of Changes (GITCHANGES-062).
    UndoChanges,
    /// Adds a file to `.gitignore` and stops tracking it (GITCHANGES-065).
    IgnoreAndUntrack,
    /// Adds a file's path to `.gitignore` (GITCHANGES-083).
    IgnoreFile,
    /// Adds a pattern for an extension to `.gitignore` (GITCHANGES-083).
    IgnoreExtension,
    /// Deletes a new file that Git does not know yet (GITCHANGES-083).
    DeleteChangedFile,
    /// Stages both names of a rename (GITCHANGES-066).
    StageRename,
    /// Sets all changes aside in a stash, new files included (GITSTASH-010).
    StashAll,
    /// Sets changes aside in a stash and keeps what is staged in the files and the index (GITSTASH-010).
    StashAllKeepStaged,
    /// Brings the changes of a stash back and keeps it (GITSTASH-021).
    ApplyStash,
    /// Brings the changes of a stash back and removes it (GITSTASH-021).
    PopStash,
    /// Deletes one stash (GITSTASH-024).
    DropStash,
    /// Deletes all stashes (GITSTASH-024).
    DropAllStashes,
    /// Puts the dropped stash back into the list (GITSTASH-024).
    RestoreDroppedStash,
    /// Merges a branch into the current one (GITBRANCH-060).
    MergeBranch,
    /// Rebases the current branch onto another (GITBRANCH-061).
    RebaseBranch,
    /// Checks out a branch (GITBRANCH-020; the command is completed by stage 3).
    CheckoutBranch,
    /// Checks out a branch on a server, making a local branch that follows it (GITBRANCH-023).
    CheckoutRemoteBranch,
    /// Makes a new branch (GITBRANCH-040).
    NewBranch,
    /// Renames a local branch (GITBRANCH-050).
    RenameBranch,
    /// Deletes a local branch (GITBRANCH-052).
    DeleteBranch,
    /// Makes a deleted local branch again (GITBRANCH-054).
    RestoreBranch,
}

impl OperationCommand {
    /// Every command.
    pub(crate) const ALL: [Self; 22] = [
        Self::Stage,
        Self::StageAll,
        Self::Unstage,
        Self::UnstageAll,
        Self::CommitAll,
        Self::CommitStaged,
        Self::SetIdentity,
        Self::UndoChanges,
        Self::IgnoreAndUntrack,
        Self::IgnoreFile,
        Self::IgnoreExtension,
        Self::DeleteChangedFile,
        Self::StageRename,
        Self::StashAll,
        Self::StashAllKeepStaged,
        Self::ApplyStash,
        Self::PopStash,
        Self::DropStash,
        Self::DropAllStashes,
        Self::RestoreDroppedStash,
        Self::MergeBranch,
        Self::RebaseBranch,
    ];

    /// Returns the command as it is registered.
    #[expect(clippy::too_many_lines, reason = "the definitions of all commands are listed together so that their labels, arguments and access can be compared")]
    pub(crate) fn command(self) -> Command {
        let (id, label, parameters, agent_access) = match self {
            Self::Stage => ("git.stage", "Stage", PATH, AgentAccess::Harmless),
            Self::StageAll => ("git.stage-all", "Stage All", NOTHING, AgentAccess::Harmless),
            Self::Unstage => ("git.unstage", "Unstage", PATH, AgentAccess::Harmless),
            Self::UnstageAll => ("git.unstage-all", "Unstage All", NOTHING, AgentAccess::Harmless),
            Self::CommitAll => ("git.commit-all", "Commit All", NOTHING, NEEDS_COMMIT),
            Self::CommitStaged => ("git.commit-staged", "Commit Staged", NOTHING, NEEDS_COMMIT),
            Self::SetIdentity => ("git.set-identity", "Set Name and E-mail Address", IDENTITY, NEEDS_COMMIT),
            Self::UndoChanges => ("git.undo-changes", "Undo Changes", PATH, AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&DISCARD_UNSAVED_WORK)])),
            Self::IgnoreAndUntrack => ("git.ignore-and-untrack", "Ignore and Untrack item", PATH, EDITS_GITIGNORE),
            Self::IgnoreFile => ("git.ignore-file", "Ignore this local item", PATH, EDITS_GITIGNORE),
            Self::IgnoreExtension => ("git.ignore-extension", "Ignore this extension", PATH_AND_PATTERN, EDITS_GITIGNORE),
            Self::DeleteChangedFile => ("git.delete-changed-file", "Delete", PATH, AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&DELETE_FILES)])),
            Self::StageRename => ("git.stage-rename", "Stage the Rename", STAGE_RENAME_PATHS, AgentAccess::Harmless),
            Self::StashAll => ("git.stash-all", "Stash All (--include-untracked)", STASH_MESSAGE, AgentAccess::Harmless),
            Self::StashAllKeepStaged => ("git.stash-all-keep-staged", "Stash All and Keep Staged (--keep-index)", STASH_MESSAGE, AgentAccess::Harmless),
            Self::ApplyStash => {
                ("git.apply-stash", "Apply Stash", STASH_AND_INDEX, AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&DISCARD_UNSAVED_WORK)]))
            }
            Self::PopStash => ("git.pop-stash", "Pop Stash", STASH_AND_INDEX, AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&DISCARD_UNSAVED_WORK)])),
            Self::DropStash => ("git.drop-stash", "Drop Stash", STASH, AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&DISCARD_UNSAVED_WORK)])),
            Self::DropAllStashes => {
                ("git.drop-all-stashes", "Drop All", NOTHING, AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&DISCARD_UNSAVED_WORK)]))
            }
            Self::RestoreDroppedStash => ("git.restore-dropped-stash", "Undo", NOTHING, AgentAccess::Harmless),
            Self::MergeBranch => ("git.merge-branch", "Merge into Current Branch", BRANCH, NEEDS_COMMIT),
            Self::RebaseBranch => ("git.rebase-onto-branch", "Rebase Current Branch onto", BRANCH, NEEDS_COMMIT),
            Self::CheckoutBranch | Self::CheckoutRemoteBranch => ("git.checkout-branch", "Checkout Branch", BRANCH, AgentAccess::Harmless),
            Self::NewBranch => ("git.new-branch", "New Branch...", NEW_BRANCH, AgentAccess::Harmless),
            Self::RenameBranch => ("git.rename-branch", "Rename Branch", RENAME_BRANCH, AgentAccess::Harmless),
            Self::DeleteBranch => ("git.delete-branch", "Delete Branch", BRANCH, NEEDS_COMMIT),
            Self::RestoreBranch => ("git.restore-deleted-branch", "Restore Deleted Branch", NOTHING, AgentAccess::Harmless),
        };
        let command = Command::new(CommandId::new(id), label).with_parameters(parameters).with_agent_access(agent_access);
        match self {
            Self::CommitAll | Self::CommitStaged => command.with_shortcut("Ctrl+Enter").with_icon("commit"),
            Self::UndoChanges => command.with_icon("undo"),
            Self::DeleteChangedFile | Self::DeleteBranch => command.with_icon("remove"),
            Self::StashAll | Self::StashAllKeepStaged => command.with_icon("stash"),
            Self::DropStash => command.with_icon("remove").with_shortcut("Delete").with_shortcut_context(STASHES_KEY_CONTEXT),
            Self::NewBranch => command.with_icon("new-branch"),
            Self::RenameBranch => command.with_icon("rename"),
            Self::Stage
            | Self::StageAll
            | Self::Unstage
            | Self::UnstageAll
            | Self::SetIdentity
            | Self::IgnoreAndUntrack
            | Self::IgnoreFile
            | Self::IgnoreExtension
            | Self::StageRename
            | Self::ApplyStash
            | Self::PopStash
            | Self::DropAllStashes
            | Self::RestoreDroppedStash
            | Self::MergeBranch
            | Self::RebaseBranch
            | Self::CheckoutBranch
            | Self::CheckoutRemoteBranch
            | Self::RestoreBranch => command,
        }
    }

    /// Returns the commit command that makes a commit of `scope`.
    pub(crate) const fn from_commit_scope(scope: CommitScope) -> Self {
        match scope {
            CommitScope::Staged => Self::CommitStaged,
            CommitScope::AllChanges | CommitScope::ChangesToKnownFiles => Self::CommitAll,
        }
    }

    /// Returns the kind of operation it starts.
    pub(crate) const fn kind(self) -> OperationKind {
        match self {
            Self::Stage | Self::StageAll | Self::StageRename => OperationKind::Stage,
            Self::Unstage | Self::UnstageAll => OperationKind::Unstage,
            Self::CommitAll | Self::CommitStaged => OperationKind::Commit,
            Self::SetIdentity => OperationKind::SetIdentity,
            Self::UndoChanges => OperationKind::UndoChanges,
            Self::IgnoreAndUntrack | Self::IgnoreFile | Self::IgnoreExtension => OperationKind::Ignore,
            Self::DeleteChangedFile => OperationKind::DeleteFile,
            Self::StashAll | Self::StashAllKeepStaged => OperationKind::Stash,
            Self::ApplyStash => OperationKind::ApplyStash,
            Self::PopStash => OperationKind::PopStash,
            Self::DropStash => OperationKind::DropStash,
            Self::DropAllStashes => OperationKind::DropAllStashes,
            Self::RestoreDroppedStash => OperationKind::RestoreStash,
            Self::MergeBranch => OperationKind::Merge,
            Self::RebaseBranch => OperationKind::Rebase,
            Self::CheckoutBranch | Self::CheckoutRemoteBranch => OperationKind::Checkout,
            Self::NewBranch => OperationKind::NewBranch,
            Self::RenameBranch => OperationKind::RenameBranch,
            Self::DeleteBranch => OperationKind::DeleteBranch,
            Self::RestoreBranch => OperationKind::RestoreBranch,
        }
    }

    /// Returns why it has nothing to do in a repository with the state `state`, when it has not (GITCHANGES-035). `includes_new_files` says
    /// whether Commit All commits new files (GITCHANGES-036), and `is_amend_ticked` whether the Amend check box is ticked (GITCHANGES-072).
    pub(crate) fn problem(self, state: &RepositoryState, includes_new_files: bool, is_amend_ticked: bool) -> Option<OperationProblem> {
        let snapshot = match state.usable_snapshot() {
            Ok(snapshot) => snapshot,
            Err(sentence) => return Some(OperationProblem::other(sentence)),
        };
        if matches!(self, Self::CheckoutBranch | Self::CheckoutRemoteBranch | Self::NewBranch | Self::RenameBranch | Self::DeleteBranch)
            && snapshot.ongoing_operation.is_some()
        {
            return Some(OperationProblem::other("A merge or the like is in progress."));
        }
        if matches!(self, Self::NewBranch) && snapshot.commit.is_none() {
            return Some(OperationProblem::other("There are no commits yet."));
        }
        let counts = state.counts()?;
        if let Some(problem) = self.commit_problem(snapshot, counts, includes_new_files, is_amend_ticked) {
            return Some(problem);
        }
        if let Some(problem) = self.stash_problem(snapshot, counts) {
            return Some(problem);
        }
        if let Some(problem) = self.branch_problem(snapshot) {
            return Some(problem);
        }
        match self {
            Self::StageAll if counts.changes == 0 => Some(OperationProblem::other("There are no changes to stage.")),
            Self::UnstageAll if counts.staged == 0 => Some(OperationProblem::other("Nothing is staged.")),
            Self::Stage
            | Self::StageAll
            | Self::Unstage
            | Self::UnstageAll
            | Self::SetIdentity
            | Self::UndoChanges
            | Self::IgnoreAndUntrack
            | Self::IgnoreFile
            | Self::IgnoreExtension
            | Self::DeleteChangedFile
            | Self::StageRename
            | Self::CommitAll
            | Self::CommitStaged
            | Self::StashAll
            | Self::StashAllKeepStaged
            | Self::ApplyStash
            | Self::PopStash
            | Self::DropStash
            | Self::DropAllStashes
            | Self::RestoreDroppedStash
            | Self::MergeBranch
            | Self::RebaseBranch
            | Self::CheckoutBranch
            | Self::CheckoutRemoteBranch
            | Self::NewBranch
            | Self::RenameBranch
            | Self::DeleteBranch
            | Self::RestoreBranch => None,
        }
    }

    /// Returns why a commit command has nothing to do in `snapshot`, with its counts `counts`, when it has not (GITCHANGES-035, GITCHANGES-036,
    /// GITCHANGES-072).
    fn commit_problem(self, snapshot: &RepositorySnapshot, counts: FileCounts, includes_new_files: bool, is_amend_ticked: bool) -> Option<OperationProblem> {
        let is_amend = is_amend_ticked && snapshot.commit.is_some() && snapshot.ongoing_operation.is_none();
        let is_commit = matches!(self, Self::CommitAll | Self::CommitStaged);
        if is_commit && is_in_progress(snapshot, OngoingOperationKind::Rebase) {
            return Some(OperationProblem::other("A rebase is in progress. It has to be finished in a terminal."));
        }
        if is_commit && counts.unmerged > 0 {
            return Some(OperationProblem::other("Some files are in conflict. Solve the conflicts and stage these files first."));
        }
        if matches!(self, Self::CommitAll) {
            if snapshot.ongoing_operation.is_some() {
                return Some(OperationProblem::other("A merge or the like is in progress. Commit Staged finishes it with what is staged."));
            }
            if counts.staged > 0 {
                return Some(OperationProblem::other("Something is staged, so only Commit Staged can commit."));
            }
            if counts.changes == 0 && !is_amend {
                return Some(OperationProblem::other("Nothing has changed since the last commit."));
            }
            if counts.changes_to_known_files == 0 && !includes_new_files {
                return Some(OperationProblem::only_new_files("There are only new files, which have to be staged before they can be committed."));
            }
        }
        if matches!(self, Self::CommitStaged) && counts.staged == 0 && !is_in_progress(snapshot, OngoingOperationKind::Merge) {
            return Some(OperationProblem::other("Nothing is staged."));
        }
        match self {
            Self::StageAll if counts.changes == 0 => Some(OperationProblem::other("There are no changes to stage.")),
            Self::UnstageAll if counts.staged == 0 => Some(OperationProblem::other("Nothing is staged.")),
            Self::Stage
            | Self::StageAll
            | Self::Unstage
            | Self::UnstageAll
            | Self::SetIdentity
            | Self::UndoChanges
            | Self::IgnoreAndUntrack
            | Self::IgnoreFile
            | Self::IgnoreExtension
            | Self::DeleteChangedFile
            | Self::StageRename
            | Self::CommitAll
            | Self::CommitStaged
            | Self::StashAll
            | Self::StashAllKeepStaged
            | Self::ApplyStash
            | Self::PopStash
            | Self::DropStash
            | Self::DropAllStashes
            | Self::RestoreDroppedStash
            | Self::MergeBranch
            | Self::RebaseBranch
            | Self::CheckoutBranch
            | Self::CheckoutRemoteBranch
            | Self::NewBranch
            | Self::RenameBranch
            | Self::DeleteBranch
            | Self::RestoreBranch => None,
        }
    }

    /// Returns why a stash command has nothing to do in `snapshot`, with its counts `counts`, when it has not (GITSTASH-011, GITSTASH-021).
    fn stash_problem(self, snapshot: &RepositorySnapshot, counts: FileCounts) -> Option<OperationProblem> {
        if matches!(self, Self::StashAll | Self::StashAllKeepStaged) {
            if snapshot.ongoing_operation.is_some() {
                return Some(OperationProblem::other("A merge or the like is in progress, so changes cannot be stashed."));
            }
            if snapshot.commit.is_none() {
                return Some(OperationProblem::other("There are no commits yet, so changes cannot be stashed."));
            }
            if counts.unmerged > 0 {
                return Some(OperationProblem::other("Some files are in conflict. Resolve the conflicts before stashing."));
            }
            if counts.changed_files == 0 {
                return Some(OperationProblem::other("Nothing has changed since the last commit."));
            }
            if matches!(self, Self::StashAllKeepStaged) && counts.staged == 0 && counts.changes_to_known_files == 0 {
                return Some(OperationProblem::other("There are no changes to stash that Git knows, because new files stay where they are."));
            }
        }
        if matches!(self, Self::ApplyStash | Self::PopStash | Self::DropStash | Self::DropAllStashes) {
            if snapshot.ongoing_operation.is_some() {
                return Some(OperationProblem::other("A merge or the like is in progress, so stashes cannot be changed."));
            }
            if snapshot.stashes.is_empty() {
                return Some(OperationProblem::other("There are no stashes."));
            }
        }
        None
    }

    /// Returns why a branch command has nothing to do in `snapshot`, when it has not (GITBRANCH-060, GITBRANCH-061, GITBRANCH-022).
    fn branch_problem(self, snapshot: &RepositorySnapshot) -> Option<OperationProblem> {
        if !matches!(self, Self::MergeBranch | Self::RebaseBranch | Self::CheckoutBranch | Self::CheckoutRemoteBranch) {
            return None;
        }
        if snapshot.ongoing_operation.is_some() {
            return Some(OperationProblem::other("A merge or the like is in progress, so branches cannot be switched."));
        }
        if matches!(self, Self::MergeBranch | Self::RebaseBranch) {
            if snapshot.commit.is_none() {
                return Some(OperationProblem::other("There are no commits yet."));
            }
            if snapshot.branch.is_none() {
                return Some(OperationProblem::other("No branch is checked out."));
            }
        }
        None
    }

    /// Returns the operation that the command starts in the repository `snapshot` with `arguments`.
    ///
    /// # Errors
    ///
    /// Returns why the arguments name nothing it can act on, in a sentence.
    pub(crate) fn operation(self, snapshot: &RepositorySnapshot, arguments: &CommandArguments, context: OperationContext<'_>) -> Result<GitOperation, String> {
        if let Some(result) = self.change_operation(snapshot, arguments, &context) {
            return result;
        }
        if let Some(result) = self.file_operation(snapshot, arguments, &context) {
            return result;
        }
        let OperationContext { stash_message, selected_stash, dropped_stash, commits_after_merge, .. } = context;
        match self {
            Self::StashAll => Ok(GitOperation::Stash { message: stash_message_of(arguments, &stash_message), kind: StashKind::All }),
            Self::StashAllKeepStaged => Ok(GitOperation::Stash { message: stash_message_of(arguments, &stash_message), kind: StashKind::KeepStaged }),
            Self::ApplyStash => {
                let stash = stash_argument(snapshot, arguments, selected_stash.as_deref())?;
                Ok(GitOperation::ApplyStash { stash, mode: stash_mode_argument(arguments)? })
            }
            Self::PopStash => {
                let stash = stash_argument(snapshot, arguments, selected_stash.as_deref())?;
                Ok(GitOperation::PopStash { stash, mode: stash_mode_argument(arguments)? })
            }
            Self::DropStash => Ok(GitOperation::DropStash { stash: stash_argument(snapshot, arguments, selected_stash.as_deref())? }),
            Self::DropAllStashes => Ok(GitOperation::DropAllStashes),
            Self::RestoreDroppedStash => match dropped_stash {
                Some((id, subject)) => Ok(GitOperation::RestoreStash { id, subject }),
                None => Err("There is no dropped stash to restore.".to_owned()),
            },
            Self::MergeBranch => {
                let branch = branch_argument(arguments)?;
                let current = snapshot.branch.clone().ok_or_else(|| "No branch is checked out, so there is nothing to merge into.".to_owned())?;
                if branch == current {
                    return Err("A branch cannot be merged into itself.".to_owned());
                }
                Ok(GitOperation::Merge { branch, is_commit_made: commits_after_merge })
            }
            Self::RebaseBranch => {
                let branch = branch_argument(arguments)?;
                let current = snapshot.branch.clone().ok_or_else(|| "No branch is checked out, so there is nothing to rebase.".to_owned())?;
                if branch == current {
                    return Err("A branch cannot be rebased onto itself.".to_owned());
                }
                Ok(GitOperation::Rebase { branch })
            }
            Self::Stage
            | Self::StageAll
            | Self::Unstage
            | Self::UnstageAll
            | Self::CommitAll
            | Self::CommitStaged
            | Self::SetIdentity
            | Self::UndoChanges
            | Self::IgnoreAndUntrack
            | Self::IgnoreFile
            | Self::IgnoreExtension
            | Self::DeleteChangedFile
            | Self::StageRename
            | Self::CheckoutBranch
            | Self::CheckoutRemoteBranch
            | Self::NewBranch
            | Self::RenameBranch
            | Self::DeleteBranch
            | Self::RestoreBranch => Err("The command starts no operation.".to_owned()),
        }
    }

    /// Returns the operation of a command that stages, unstages or commits, or `None` when `self` is another command (GITCHANGES-035, GITCHANGES-036).
    fn change_operation(
        self,
        snapshot: &RepositorySnapshot,
        arguments: &CommandArguments,
        context: &OperationContext<'_>,
    ) -> Option<Result<GitOperation, String>> {
        let path = arguments.get("path");
        let filter = (!context.filter.is_empty()).then(|| ChangesFilter::new(context.filter));
        let is_amend = context.is_amend_ticked && snapshot.commit.is_some() && snapshot.ongoing_operation.is_none();
        match self {
            Self::Stage => Some(match path {
                Some(path) => stage_named(snapshot, path),
                None => stage_selected(snapshot, context.selected.changes.as_ref()).map(|paths| GitOperation::Stage { paths }),
            }),
            Self::StageAll => {
                let paths = snapshot.files_at_matching(ChangeSection::Changes, None, filter.as_ref());
                Some(if paths.is_empty() { Err("There are no changes to stage.".to_owned()) } else { Ok(GitOperation::Stage { paths }) })
            }
            Self::Unstage => Some(match path {
                Some(path) => unstage_named(snapshot, path),
                None => unstage_selected(snapshot, context.selected.staged.as_ref()).map(|paths| GitOperation::Unstage { paths }),
            }),
            Self::UnstageAll => {
                let paths = snapshot.files_at_matching(ChangeSection::Staged, None, filter.as_ref());
                Some(if paths.is_empty() { Err("Nothing is staged.".to_owned()) } else { Ok(GitOperation::Unstage { paths }) })
            }
            Self::CommitAll => {
                let scope = if context.includes_new_files { CommitScope::AllChanges } else { CommitScope::ChangesToKnownFiles };
                Some(Ok(commit_operation(context.message.clone(), scope, is_amend)))
            }
            Self::CommitStaged => Some(Ok(commit_operation(context.message.clone(), CommitScope::Staged, is_amend))),
            Self::StageRename
            | Self::SetIdentity
            | Self::UndoChanges
            | Self::IgnoreAndUntrack
            | Self::IgnoreFile
            | Self::IgnoreExtension
            | Self::DeleteChangedFile
            | Self::StashAll
            | Self::StashAllKeepStaged
            | Self::ApplyStash
            | Self::PopStash
            | Self::DropStash
            | Self::DropAllStashes
            | Self::RestoreDroppedStash
            | Self::MergeBranch
            | Self::RebaseBranch
            | Self::CheckoutBranch
            | Self::CheckoutRemoteBranch
            | Self::NewBranch
            | Self::RenameBranch
            | Self::DeleteBranch
            | Self::RestoreBranch => None,
        }
    }

    /// Returns the operation of a command that acts on a file or on what is selected, or `None` when `self` is another command (GITCHANGES-062).
    fn file_operation(
        self,
        snapshot: &RepositorySnapshot,
        arguments: &CommandArguments,
        context: &OperationContext<'_>,
    ) -> Option<Result<GitOperation, String>> {
        let path = arguments.get("path");
        match self {
            Self::SetIdentity => Some(identity_part(arguments, "name", "The name").and_then(|name| {
                Ok(GitOperation::SetIdentity {
                    name,
                    email: identity_part(arguments, "email", "The e-mail address")?,
                    scope: identity_scope_argument(arguments)?,
                })
            })),
            Self::UndoChanges => Some(undo_changes_operation(snapshot, path, context.selected)),
            Self::IgnoreAndUntrack => Some(
                changed_file_argument(snapshot, path, context.selected)
                    .and_then(|(file, _)| Ok(GitOperation::Ignore { entries: vec![path_pattern(&file.path)?], untrack: Some(file.path) })),
            ),
            Self::IgnoreFile => Some(
                changed_file_argument(snapshot, path, context.selected)
                    .and_then(|(file, _)| Ok(GitOperation::Ignore { entries: vec![path_pattern(&file.path)?], untrack: None })),
            ),
            Self::IgnoreExtension => Some(
                ignore_extension_pattern(snapshot, path, context.selected, arguments)
                    .map(|pattern| GitOperation::Ignore { entries: vec![pattern], untrack: None }),
            ),
            Self::DeleteChangedFile => Some(changed_file_argument(snapshot, path, context.selected).and_then(|(file, section)| {
                if section != ChangeSection::Changes || file.kind != ChangeKind::Added {
                    return Err(format!("{} is not a new file that Git does not know yet, so it cannot be deleted here.", file.path.to_shown_text()));
                }
                Ok(GitOperation::DeleteFile { path: file.path })
            })),
            Self::StageRename => Some(stage_rename(snapshot, arguments)),
            Self::CheckoutBranch => Some(required_argument(arguments, "branch").map(|branch| GitOperation::CheckoutBranch { branch })),
            Self::CheckoutRemoteBranch => Some(checkout_remote_branch_operation(arguments)),
            Self::NewBranch => Some(new_branch_operation(arguments)),
            Self::RenameBranch => Some(rename_branch_operation(arguments)),
            Self::DeleteBranch => Some(delete_branch_operation(arguments)),
            Self::RestoreBranch => Some(restore_branch_operation(arguments)),
            Self::Stage
            | Self::StageAll
            | Self::Unstage
            | Self::UnstageAll
            | Self::CommitAll
            | Self::CommitStaged
            | Self::StashAll
            | Self::StashAllKeepStaged
            | Self::ApplyStash
            | Self::PopStash
            | Self::DropStash
            | Self::DropAllStashes
            | Self::RestoreDroppedStash
            | Self::MergeBranch
            | Self::RebaseBranch => None,
        }
    }
}

/// Returns the message of a stash: the one in `arguments`, or the text of the message box when it is left out (GITSTASH-011).
fn stash_message_of(arguments: &CommandArguments, box_message: &str) -> String {
    arguments.get("message").map_or_else(|| box_message.to_owned(), str::to_owned)
}

/// Returns the commit of the stash that a command names, or the selected stash row when it names none (GITSTASH-025, GITSTASH-030).
fn stash_argument(snapshot: &RepositorySnapshot, arguments: &CommandArguments, selected: Option<&str>) -> Result<String, String> {
    let stash = arguments.get("stash").or(selected).ok_or_else(|| "A stash is needed, not a place in the list.".to_owned())?;
    if find_stash(snapshot, stash).is_none() {
        return Err(format!("There is no stash with commit {stash}."));
    }
    Ok(stash.to_owned())
}

/// Returns the stash with the commit `id`, if there is one (GITSTASH-025).
pub(crate) fn find_stash<'stashes>(snapshot: &'stashes RepositorySnapshot, id: &str) -> Option<&'stashes Stash> {
    snapshot.stashes.iter().find(|stash| stash.id == id)
}

/// Returns how applying a stash brings back what was staged, from the `index` argument (GITSTASH-021).
fn stash_mode_argument(arguments: &CommandArguments) -> Result<StashApplyMode, String> {
    match arguments.get("index") {
        None | Some("false") => Ok(StashApplyMode::AllUnstaged),
        Some("true") => Ok(StashApplyMode::RestoreStaged),
        Some(other) => Err(format!("{other} is not true or false for index.")),
    }
}

/// Returns the branch that a command names, without spaces around it.
fn branch_argument(arguments: &CommandArguments) -> Result<String, String> {
    let branch = arguments.get("branch").map_or_default(str::trim);
    if branch.is_empty() { Err("A branch is needed.".to_owned()) } else { Ok(branch.to_owned()) }
}

/// Returns the argument `name` of `arguments`, or a sentence that says that it is missing.
fn required_argument(arguments: &CommandArguments, name: &str) -> Result<String, String> {
    arguments.get(name).filter(|value| !value.is_empty()).map(str::to_owned).ok_or_else(|| format!("The argument {name} is missing."))
}

/// Returns the boolean text that the argument `name` of `arguments` holds: `true` or `false`.
fn bool_argument(arguments: &CommandArguments, name: &str) -> Result<bool, String> {
    match arguments.get(name).map(str::trim) {
        Some("true") => Ok(true),
        Some("false") => Ok(false),
        Some(other) => Err(format!("{other} is not true or false.")),
        None => Err(format!("The argument {name} is missing.")),
    }
}

/// Returns the operation of a checkout of a branch on a server, from its arguments (GITBRANCH-023, GITBRANCH-070).
fn checkout_remote_branch_operation(arguments: &CommandArguments) -> Result<GitOperation, String> {
    Ok(GitOperation::CheckoutRemoteBranch { remote_branch: required_argument(arguments, "branch")?, local_branch: required_argument(arguments, "local")? })
}

/// Returns the operation of `git.new-branch` from its arguments (GITBRANCH-040, GITBRANCH-070).
fn new_branch_operation(arguments: &CommandArguments) -> Result<GitOperation, String> {
    let name = required_argument(arguments, "name")?;
    let base_name = required_argument(arguments, "base")?;
    let is_remote = bool_argument(arguments, "base-remote")?;
    let base = if is_remote { BranchReference::Remote(base_name) } else { BranchReference::Local(base_name) };
    Ok(GitOperation::CreateBranch { name, base, is_checked_out: bool_argument(arguments, "checkout")?, tracks_remote: bool_argument(arguments, "track")? })
}

/// Returns the operation of `git.rename-branch` from its arguments (GITBRANCH-050, GITBRANCH-070).
fn rename_branch_operation(arguments: &CommandArguments) -> Result<GitOperation, String> {
    Ok(GitOperation::RenameBranch { branch: required_argument(arguments, "branch")?, new_name: required_argument(arguments, "name")? })
}

/// Returns the operation of `git.delete-branch` from its arguments (GITBRANCH-052, GITBRANCH-070).
fn delete_branch_operation(arguments: &CommandArguments) -> Result<GitOperation, String> {
    Ok(GitOperation::DeleteBranch { branch: required_argument(arguments, "branch")?, commit: required_argument(arguments, "commit")? })
}

/// Returns the operation of `git.restore-deleted-branch` from its arguments (GITBRANCH-054, GITBRANCH-070).
fn restore_branch_operation(arguments: &CommandArguments) -> Result<GitOperation, String> {
    Ok(GitOperation::RestoreBranch { branch: required_argument(arguments, "branch")?, commit: required_argument(arguments, "commit")? })
}
/// Why an operation cannot run right now, from [`OperationCommand::problem`] (GITCHANGES-035, GITCHANGES-036).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OperationProblem {
    /// The sentence that says why.
    sentence: String,
    /// Whether the command is disabled only because new files would be left out (GITCHANGES-036).
    is_only_new_files: bool,
}

impl OperationProblem {
    /// Creates the problem that `sentence` says, which is not about new files that are left out.
    pub(crate) fn other(sentence: impl Into<String>) -> Self {
        Self { sentence: sentence.into(), is_only_new_files: false }
    }

    /// Creates the problem that only new files would be committed, which the setting leaves out (GITCHANGES-036).
    fn only_new_files(sentence: &str) -> Self {
        Self { sentence: sentence.to_owned(), is_only_new_files: true }
    }

    /// Returns the sentence that says why.
    pub(crate) fn sentence(&self) -> &str {
        &self.sentence
    }

    /// Returns the sentence when the command is disabled only because new files would be left out, as the Commit button's tooltip says
    /// (GITCHANGES-036).
    pub(crate) fn only_new_files_sentence(self) -> Option<String> {
        self.is_only_new_files.then_some(self.sentence)
    }
}

/// Returns the pattern of the ignored extension: the one in `arguments`, or made from the changed file that `path` or the selected row names
/// (GITCHANGES-083).
fn ignore_extension_pattern(
    snapshot: &RepositorySnapshot,
    path: Option<&str>,
    selected: &SelectedRows,
    arguments: &CommandArguments,
) -> Result<String, String> {
    let Some(pattern) = arguments.get("pattern").filter(|pattern| !pattern.is_empty()) else {
        let (file, _) = changed_file_argument(snapshot, path, selected)?;
        return extension_pattern(&file.path);
    };
    if pattern.contains(['\n', '\r']) {
        return Err("The pattern of an ignored extension has to be one line.".to_owned());
    }
    Ok(pattern.to_owned())
}

/// Returns the operation that makes a commit of `scope` with `message`, amending the last commit when `is_amend`.
fn commit_operation(message: String, scope: CommitScope, is_amend: bool) -> GitOperation {
    if is_amend { GitOperation::Amend { message, scope } } else { GitOperation::Commit { message, scope } }
}

/// Returns the operation that undoes the changes under `path`, or of the selected row of Changes, and the files as they are in the section Changes
/// (GITCHANGES-062).
fn undo_changes_operation(snapshot: &RepositorySnapshot, path: Option<&str>, selected: &SelectedRows) -> Result<GitOperation, String> {
    let place = match path {
        Some(path) => {
            let place = snapshot.named_place(path)?;
            if let Some(place) = &place
                && !snapshot.files.iter().any(|file| file.section == ChangeSection::Changes && (&file.path == place || file.path.is_inside(place)))
            {
                return Err(format!("There are no changes to undo at {}.", place.to_shown_text()));
            }
            place
        }
        None => match selected.changes.as_ref().ok_or_else(|| "No row is selected in Changes.".to_owned())? {
            SelectedPath::Repository => None,
            SelectedPath::At(place) => Some(place.clone()),
        },
    };
    let mut restore = Vec::new();
    let mut delete = Vec::new();
    for file in snapshot
        .files
        .iter()
        .filter(|file| file.section == ChangeSection::Changes && place.as_ref().is_none_or(|place| file.path == *place || file.path.is_inside(place)))
    {
        if file.kind == ChangeKind::Added { delete.push(file.path.clone()) } else { restore.push(file.path.clone()) }
    }
    restore.sort_unstable();
    restore.dedup();
    delete.sort_unstable();
    delete.dedup();
    if restore.is_empty() && delete.is_empty() {
        let problem = match place {
            Some(place) => format!("There are no changes to undo at {}.", place.to_shown_text()),
            None => "There are no changes to undo.".to_owned(),
        };
        return Err(problem);
    }
    Ok(GitOperation::UndoChanges { restore, delete })
}

/// Returns the changed file that `path` names, or the selected row of the section that had the focus last, with its section.
fn changed_file_argument(snapshot: &RepositorySnapshot, path: Option<&str>, selected: &SelectedRows) -> Result<(ChangedFile, ChangeSection), String> {
    let wanted = if let Some(path) = path {
        snapshot.named_place(path)?.ok_or_else(|| "A file is needed, not the repository's folder.".to_owned())?
    } else {
        let section = selected
            .last_focused
            .filter(|section| matches!(section, ChangeSection::Changes | ChangeSection::Staged))
            .or_else(|| selected.changes.as_ref().map(|_| ChangeSection::Changes))
            .or_else(|| selected.staged.as_ref().map(|_| ChangeSection::Staged))
            .ok_or_else(|| "No row is selected.".to_owned())?;
        let row = match section {
            ChangeSection::Changes => selected.changes.as_ref(),
            ChangeSection::Staged => selected.staged.as_ref(),
            ChangeSection::Unmerged => None,
        };
        match row {
            Some(SelectedPath::At(place)) => place.clone(),
            Some(SelectedPath::Repository) | None => return Err("The selected row is not a file.".to_owned()),
        }
    };
    if snapshot.files.iter().any(|file| file.section == ChangeSection::Changes && file.path.is_inside(&wanted) && file.path != wanted) {
        return Err("A file is needed, not a folder.".to_owned());
    }
    snapshot
        .files
        .iter()
        .find(|file| file.path == wanted)
        .cloned()
        .map(|file| {
            let section = file.section;
            (file, section)
        })
        .ok_or_else(|| format!("{} has not changed.", wanted.to_shown_text()))
}

/// Returns the operation that stages both names of the rename that `arguments` names (GITCHANGES-066).
fn stage_rename(snapshot: &RepositorySnapshot, arguments: &CommandArguments) -> Result<GitOperation, String> {
    let (Some(old_path), Some(new_path)) = (arguments.get("oldPath"), arguments.get("path")) else {
        return Err("The old and the new path of the rename are needed.".to_owned());
    };
    let old = snapshot.named_place(old_path)?.ok_or_else(|| format!("{old_path} is not a file of the repository."))?;
    let new = snapshot.named_place(new_path)?.ok_or_else(|| format!("{new_path} is not a file of the repository."))?;
    let is_old_changed = snapshot.files.iter().any(|file| {
        (file.path == old && matches!(file.kind, ChangeKind::Deleted | ChangeKind::Renamed))
            || (file.kind == ChangeKind::Renamed && file.old_path.as_ref() == Some(&old))
    });
    let is_new_changed = snapshot.files.iter().any(|file| file.path == new && matches!(file.kind, ChangeKind::Added | ChangeKind::Renamed));
    for (place, is_changed) in [(&old, is_old_changed), (&new, is_new_changed)] {
        if !is_changed {
            return Err(format!("{} has not changed, so there is no rename to stage.", place.to_shown_text()));
        }
    }
    let mut paths = vec![old, new];
    paths.sort_unstable();
    paths.dedup();
    Ok(GitOperation::Stage { paths })
}

/// Returns the operation that stages the file or folder that `path` names.
fn stage_named(snapshot: &RepositorySnapshot, path: &str) -> Result<GitOperation, String> {
    let place = snapshot.named_place(path)?;
    // A file in conflict is staged only when it is named itself, because that marks the conflict as solved (GITCHANGES-040).
    let conflict = place.as_ref().filter(|place| snapshot.files.iter().any(|file| file.section == ChangeSection::Unmerged && file.path == **place));
    let paths = conflict.map_or_else(|| snapshot.files_at(ChangeSection::Changes, place.as_ref()), |place| vec![place.clone()]);
    if paths.is_empty() { Err(format!("There are no changes to stage at {path}.")) } else { Ok(GitOperation::Stage { paths }) }
}

/// Returns the operation that stages the files under the row of Changes with the path `selected`, or all of Changes when it is the repository row.
fn stage_selected(snapshot: &RepositorySnapshot, selected: Option<&SelectedPath>) -> Result<Vec<RepositoryPath>, String> {
    let place = selected.ok_or_else(|| "No row is selected in Changes.".to_owned())?;
    let paths = snapshot.files_at(ChangeSection::Changes, place.place());
    if paths.is_empty() {
        return Err(format!("There are no changes to stage at {}.", selected_place_name(place)));
    }
    Ok(paths)
}

/// Returns the operation that unstages the file or folder that `path` names.
fn unstage_named(snapshot: &RepositorySnapshot, path: &str) -> Result<GitOperation, String> {
    let place = snapshot.named_place(path)?;
    let paths = snapshot.files_at(ChangeSection::Staged, place.as_ref());
    if paths.is_empty() { Err(format!("Nothing is staged at {path}.")) } else { Ok(GitOperation::Unstage { paths }) }
}

/// Returns the operation that unstages the files under the row of Staged Changes with the path `selected`, or all of Staged Changes when it is the
/// repository row.
fn unstage_selected(snapshot: &RepositorySnapshot, selected: Option<&SelectedPath>) -> Result<Vec<RepositoryPath>, String> {
    let place = selected.ok_or_else(|| "No row is selected in Staged Changes.".to_owned())?;
    let paths = snapshot.files_at(ChangeSection::Staged, place.place());
    if paths.is_empty() {
        return Err(format!("Nothing is staged at {}.", selected_place_name(place)));
    }
    Ok(paths)
}

/// Returns the path of `selected` as a sentence names it: the top folder for the repository row.
fn selected_place_name(selected: &SelectedPath) -> String {
    match selected {
        SelectedPath::Repository => "the repository".to_owned(),
        SelectedPath::At(path) => path.to_shown_text(),
    }
}

/// Returns whether an operation of `kind` is in progress in the repository `snapshot`.
fn is_in_progress(snapshot: &RepositorySnapshot, kind: OngoingOperationKind) -> bool {
    snapshot.ongoing_operation.as_ref().is_some_and(|operation| operation.kind == kind)
}

/// Returns the argument `name`, which is called `description`, without the spaces around it.
fn identity_part(arguments: &CommandArguments, name: &str, description: &str) -> Result<String, String> {
    identity_text(arguments.get(name).unwrap_or_default(), description)
}

/// Returns the scope that the `scope` argument of `arguments` names, which is all repositories when it is left out.
fn identity_scope_argument(arguments: &CommandArguments) -> Result<IdentityScope, String> {
    match arguments.get("scope") {
        None => Ok(IdentityScope::AllRepositories),
        Some(value) => identity_scope_from_text(value),
    }
}

/// Returns the scope that `text` names.
///
/// # Errors
///
/// Returns what to type instead, in a sentence.
pub(crate) fn identity_scope_from_text(text: &str) -> Result<IdentityScope, String> {
    IdentityScope::parse(text).ok_or_else(|| format!("{text} is not a place where Git keeps the name and e-mail address. Use all or repository."))
}
