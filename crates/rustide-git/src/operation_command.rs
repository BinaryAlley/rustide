//! The [`OperationCommand`] type.

use std::sync::Arc;

use rustide_commands::{AgentAccess, Command, CommandArguments, CommandId, CommandParameter, ParameterKind, PermissionNeed};
use rustide_editor_view::DIFFERENCE_ARGUMENTS;
use rustide_user_interface::{DELETE_FILES, DISCARD_UNSAVED_WORK, PUSH as PUSH_PERMISSION};

use crate::{
    AcceptedMerge, BranchList, BranchReference, COMMIT, ChangeKind, ChangeSection, ChangedFile, CommitScope, ConflictSide, GitOperation, IdentityScope,
    IndexPart, OngoingOperationKind, RepositoryPath, RepositorySnapshot, ResetMode, Stash, StashApplyMode, StashKind,
    branch_name::name_rules_problem,
    changes_filter::ChangesFilter,
    changes_selection::{SelectedPath, SelectedRows},
    commit_messages::committed_text,
    git_commands::NEEDS_COMMIT,
    git_operation::local_branch_argument,
    history_questions::is_commit_id_or_prefix,
    identity_form::identity_text,
    ignore_rules::{extension_pattern, path_pattern},
    named_places::NamedPlaces,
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

/// The remote that an operation on a server uses; without it, Git's configuration chooses one (GITREMOTE-031, GITREMOTE-041).
const REMOTE: &[CommandParameter] = &[CommandParameter {
    name: "remote",
    description: "The name of the remote; the one Git's configuration chooses when left out.",
    kind: ParameterKind::Text,
    is_required: false,
}];

/// The name and addresses of a remote, which `git.add-remote` takes to add one; without them the dialog opens (GITREMOTE-060).
const ADD_REMOTE: &[CommandParameter] = &[
    CommandParameter {
        name: "remote",
        description: "The name of the remote; without it the Manage Remotes dialog opens to add one.",
        kind: ParameterKind::Text,
        is_required: false,
    },
    CommandParameter { name: "address", description: "The address to fetch from.", kind: ParameterKind::Text, is_required: false },
    CommandParameter {
        name: "push-address",
        description: "The address to push to; the fetch address when left out.",
        kind: ParameterKind::Text,
        is_required: false,
    },
];

/// The name and addresses of a remote, which `git.edit-remote` takes to change one; without the address the dialog opens (GITREMOTE-060).
const EDIT_REMOTE: &[CommandParameter] = &[
    CommandParameter {
        name: "remote",
        description: "The name of the remote to change; without it the Manage Remotes dialog opens to edit the chosen one.",
        kind: ParameterKind::Text,
        is_required: false,
    },
    CommandParameter { name: "address", description: "The address to fetch from.", kind: ParameterKind::Text, is_required: false },
    CommandParameter {
        name: "push-address",
        description: "The address to push to; the fetch address when left out.",
        kind: ParameterKind::Text,
        is_required: false,
    },
    CommandParameter {
        name: "name",
        description: "The new name of the remote; its present name when left out.",
        kind: ParameterKind::Text,
        is_required: false,
    },
];

/// The name of a remote, which `git.remove-remote` takes to remove it (GITREMOTE-060).
const REMOVE_REMOTE: &[CommandParameter] = &[
    CommandParameter {
        name: "remote",
        description: "The name of the remote to remove; without it the Manage Remotes dialog opens to remove the chosen one.",
        kind: ParameterKind::Text,
        is_required: false,
    },
    CommandParameter {
        name: "address",
        description: "Unused; the remote's address for the commands that take the three fields of a remote.",
        kind: ParameterKind::Text,
        is_required: false,
    },
    CommandParameter {
        name: "push-address",
        description: "Unused; the remote's pushing address for the commands that take the three fields of a remote.",
        kind: ParameterKind::Text,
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

/// The stash that a command acts on, by its commit (GITSTASH-025).
const STASH: &[CommandParameter] = &[CommandParameter {
    name: "stash",
    description: "The commit id of the stash; the selected stash row when left out.",
    kind: ParameterKind::Text,
    is_required: false,
}];

/// The key context in which the Delete key drops the selected stash (GITSTASH-020).
pub(crate) const STASHES_KEY_CONTEXT: &str = "GitStashes";

/// The branch that a command acts on, named as the picker shows it (GITBRANCH-070).
pub(crate) const BRANCH: &[CommandParameter] = &[CommandParameter {
    name: "branch",
    description: "The branch as the picker shows it: its name, or the remote's name before it, such as origin/main. A short name means the local branch first; refs/heads/... and refs/remotes/... name exactly one.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// The commit that a command of the Git Repository window acts on.
const COMMIT_ARGUMENT: &[CommandParameter] = &[CommandParameter {
    name: "commit",
    description: "The whole or short id of the commit, or another name that Git resolves to a commit.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// The arguments of `git.new-branch`, all optional: without `name` the dialog opens (GITBRANCH-070).
pub(crate) const NEW_BRANCH: &[CommandParameter] = &[
    CommandParameter { name: "name", description: "The new branch's name; without it the dialog opens.", kind: ParameterKind::Text, is_required: false },
    CommandParameter {
        name: "based-on",
        description: "The branch it starts at, as the picker shows it, or whole, such as refs/remotes/origin/main or refs/tags/v1; the current branch when left out.",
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

/// The commit that a branch is reset to and what happens to changes in files.
const RESET_ARGUMENTS: &[CommandParameter] = &[
    CommandParameter { name: "commit", description: "The commit the branch is moved to.", kind: ParameterKind::Text, is_required: true },
    CommandParameter {
        name: "mode",
        description: "keep-changes leaves the files as they are; delete-changes puts them back to the commit.",
        kind: ParameterKind::Text,
        is_required: true,
    },
];

/// The commits to squash, oldest first, and the message of the commit that replaces them.
const SQUASH_ARGUMENTS: &[CommandParameter] = &[
    CommandParameter {
        name: "commits",
        description: "The ids of the commits to squash, oldest first, separated by spaces or commas. They have to follow each other and end at the newest commit of the branch.",
        kind: ParameterKind::Text,
        is_required: true,
    },
    CommandParameter { name: "message", description: "The message of the new commit.", kind: ParameterKind::Text, is_required: true },
];

/// The name, commit and optional message of a new tag.
const NEW_TAG_ARGUMENTS: &[CommandParameter] = &[
    CommandParameter { name: "tag", description: "The name of the tag.", kind: ParameterKind::Text, is_required: true },
    CommandParameter { name: "commit", description: "The commit the tag points at.", kind: ParameterKind::Text, is_required: true },
    CommandParameter {
        name: "message",
        description: "The tag's message; a tag without one is a lightweight tag.",
        kind: ParameterKind::Text,
        is_required: false,
    },
];

/// The arguments of `git.rename-branch`: the branch, and its new name, without which the dialog opens (GITBRANCH-070).
pub(crate) const RENAME_BRANCH: &[CommandParameter] = &[
    CommandParameter { name: "branch", description: "The local branch's name as the picker shows it.", kind: ParameterKind::Text, is_required: true },
    CommandParameter { name: "name", description: "The new name; without it the dialog opens.", kind: ParameterKind::Text, is_required: false },
];

/// The name of a tag.
const TAG_ARGUMENT: &[CommandParameter] =
    &[CommandParameter { name: "tag", description: "The name of the tag.", kind: ParameterKind::Text, is_required: true }];

/// The name of a local branch.
const BRANCH_ARGUMENT: &[CommandParameter] =
    &[CommandParameter { name: "branch", description: "The name of the local branch.", kind: ParameterKind::Text, is_required: true }];

/// The commit whose message is replaced and the new message.
const AMEND_MESSAGE_ARGUMENTS: &[CommandParameter] = &[
    CommandParameter {
        name: "commit",
        description: "The newest commit of the branch, whose message is replaced.",
        kind: ParameterKind::Text,
        is_required: true,
    },
    CommandParameter { name: "message", description: "The new message of the commit.", kind: ParameterKind::Text, is_required: true },
];

/// What agents need for a command that changes `.gitignore`, which is harmless while that file is open in the editor (ADR 0006).
const EDITS_GITIGNORE: AgentAccess =
    AgentAccess::DependsOnState { explanation: "It needs the permission Change Closed Files unless .gitignore is open in the editor." };

/// What agents need for a command that pushes to a server (GITBASE-087).
const NEEDS_PUSH: AgentAccess = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&PUSH_PERMISSION)]);

/// What agents need for a command that pulls from a server (GITBASE-087).
const NEEDS_PULL: AgentAccess = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&COMMIT)]);

/// What agents need for a command that pulls and pushes (GITBASE-087).
const NEEDS_PULL_AND_PUSH: AgentAccess = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&COMMIT), PermissionNeed::Always(&PUSH_PERMISSION)]);

/// What agents need for a command that replaces a conflicted file: Discard Unsaved Work when it was edited since the conflict arose (GITBASE-087).
const REPLACES_CONFLICTED_FILE: AgentAccess =
    AgentAccess::DependsOnState { explanation: "It needs the permission Discard Unsaved Work when the file was edited since the conflict arose." };

/// What agents need for a command that only the user can run (GITBASE-087, GITBASE-098).
const USER_MANAGES_REMOTES: AgentAccess = AgentAccess::UserOnly { reason: "Only the user can change the remotes of a repository." };

/// What agents need to delete a branch: Push for one on a server, Commit for a local one (GITBASE-087).
const DELETE_BRANCH_ACCESS: AgentAccess =
    AgentAccess::DependsOnState { explanation: "It needs the permission Push for a branch on a server, and the permission Commit for a local branch." };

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
    /// Decides which places the one may name on whose behalf the command runs. The commands that name a file or a folder get it from here (GITBASE-085).
    pub(crate) places: &'a NamedPlaces<'a>,
    /// The lines that a command acts on that stages or unstages a difference.
    pub(crate) part: Option<Arc<IndexPart>>,
    /// The result of the merge editor in the active tab, for the command that accepts it.
    pub(crate) merge: Option<Arc<AcceptedMerge>>,
}

/// A command that starts an operation (GITCHANGES-090, GITBASE-096, GITREMOTE-070, GITCONFLICT-050).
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
    /// Stages a difference of the active comparison, or lines of it (COMPARE-080).
    StageDifference,
    /// Unstages a difference of the active comparison, or lines of it (COMPARE-081).
    UnstageDifference,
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
    /// Fetches from a remote (GITREMOTE-030).
    Fetch,
    /// Pulls from a remote (GITREMOTE-032).
    Pull,
    /// Pushes to a remote (GITREMOTE-040).
    Push,
    /// Pushes the tags to a remote (GITREMOTE-046).
    PushTags,
    /// Syncs with a remote (GITREMOTE-050).
    Sync,
    /// Force pushes to a remote (GITREMOTE-044).
    ForcePush,
    /// Commits and then pushes (GITCHANGES-039).
    CommitAndPush,
    /// Commits and then syncs (GITCHANGES-039).
    CommitAndSync,
    /// Aborts the operation in progress (GITCONFLICT-030).
    AbortOperation,
    /// Continues the operation in progress (GITCONFLICT-003, GITCONFLICT-050).
    ContinueOperation,
    /// Skips the commit an operation stopped at (GITCONFLICT-003, GITCONFLICT-050).
    SkipCommit,
    /// Keeps the current side of a file in conflict (GITCONFLICT-022).
    KeepCurrent,
    /// Takes the incoming side of a file in conflict (GITCONFLICT-022).
    TakeIncoming,
    /// Writes the result of the merge editor in the active tab into its file and resolves it (MERGEEDITOR-060).
    AcceptMerge,
    /// Adds a remote (GITREMOTE-060).
    AddRemote,
    /// Changes a remote (GITREMOTE-060).
    EditRemote,
    /// Removes a remote (GITREMOTE-060).
    RemoveRemote,
    /// Deletes a branch on a server (GITBRANCH-053).
    DeleteRemoteBranch,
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
    /// Checks out an existing local branch (GITBRANCH-020).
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
    /// Checks a commit out without a branch (GITBRANCH-033).
    CheckoutCommit,
    /// Makes a new commit that undoes one (GITHISTORY-060).
    RevertCommit,
    /// Moves the current branch to a commit (GITHISTORY-061).
    ResetBranch,
    /// Copies a commit onto the current branch (GITHISTORY-060).
    CherryPickCommit,
    /// Joins commits into one (GITHISTORY-062).
    SquashCommits,
    /// Creates a tag (GITHISTORY-060).
    NewTag,
    /// Deletes a tag (GITHISTORY-064).
    DeleteTag,
    /// Pushes a tag to the server (GITHISTORY-014).
    PushTag,
    /// Stops a branch following one on the server (GITBRANCH-011).
    UnsetUpstream,
    /// Replaces the message of the newest commit (GITHISTORY-051).
    AmendMessage,
    /// Moves the branch back after a reset, a squash or an amend (GITHISTORY-063).
    UndoBranchChange,
}

impl OperationCommand {
    /// Every command.
    pub(crate) const ALL: [Self; 52] = [
        Self::Stage,
        Self::StageAll,
        Self::Unstage,
        Self::UnstageAll,
        Self::StageDifference,
        Self::UnstageDifference,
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
        Self::Fetch,
        Self::Pull,
        Self::Push,
        Self::PushTags,
        Self::Sync,
        Self::ForcePush,
        Self::CommitAndPush,
        Self::CommitAndSync,
        Self::AbortOperation,
        Self::ContinueOperation,
        Self::SkipCommit,
        Self::KeepCurrent,
        Self::TakeIncoming,
        Self::AcceptMerge,
        Self::AddRemote,
        Self::EditRemote,
        Self::RemoveRemote,
        Self::CheckoutCommit,
        Self::RevertCommit,
        Self::ResetBranch,
        Self::CherryPickCommit,
        Self::SquashCommits,
        Self::NewTag,
        Self::DeleteTag,
        Self::PushTag,
        Self::UnsetUpstream,
        Self::AmendMessage,
        Self::UndoBranchChange,
    ];

    /// Returns the command as it is registered.
    pub(crate) fn command(self) -> Command {
        let (id, label, parameters, agent_access) = self.definition();
        let command = Command::new(CommandId::new(id), label).with_parameters(parameters).with_agent_access(agent_access);
        match self {
            Self::CommitAll | Self::CommitStaged => command.with_shortcut("Ctrl+Enter").with_icon("commit"),
            Self::CommitAndPush | Self::CommitAndSync => command.with_icon("commit"),
            Self::UndoChanges | Self::UndoBranchChange => command.with_icon("undo"),
            Self::DeleteChangedFile | Self::DeleteBranch => command.with_icon("remove"),
            Self::StashAll | Self::StashAllKeepStaged => command.with_icon("stash"),
            Self::DropStash => command.with_icon("remove").with_shortcut("Delete").with_shortcut_context(STASHES_KEY_CONTEXT),
            Self::NewBranch => command.with_icon("new-branch"),
            Self::RenameBranch => command.with_icon("rename"),
            Self::NewTag => command.with_icon("tag"),
            Self::Fetch => command.with_icon("fetch"),
            Self::Pull => command.with_icon("pull"),
            Self::Push | Self::PushTag => command.with_icon("push"),
            Self::Sync => command.with_icon("sync"),
            Self::StageDifference => command.with_icon("stage"),
            Self::UnstageDifference => command.with_icon("unstage"),
            Self::Stage
            | Self::StageAll
            | Self::Unstage
            | Self::UnstageAll
            | Self::SetIdentity
            | Self::IgnoreAndUntrack
            | Self::IgnoreFile
            | Self::IgnoreExtension
            | Self::StageRename
            | Self::PushTags
            | Self::ForcePush
            | Self::AbortOperation
            | Self::ContinueOperation
            | Self::SkipCommit
            | Self::KeepCurrent
            | Self::TakeIncoming
            | Self::AcceptMerge
            | Self::AddRemote
            | Self::EditRemote
            | Self::RemoveRemote
            | Self::DeleteRemoteBranch
            | Self::ApplyStash
            | Self::PopStash
            | Self::DropAllStashes
            | Self::RestoreDroppedStash
            | Self::MergeBranch
            | Self::RebaseBranch
            | Self::CheckoutBranch
            | Self::CheckoutRemoteBranch
            | Self::RestoreBranch
            | Self::CheckoutCommit
            | Self::RevertCommit
            | Self::ResetBranch
            | Self::CherryPickCommit
            | Self::SquashCommits
            | Self::DeleteTag
            | Self::UnsetUpstream
            | Self::AmendMessage => command,
        }
    }

    /// Returns the id, label, parameters and agent access of the command as it is registered.
    #[expect(clippy::too_many_lines, reason = "the table of every command's id, label, arguments and permissions is read in one place")]
    fn definition(self) -> (&'static str, &'static str, &'static [CommandParameter], AgentAccess) {
        match self {
            Self::Stage => ("git.stage", "Stage", PATH, AgentAccess::Harmless),
            Self::StageAll => ("git.stage-all", "Stage All", NOTHING, AgentAccess::Harmless),
            Self::Unstage => ("git.unstage", "Unstage", PATH, AgentAccess::Harmless),
            Self::UnstageAll => ("git.unstage-all", "Unstage All", NOTHING, AgentAccess::Harmless),
            Self::StageDifference => ("git.stage-difference", "Stage Change", DIFFERENCE_ARGUMENTS, AgentAccess::Harmless),
            Self::UnstageDifference => ("git.unstage-difference", "Unstage Change", DIFFERENCE_ARGUMENTS, AgentAccess::Harmless),
            Self::CommitAll => ("git.commit-all", "Commit All", NOTHING, NEEDS_COMMIT),
            Self::CommitStaged => ("git.commit-staged", "Commit Staged", NOTHING, NEEDS_COMMIT),
            Self::SetIdentity => ("git.set-identity", "Set Name and E-mail Address", IDENTITY, NEEDS_COMMIT),
            Self::UndoChanges => ("git.undo-changes", "Undo Changes", PATH, AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&DISCARD_UNSAVED_WORK)])),
            Self::IgnoreAndUntrack => ("git.ignore-and-untrack", "Ignore and Untrack item", PATH, EDITS_GITIGNORE),
            Self::IgnoreFile => ("git.ignore-file", "Ignore this local item", PATH, EDITS_GITIGNORE),
            Self::IgnoreExtension => ("git.ignore-extension", "Ignore this extension", PATH_AND_PATTERN, EDITS_GITIGNORE),
            Self::DeleteChangedFile => ("git.delete-changed-file", "Delete", PATH, AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&DELETE_FILES)])),
            Self::StageRename => ("git.stage-rename", "Stage the Rename", STAGE_RENAME_PATHS, AgentAccess::Harmless),
            Self::Fetch => ("git.fetch", "Fetch", REMOTE, AgentAccess::Harmless),
            Self::Pull => ("git.pull", "Pull", REMOTE, NEEDS_PULL),
            Self::Push => ("git.push", "Push", REMOTE, NEEDS_PUSH),
            Self::PushTags => ("git.push-tags", "Push All Tags (--tags)", REMOTE, NEEDS_PUSH),
            Self::Sync => ("git.sync", "Sync (Pull then Push)", REMOTE, NEEDS_PULL_AND_PUSH),
            Self::ForcePush => ("git.force-push", "Force Push", REMOTE, NEEDS_PUSH),
            Self::CommitAndPush => ("git.commit-and-push", "Commit All and Push", NOTHING, NEEDS_PULL_AND_PUSH),
            Self::CommitAndSync => ("git.commit-and-sync", "Commit All and Sync", NOTHING, NEEDS_PULL_AND_PUSH),
            Self::AbortOperation => ("git.abort-operation", "Abort", NOTHING, NEEDS_COMMIT),
            Self::ContinueOperation => ("git.continue-operation", "Continue", NOTHING, NEEDS_COMMIT),
            Self::SkipCommit => ("git.skip-commit", "Skip", NOTHING, NEEDS_COMMIT),
            Self::KeepCurrent => ("git.keep-current", "Keep Current (Local)", PATH, REPLACES_CONFLICTED_FILE),
            Self::TakeIncoming => ("git.take-incoming", "Take Incoming (Remote)", PATH, REPLACES_CONFLICTED_FILE),
            Self::AcceptMerge => ("git.accept-merge", "Accept Merge", NOTHING, AgentAccess::Harmless),
            Self::AddRemote => ("git.add-remote", "Add Remote", ADD_REMOTE, USER_MANAGES_REMOTES),
            Self::EditRemote => ("git.edit-remote", "Edit Remote", EDIT_REMOTE, USER_MANAGES_REMOTES),
            Self::RemoveRemote => ("git.remove-remote", "Remove Remote", REMOVE_REMOTE, USER_MANAGES_REMOTES),
            Self::DeleteRemoteBranch | Self::DeleteBranch => ("git.delete-branch", "Delete Branch", BRANCH, DELETE_BRANCH_ACCESS),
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
            Self::RestoreBranch => ("git.restore-deleted-branch", "Restore Deleted Branch", NOTHING, AgentAccess::Harmless),
            Self::CheckoutCommit => {
                ("git.checkout-commit", "Checkout (--detach)", COMMIT_ARGUMENT, AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&DISCARD_UNSAVED_WORK)]))
            }
            Self::RevertCommit => ("git.revert-commit", "Revert", COMMIT_ARGUMENT, NEEDS_COMMIT),
            Self::ResetBranch => ("git.reset-branch", "Reset Branch", RESET_ARGUMENTS, NEEDS_COMMIT),
            Self::CherryPickCommit => ("git.cherry-pick-commit", "Cherry-Pick", COMMIT_ARGUMENT, NEEDS_COMMIT),
            Self::SquashCommits => ("git.squash-commits", "Squash Commits...", SQUASH_ARGUMENTS, NEEDS_COMMIT),
            Self::NewTag => ("git.new-tag", "New Tag...", NEW_TAG_ARGUMENTS, NEEDS_COMMIT),
            Self::DeleteTag => ("git.delete-tag", "Delete Tag", TAG_ARGUMENT, NEEDS_COMMIT),
            Self::PushTag => {
                ("git.push-tag", "Push Tag", TAG_ARGUMENT, AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&rustide_user_interface::PUSH)]))
            }
            Self::UnsetUpstream => ("git.unset-upstream-branch", "Unset Upstream Branch", BRANCH_ARGUMENT, NEEDS_COMMIT),
            Self::AmendMessage => ("git.amend-commit-message", "Amend", AMEND_MESSAGE_ARGUMENTS, NEEDS_COMMIT),
            Self::UndoBranchChange => ("git.undo-branch-change", "Undo", COMMIT_ARGUMENT, NEEDS_COMMIT),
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
            Self::Stage | Self::StageAll | Self::StageRename | Self::StageDifference => OperationKind::Stage,
            Self::Unstage | Self::UnstageAll | Self::UnstageDifference => OperationKind::Unstage,
            Self::CommitAll | Self::CommitStaged => OperationKind::Commit,
            Self::SetIdentity => OperationKind::SetIdentity,
            Self::UndoChanges => OperationKind::UndoChanges,
            Self::IgnoreAndUntrack | Self::IgnoreFile | Self::IgnoreExtension => OperationKind::Ignore,
            Self::DeleteChangedFile => OperationKind::DeleteFile,
            Self::Fetch => OperationKind::Fetch,
            Self::Pull => OperationKind::Pull,
            Self::Push => OperationKind::Push,
            Self::PushTags => OperationKind::PushTags,
            Self::Sync => OperationKind::Sync,
            Self::ForcePush => OperationKind::ForcePush,
            Self::CommitAndPush => OperationKind::CommitAndPush,
            Self::CommitAndSync => OperationKind::CommitAndSync,
            Self::AbortOperation => OperationKind::AbortOperation,
            Self::ContinueOperation => OperationKind::ContinueOperation,
            Self::SkipCommit => OperationKind::SkipCommit,
            Self::KeepCurrent | Self::TakeIncoming => OperationKind::ResolveConflict,
            Self::AcceptMerge => OperationKind::AcceptMerge,
            Self::AddRemote => OperationKind::AddRemote,
            Self::EditRemote => OperationKind::EditRemote,
            Self::RemoveRemote => OperationKind::RemoveRemote,
            Self::DeleteRemoteBranch => OperationKind::DeleteRemoteBranch,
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
            Self::CheckoutCommit => OperationKind::CheckoutCommit,
            Self::RevertCommit => OperationKind::RevertCommit,
            Self::ResetBranch => OperationKind::ResetBranch,
            Self::CherryPickCommit => OperationKind::CherryPick,
            Self::SquashCommits => OperationKind::Squash,
            Self::NewTag => OperationKind::NewTag,
            Self::DeleteTag => OperationKind::DeleteTag,
            Self::PushTag => OperationKind::PushTag,
            Self::UnsetUpstream => OperationKind::UnsetUpstream,
            Self::AmendMessage => OperationKind::AmendMessage,
            Self::UndoBranchChange => OperationKind::UndoBranchChange,
        }
    }

    /// Returns why it has nothing to do in a repository with the state `state`, when it has not (GITCHANGES-035). `includes_new_files` says
    /// whether Commit All commits new files (GITCHANGES-036), `is_amend_ticked` whether the Amend check box is ticked (GITCHANGES-072), and
    /// `is_force_push_allowed` whether force push is turned on (GITREMOTE-043).
    #[expect(clippy::too_many_lines, reason = "the checks of every command are read together, from the repository to each command's own")]
    pub(crate) fn problem(
        self,
        state: &RepositoryState,
        includes_new_files: bool,
        is_amend_ticked: bool,
        is_force_push_allowed: bool,
    ) -> Option<OperationProblem> {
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
        if let Some(problem) = self.remote_problem(snapshot, counts, is_force_push_allowed) {
            return Some(problem);
        }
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
            Self::CommitAndPush | Self::CommitAndSync => self.commit_and_push_problem(state, snapshot, includes_new_files, is_amend_ticked),
            Self::Stage
            | Self::StageAll
            | Self::Unstage
            | Self::UnstageAll
            | Self::StageDifference
            | Self::UnstageDifference
            | Self::SetIdentity
            | Self::UndoChanges
            | Self::IgnoreAndUntrack
            | Self::IgnoreFile
            | Self::IgnoreExtension
            | Self::DeleteChangedFile
            | Self::StageRename
            | Self::CommitAll
            | Self::CommitStaged
            | Self::Fetch
            | Self::Pull
            | Self::Push
            | Self::PushTags
            | Self::Sync
            | Self::ForcePush
            | Self::AbortOperation
            | Self::ContinueOperation
            | Self::SkipCommit
            | Self::KeepCurrent
            | Self::TakeIncoming
            | Self::AcceptMerge
            | Self::AddRemote
            | Self::EditRemote
            | Self::RemoveRemote
            | Self::DeleteRemoteBranch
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
            | Self::RestoreBranch
            | Self::CheckoutCommit
            | Self::RevertCommit
            | Self::ResetBranch
            | Self::CherryPickCommit
            | Self::SquashCommits
            | Self::NewTag
            | Self::DeleteTag
            | Self::PushTag
            | Self::UnsetUpstream
            | Self::AmendMessage
            | Self::UndoBranchChange => None,
        }
    }

    /// Returns why a commit command cannot run now, if it cannot (GITCHANGES-035, GITCHANGES-036, GITCHANGES-072).
    fn commit_problem(self, snapshot: &RepositorySnapshot, counts: FileCounts, includes_new_files: bool, is_amend_ticked: bool) -> Option<OperationProblem> {
        let is_amend = is_amend_ticked && snapshot.commit.is_some() && snapshot.ongoing_operation.is_none();
        let is_commit = matches!(self, Self::CommitAll | Self::CommitStaged);
        if is_commit && is_in_progress(snapshot, OngoingOperationKind::Rebase) {
            return Some(OperationProblem::other("A rebase is in progress. Continue or abort it first."));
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
        let needs_no_ongoing = matches!(
            self,
            Self::CheckoutCommit
                | Self::RevertCommit
                | Self::ResetBranch
                | Self::CherryPickCommit
                | Self::SquashCommits
                | Self::AmendMessage
                | Self::UndoBranchChange
        );
        if needs_no_ongoing && snapshot.ongoing_operation.is_some() {
            return Some(OperationProblem::other("A merge or the like is in progress. Finish it or abort it first."));
        }
        if matches!(self, Self::RevertCommit | Self::ResetBranch | Self::SquashCommits | Self::AmendMessage | Self::UndoBranchChange)
            && snapshot.commit.is_none()
        {
            return Some(OperationProblem::other("This repository has no commits yet."));
        }
        None
    }

    /// Returns why a command that exchanges commits with a server cannot run now, if it cannot (GITREMOTE-010, GITREMOTE-043, GITREMOTE-044,
    /// GITCONFLICT-004).
    #[expect(clippy::too_many_lines, reason = "the checks of every command that talks to a server are read together")]
    fn remote_problem(self, snapshot: &RepositorySnapshot, counts: FileCounts, is_force_push_allowed: bool) -> Option<OperationProblem> {
        let has_remote = !snapshot.remotes.is_empty();
        let ongoing = snapshot.ongoing_operation.is_some();
        match self {
            Self::Fetch | Self::PushTags | Self::DeleteRemoteBranch => remote_ready(has_remote, ongoing),
            Self::Pull | Self::Sync => remote_ready(has_remote, ongoing)
                .or_else(|| branch_ready(snapshot))
                .or_else(|| (!snapshot.follows_server_branch()).then(|| OperationProblem::other("The branch follows no branch on a server."))),
            Self::ForcePush if !is_force_push_allowed => Some(OperationProblem::other("Force push is turned off. Turn on git.allow-force-push to use it.")),
            Self::Push | Self::ForcePush => remote_ready(has_remote, ongoing).or_else(|| branch_ready(snapshot)),
            Self::AbortOperation => (!ongoing).then(|| OperationProblem::other("No merge or rebase is in progress.")),
            Self::ContinueOperation => match snapshot.ongoing_operation.as_ref().map(|operation| operation.kind) {
                None => Some(OperationProblem::other("No merge or rebase is in progress.")),
                Some(OngoingOperationKind::Merge) => Some(OperationProblem::other("A merge is finished by committing, not by continuing.")),
                Some(OngoingOperationKind::Rebase | OngoingOperationKind::CherryPick | OngoingOperationKind::Revert) => {
                    (counts.unmerged > 0).then(|| OperationProblem::other("Some files are in conflict. Solve the conflicts and stage these files first."))
                }
            },
            Self::SkipCommit => match snapshot.ongoing_operation.as_ref().map(|operation| operation.kind) {
                None => Some(OperationProblem::other("No merge or rebase is in progress.")),
                Some(OngoingOperationKind::Merge) => Some(OperationProblem::other("A merge has no commit to skip.")),
                Some(OngoingOperationKind::Rebase | OngoingOperationKind::CherryPick | OngoingOperationKind::Revert) => None,
            },
            Self::KeepCurrent | Self::TakeIncoming | Self::AcceptMerge => {
                (counts.unmerged == 0).then(|| OperationProblem::other("There are no files in conflict."))
            }
            Self::Stage
            | Self::StageAll
            | Self::Unstage
            | Self::UnstageAll
            | Self::StageDifference
            | Self::UnstageDifference
            | Self::CommitAll
            | Self::CommitStaged
            | Self::SetIdentity
            | Self::UndoChanges
            | Self::IgnoreAndUntrack
            | Self::IgnoreFile
            | Self::IgnoreExtension
            | Self::DeleteChangedFile
            | Self::StageRename
            | Self::CommitAndPush
            | Self::CommitAndSync
            | Self::AddRemote
            | Self::EditRemote
            | Self::RemoveRemote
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
            | Self::RestoreBranch
            | Self::CheckoutCommit
            | Self::RevertCommit
            | Self::ResetBranch
            | Self::CherryPickCommit
            | Self::SquashCommits
            | Self::NewTag
            | Self::DeleteTag
            | Self::PushTag
            | Self::UnsetUpstream
            | Self::AmendMessage
            | Self::UndoBranchChange => None,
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

    /// Returns why `git.commit-and-push` or `git.commit-and-sync` cannot run now, if it cannot (GITCHANGES-039).
    fn commit_and_push_problem(
        self,
        state: &RepositoryState,
        snapshot: &RepositorySnapshot,
        includes_new_files: bool,
        is_amend_ticked: bool,
    ) -> Option<OperationProblem> {
        if snapshot.ongoing_operation.is_some() {
            return Some(OperationProblem::other("A merge or the like is in progress."));
        }
        let base = if state.should_commit_staged() { Self::CommitStaged } else { Self::CommitAll };
        if let Some(problem) = base.problem(state, includes_new_files, is_amend_ticked, false) {
            return Some(problem);
        }
        if snapshot.remotes.is_empty() {
            return Some(OperationProblem::other("The repository has no remote."));
        }
        if snapshot.branch.is_none() {
            return Some(OperationProblem::other("No branch is checked out."));
        }
        if matches!(self, Self::CommitAndSync) && !snapshot.follows_server_branch() {
            return Some(OperationProblem::other("The branch follows no branch on a server."));
        }
        None
    }

    /// Returns the operation that the command starts in the repository `snapshot` with `arguments`.
    ///
    /// # Errors
    ///
    /// Returns why the arguments name nothing it can act on, in a sentence.
    #[expect(clippy::too_many_lines, reason = "the operation of every command is built from its arguments in one place, which reads best in order")]
    pub(crate) fn operation(self, snapshot: &RepositorySnapshot, arguments: &CommandArguments, context: OperationContext<'_>) -> Result<GitOperation, String> {
        let OperationContext {
            message,
            includes_new_files,
            selected,
            filter,
            is_amend_ticked,
            stash_message,
            selected_stash,
            dropped_stash,
            commits_after_merge,
            places,
            part,
            merge,
        } = context;
        let path = arguments.get("path");
        let filter = (!filter.is_empty()).then(|| ChangesFilter::new(filter));
        match self {
            Self::Stage => stage_operation(places, path, selected),
            Self::StageAll => stage_all_operation(snapshot, filter.as_ref()),
            Self::Unstage => unstage_operation(places, path, selected),
            Self::UnstageAll => unstage_all_operation(snapshot, filter.as_ref()),
            Self::StageDifference => named_part(places, part).map(|part| GitOperation::StagePart { part }),
            Self::UnstageDifference => named_part(places, part).map(|part| GitOperation::UnstagePart { part }),
            Self::CommitAll => Ok(commit_all_operation(snapshot, message, includes_new_files, is_amend_ticked)),
            Self::CommitStaged => Ok(commit_staged_operation(snapshot, message, is_amend_ticked)),
            Self::SetIdentity => set_identity_operation(arguments),
            Self::UndoChanges => undo_changes_operation(places, path, selected),
            Self::IgnoreAndUntrack => ignore_operation(places, path, selected, true),
            Self::IgnoreFile => ignore_operation(places, path, selected, false),
            Self::IgnoreExtension => ignore_extension_operation(places, path, selected, arguments),
            Self::DeleteChangedFile => delete_changed_file_operation(places, path, selected),
            Self::StageRename => stage_rename(places, arguments),
            Self::Fetch => fetch_operation(snapshot, arguments),
            Self::Pull => pull_operation(snapshot, arguments),
            Self::Push => push_operation(snapshot, arguments),
            Self::PushTags => push_tags_operation(snapshot, arguments),
            Self::Sync => sync_operation(snapshot, arguments),
            Self::ForcePush => force_push_operation(snapshot, arguments),
            Self::CommitAndPush => commit_and_push_operation(snapshot, arguments, message, includes_new_files, is_amend_ticked),
            Self::CommitAndSync => commit_and_sync_operation(snapshot, arguments, message, includes_new_files, is_amend_ticked),
            Self::AbortOperation => abort_operation(snapshot),
            Self::ContinueOperation => continue_operation(snapshot),
            Self::SkipCommit => skip_commit_operation(snapshot),
            Self::KeepCurrent => resolve_conflict_operation(places, path, selected, ConflictSide::Current),
            Self::TakeIncoming => resolve_conflict_operation(places, path, selected, ConflictSide::Incoming),
            Self::AcceptMerge => named_merge(places, merge).map(|merge| GitOperation::AcceptMerge { merge }),
            Self::AddRemote => add_remote_operation(arguments),
            Self::EditRemote => edit_remote_operation(snapshot, arguments),
            Self::RemoveRemote => remove_remote_operation(snapshot, arguments),
            Self::DeleteRemoteBranch => delete_remote_branch_operation(snapshot, arguments),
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
                if snapshot.branch.is_none() {
                    return Err("No branch is checked out, so there is nothing to merge into.".to_owned());
                }
                if snapshot.is_current_branch(&branch) {
                    return Err("A branch cannot be merged into itself.".to_owned());
                }
                Ok(GitOperation::Merge { branch, is_commit_made: commits_after_merge })
            }
            Self::RebaseBranch => {
                let branch = branch_argument(arguments)?;
                if snapshot.branch.is_none() {
                    return Err("No branch is checked out, so there is nothing to rebase.".to_owned());
                }
                if snapshot.is_current_branch(&branch) {
                    return Err("A branch cannot be rebased onto itself.".to_owned());
                }
                Ok(GitOperation::Rebase { branch })
            }
            Self::CheckoutBranch => branch_argument(arguments).map(|branch| GitOperation::CheckoutBranch { branch }),
            Self::CheckoutRemoteBranch => checkout_remote_branch_operation(arguments),
            Self::NewBranch => new_branch_operation(arguments),
            Self::RenameBranch => rename_branch_operation(arguments),
            Self::DeleteBranch => delete_branch_operation(arguments),
            Self::RestoreBranch => restore_branch_operation(arguments),
            Self::CheckoutCommit => Ok(GitOperation::CheckoutCommit { commit: commit_argument(arguments)? }),
            Self::RevertCommit => Ok(GitOperation::RevertCommit { commit: commit_argument(arguments)? }),
            Self::ResetBranch => Ok(GitOperation::ResetBranch { commit: commit_argument(arguments)?, mode: reset_mode_argument(arguments)? }),
            Self::CherryPickCommit => {
                let commit = commit_argument(arguments)?;
                if is_newest_commit(snapshot, &commit) {
                    return Err("The newest commit of the branch cannot be cherry-picked onto itself.".to_owned());
                }
                Ok(GitOperation::CherryPickCommit { commit })
            }
            Self::SquashCommits => squash_operation(arguments),
            Self::NewTag => Ok(GitOperation::NewTag {
                tag: text_argument(arguments, "tag", "The tag")?,
                commit: commit_argument(arguments)?,
                message: arguments.get("message").filter(|given| !given.is_empty()).map(str::to_owned),
            }),
            Self::DeleteTag => Ok(GitOperation::DeleteTag { tag: text_argument(arguments, "tag", "The tag")? }),
            Self::PushTag => Ok(GitOperation::PushTag { tag: text_argument(arguments, "tag", "The tag")? }),
            Self::UnsetUpstream => {
                let branch = text_argument(arguments, "branch", "The branch")?;
                let branch = local_branch_argument(&branch).ok_or_else(|| "Only a local branch follows a branch on the server.".to_owned())?;
                Ok(GitOperation::UnsetUpstream { branch: branch.to_owned() })
            }
            Self::AmendMessage => {
                let commit = commit_argument(arguments)?;
                if !is_newest_commit(snapshot, &commit) {
                    return Err("Only the newest commit of the branch can be amended here.".to_owned());
                }
                let new_message = committed_text(arguments.get("message").unwrap_or_default());
                if new_message.is_empty() {
                    return Err("Type a message for the commit first.".to_owned());
                }
                Ok(GitOperation::AmendMessage { commit, message: new_message })
            }
            Self::UndoBranchChange => Ok(GitOperation::UndoBranchChange { commit: commit_argument(arguments)? }),
        }
    }
}

/// Returns the operation that stages the file or folder that `path` names, or the selected row of Changes.
fn stage_operation(places: &NamedPlaces<'_>, path: Option<&str>, selected: &SelectedRows) -> Result<GitOperation, String> {
    match path {
        Some(path) => stage_named(places, path),
        None => stage_selected(places, selected.changes.as_ref()).map(|paths| GitOperation::Stage { paths }),
    }
}

/// Returns `part` when the file that it is of may be named, also as it is called in the last commit. The comparison can still show that name when Git does not
/// see any more that the file was renamed (COMPARE-105).
fn named_part(places: &NamedPlaces<'_>, part: Option<Arc<IndexPart>>) -> Result<Arc<IndexPart>, String> {
    let part = part.ok_or_else(|| "The active tab shows no comparison.".to_owned())?;
    places.check(Some(&part.path))?;
    places.check(Some(&part.committed_path))?;
    Ok(part)
}

/// Returns `merge` when its file may be named (MERGEEDITOR-071).
fn named_merge(places: &NamedPlaces<'_>, merge: Option<Arc<AcceptedMerge>>) -> Result<Arc<AcceptedMerge>, String> {
    let merge = merge.ok_or_else(|| "The active tab is no merge editor.".to_owned())?;
    places.check(Some(&merge.path))?;
    Ok(merge)
}

/// Returns the operation that stages everything in Changes that `filter` matches.
fn stage_all_operation(snapshot: &RepositorySnapshot, filter: Option<&ChangesFilter>) -> Result<GitOperation, String> {
    let paths = snapshot.files_at_matching(ChangeSection::Changes, None, filter);
    if paths.is_empty() { Err("There are no changes to stage.".to_owned()) } else { Ok(GitOperation::Stage { paths }) }
}

/// Returns the operation that unstages the file or folder that `path` names, or the selected row of Staged Changes.
fn unstage_operation(places: &NamedPlaces<'_>, path: Option<&str>, selected: &SelectedRows) -> Result<GitOperation, String> {
    match path {
        Some(path) => unstage_named(places, path),
        None => unstage_selected(places, selected.staged.as_ref()).map(|paths| GitOperation::Unstage { paths }),
    }
}

/// Returns the operation that unstages everything in Staged Changes that `filter` matches.
fn unstage_all_operation(snapshot: &RepositorySnapshot, filter: Option<&ChangesFilter>) -> Result<GitOperation, String> {
    let paths = snapshot.files_at_matching(ChangeSection::Staged, None, filter);
    if paths.is_empty() { Err("Nothing is staged.".to_owned()) } else { Ok(GitOperation::Unstage { paths }) }
}

/// Returns the operation that commits all changes with `message`, amending the last commit when `is_amend_ticked` applies.
fn commit_all_operation(snapshot: &RepositorySnapshot, message: String, includes_new_files: bool, is_amend_ticked: bool) -> GitOperation {
    let scope = if includes_new_files { CommitScope::AllChanges } else { CommitScope::ChangesToKnownFiles };
    commit_operation(message, scope, is_amend_ticked && snapshot.commit.is_some() && snapshot.ongoing_operation.is_none())
}

/// Returns the operation that commits staged changes with `message`, amending the last commit when `is_amend_ticked` applies.
fn commit_staged_operation(snapshot: &RepositorySnapshot, message: String, is_amend_ticked: bool) -> GitOperation {
    commit_operation(message, CommitScope::Staged, is_amend_ticked && snapshot.commit.is_some() && snapshot.ongoing_operation.is_none())
}

/// Returns the operation that sets the name and e-mail address from `arguments`.
fn set_identity_operation(arguments: &CommandArguments) -> Result<GitOperation, String> {
    Ok(GitOperation::SetIdentity {
        name: identity_part(arguments, "name", "The name")?,
        email: identity_part(arguments, "email", "The e-mail address")?,
        scope: identity_scope_argument(arguments)?,
    })
}

/// Returns the operation that adds a changed file's path to `.gitignore`, and stops tracking it when `untrack` says so. The `.gitignore` it writes has to be
/// one that may be used too (GITBASE-085).
fn ignore_operation(places: &NamedPlaces<'_>, path: Option<&str>, selected: &SelectedRows, untrack: bool) -> Result<GitOperation, String> {
    let (file, _) = changed_file_argument(places, path, selected)?;
    let entries = vec![path_pattern(&file.path)?];
    let operation = GitOperation::Ignore { entries, untrack: untrack.then_some(file.path) };
    places.check_changed_by(&operation)?;
    Ok(operation)
}

/// Returns the operation that ignores the extension from `arguments` or from the changed file. The `.gitignore` it writes has to be one that may be used
/// too (GITBASE-085).
fn ignore_extension_operation(
    places: &NamedPlaces<'_>,
    path: Option<&str>,
    selected: &SelectedRows,
    arguments: &CommandArguments,
) -> Result<GitOperation, String> {
    let operation = GitOperation::Ignore { entries: vec![ignore_extension_pattern(places, path, selected, arguments)?], untrack: None };
    places.check_changed_by(&operation)?;
    Ok(operation)
}

/// Returns the operation that deletes a new changed file.
fn delete_changed_file_operation(places: &NamedPlaces<'_>, path: Option<&str>, selected: &SelectedRows) -> Result<GitOperation, String> {
    let (file, section) = changed_file_argument(places, path, selected)?;
    if section != ChangeSection::Changes || file.kind != ChangeKind::Added {
        return Err(format!("{} is not a new file that Git does not know yet, so it cannot be deleted here.", file.path.to_shown_text()));
    }
    Ok(GitOperation::DeleteFile { path: file.path })
}

/// Returns the checked-out branch of `snapshot`, or a sentence that none is.
fn checked_out_branch(snapshot: &RepositorySnapshot) -> Result<String, String> {
    snapshot.branch.clone().ok_or_else(|| "No branch is checked out.".to_owned())
}

/// Returns the operation that fetches from the remote that `arguments` names or the default one.
fn fetch_operation(snapshot: &RepositorySnapshot, arguments: &CommandArguments) -> Result<GitOperation, String> {
    let remote = chosen_remote_name(snapshot, arguments, RemoteChoice::Fetch)?;
    Ok(GitOperation::Fetch { remote })
}

/// Returns the operation that pulls from the remote that `arguments` names or the default one.
fn pull_operation(snapshot: &RepositorySnapshot, arguments: &CommandArguments) -> Result<GitOperation, String> {
    let remote = chosen_remote_name(snapshot, arguments, RemoteChoice::Fetch)?;
    let branch = checked_out_branch(snapshot)?;
    let upstream_branch = upstream_branch_for(snapshot, &remote, &branch);
    Ok(GitOperation::Pull { remote, upstream_branch })
}

/// Returns the operation that pushes the checked-out branch to the remote that `arguments` names or the default one.
fn push_operation(snapshot: &RepositorySnapshot, arguments: &CommandArguments) -> Result<GitOperation, String> {
    let remote = chosen_remote_name(snapshot, arguments, RemoteChoice::Push)?;
    let branch = checked_out_branch(snapshot)?;
    Ok(GitOperation::Push { remote, branch, set_upstream: !snapshot.follows_server_branch() })
}

/// Returns the operation that pushes all tags to the remote that `arguments` names or the default one.
fn push_tags_operation(snapshot: &RepositorySnapshot, arguments: &CommandArguments) -> Result<GitOperation, String> {
    let remote = chosen_remote_name(snapshot, arguments, RemoteChoice::Push)?;
    Ok(GitOperation::PushTags { remote })
}

/// Returns the operation that force pushes the checked-out branch to the remote that `arguments` names or the default one.
fn force_push_operation(snapshot: &RepositorySnapshot, arguments: &CommandArguments) -> Result<GitOperation, String> {
    let remote = chosen_remote_name(snapshot, arguments, RemoteChoice::Push)?;
    let branch = checked_out_branch(snapshot)?;
    Ok(GitOperation::ForcePush { remote, branch })
}

/// Returns the operation that pulls and then pushes.
fn sync_operation(snapshot: &RepositorySnapshot, arguments: &CommandArguments) -> Result<GitOperation, String> {
    let pull_remote = chosen_remote_name(snapshot, arguments, RemoteChoice::Fetch)?;
    let push_remote = match arguments.get("remote").filter(|name| !name.is_empty()) {
        Some(name) => name.to_owned(),
        None => chosen_remote_name(snapshot, arguments, RemoteChoice::Push)?,
    };
    let branch = checked_out_branch(snapshot)?;
    let upstream_branch = upstream_branch_for(snapshot, &pull_remote, &branch);
    Ok(GitOperation::Sync { pull_remote, upstream_branch, push_remote, branch, set_upstream: !snapshot.follows_server_branch() })
}

/// Returns the operation that commits and then pushes.
fn commit_and_push_operation(
    snapshot: &RepositorySnapshot,
    arguments: &CommandArguments,
    message: String,
    includes_new_files: bool,
    is_amend_ticked: bool,
) -> Result<GitOperation, String> {
    let scope = commit_button_scope(snapshot, includes_new_files);
    let is_amend = is_amend_ticked && snapshot.commit.is_some();
    let remote = chosen_remote_name(snapshot, arguments, RemoteChoice::Push)?;
    let branch = checked_out_branch(snapshot)?;
    Ok(GitOperation::CommitAndPush { message, scope, is_amend, remote, branch, set_upstream: !snapshot.follows_server_branch() })
}

/// Returns the operation that commits and then syncs.
fn commit_and_sync_operation(
    snapshot: &RepositorySnapshot,
    arguments: &CommandArguments,
    message: String,
    includes_new_files: bool,
    is_amend_ticked: bool,
) -> Result<GitOperation, String> {
    let scope = commit_button_scope(snapshot, includes_new_files);
    let is_amend = is_amend_ticked && snapshot.commit.is_some();
    let pull_remote = chosen_remote_name(snapshot, arguments, RemoteChoice::Fetch)?;
    let push_remote = chosen_remote_name(snapshot, arguments, RemoteChoice::Push)?;
    let branch = checked_out_branch(snapshot)?;
    let upstream_branch = upstream_branch_for(snapshot, &pull_remote, &branch);
    Ok(GitOperation::CommitAndSync {
        message,
        scope,
        is_amend,
        pull_remote,
        upstream_branch,
        push_remote,
        branch,
        set_upstream: !snapshot.follows_server_branch(),
    })
}

/// Returns the kind of operation in progress in `snapshot`, or a sentence that none is.
fn ongoing_operation_kind(snapshot: &RepositorySnapshot) -> Result<OngoingOperationKind, String> {
    snapshot.ongoing_operation.as_ref().map(|operation| operation.kind).ok_or_else(|| "No merge or rebase is in progress.".to_owned())
}

/// Returns the operation that aborts the operation in progress.
fn abort_operation(snapshot: &RepositorySnapshot) -> Result<GitOperation, String> {
    Ok(GitOperation::AbortOperation { operation: ongoing_operation_kind(snapshot)? })
}

/// Returns the operation that continues the operation in progress.
fn continue_operation(snapshot: &RepositorySnapshot) -> Result<GitOperation, String> {
    let operation = ongoing_operation_kind(snapshot)?;
    if operation == OngoingOperationKind::Merge {
        return Err("A merge is finished by committing, not by continuing.".to_owned());
    }
    Ok(GitOperation::ContinueOperation { operation })
}

/// Returns the operation that skips the commit that the operation in progress stopped at.
fn skip_commit_operation(snapshot: &RepositorySnapshot) -> Result<GitOperation, String> {
    let operation = ongoing_operation_kind(snapshot)?;
    if operation == OngoingOperationKind::Merge {
        return Err("A merge has no commit to skip.".to_owned());
    }
    Ok(GitOperation::SkipCommit { operation })
}

/// Returns the operation that adds the remote from `arguments`.
fn add_remote_operation(arguments: &CommandArguments) -> Result<GitOperation, String> {
    let name = remote_name_argument(arguments, "remote")?;
    let fetch_address = remote_address_argument(arguments, "address")?;
    let push_address = optional_remote_address(arguments);
    Ok(GitOperation::AddRemote { name, fetch_address, push_address })
}

/// Returns the operation that changes the remote from `arguments`.
fn edit_remote_operation(snapshot: &RepositorySnapshot, arguments: &CommandArguments) -> Result<GitOperation, String> {
    let remote = remote_name_argument(arguments, "remote")?;
    if snapshot.remote(&remote).is_none() {
        return Err(format!("There is no remote called {remote}."));
    }
    let name = arguments.get("name").map(str::trim).filter(|name| !name.is_empty()).map_or_else(|| remote.clone(), str::to_owned);
    let fetch_address = remote_address_argument(arguments, "address")?;
    let push_address = optional_remote_address(arguments);
    Ok(GitOperation::EditRemote { remote, name, fetch_address, push_address })
}

/// Returns the operation that removes the remote from `arguments`.
fn remove_remote_operation(snapshot: &RepositorySnapshot, arguments: &CommandArguments) -> Result<GitOperation, String> {
    let name = remote_name_argument(arguments, "remote")?;
    if snapshot.remote(&name).is_none() {
        return Err(format!("There is no remote called {name}."));
    }
    Ok(GitOperation::RemoveRemote { name })
}

/// Returns the operation that deletes the branch on a server from `arguments`.
fn delete_remote_branch_operation(snapshot: &RepositorySnapshot, arguments: &CommandArguments) -> Result<GitOperation, String> {
    let branch = arguments.get("branch").ok_or_else(|| "The branch is missing.".to_owned())?;
    let Some((remote, branch)) = remote_branch_parts(snapshot, branch) else {
        return Err(format!("{branch} is not a branch of a remote. Only branches on a server can be deleted here."));
    };
    if branch.starts_with('-') {
        return Err(format!("The branch name {branch} cannot begin with a dash."));
    }
    Ok(GitOperation::DeleteRemoteBranch { remote, branch })
}

/// Returns why an operation that needs a remote cannot run while `ongoing` is true or when `has_remote` is false.
fn remote_ready(has_remote: bool, ongoing: bool) -> Option<OperationProblem> {
    if ongoing {
        Some(OperationProblem::other("A merge or the like is in progress."))
    } else if !has_remote {
        Some(OperationProblem::other("The repository has no remote."))
    } else {
        None
    }
}

/// Returns why an operation that needs the checked-out branch cannot run when `snapshot` has none.
fn branch_ready(snapshot: &RepositorySnapshot) -> Option<OperationProblem> {
    snapshot.branch.is_none().then(|| OperationProblem::other("No branch is checked out."))
}

/// Which remote a command chooses when none is named (GITREMOTE-031, GITREMOTE-041).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RemoteChoice {
    /// The remote that Fetch and Pull use.
    Fetch,
    /// The remote that Push uses.
    Push,
}

/// Returns the remote that `arguments` names or, without one, `choice` chooses.
fn chosen_remote_name(snapshot: &RepositorySnapshot, arguments: &CommandArguments, choice: RemoteChoice) -> Result<String, String> {
    if let Some(name) = arguments.get("remote").map(str::trim).filter(|name| !name.is_empty()) {
        if snapshot.remote(name).is_none() {
            return Err(format!("There is no remote called {name}."));
        }
        return Ok(name.to_owned());
    }
    let chosen = match choice {
        RemoteChoice::Fetch => snapshot.chosen_fetch_remote(),
        RemoteChoice::Push => snapshot.chosen_push_remote(),
    };
    chosen.map(|remote| remote.name.clone()).ok_or_else(|| "The repository has no remote that this command could use.".to_owned())
}

/// Returns the branch on `remote` that a pull of the checked-out `branch` brings in (GITREMOTE-032).
fn upstream_branch_for(snapshot: &RepositorySnapshot, remote: &str, branch: &str) -> String {
    if snapshot.followed_remote().is_some_and(|followed| followed.name == remote) {
        snapshot.followed_upstream_branch().unwrap_or(branch).to_owned()
    } else {
        branch.to_owned()
    }
}

/// Returns the scope that the Commit button would commit now (GITCHANGES-034).
fn commit_button_scope(snapshot: &RepositorySnapshot, includes_new_files: bool) -> CommitScope {
    let is_merging = snapshot.ongoing_operation.as_ref().is_some_and(|operation| operation.kind == OngoingOperationKind::Merge);
    let has_staged = snapshot.files.iter().any(|file| file.section == ChangeSection::Staged) || is_merging;
    if has_staged {
        CommitScope::Staged
    } else if includes_new_files {
        CommitScope::AllChanges
    } else {
        CommitScope::ChangesToKnownFiles
    }
}

/// Returns the remote's name from `arguments`, trimmed, or a sentence that it is missing.
fn remote_name_argument(arguments: &CommandArguments, name: &str) -> Result<String, String> {
    arguments.get(name).map(str::trim).filter(|value| !value.is_empty()).map(str::to_owned).ok_or_else(|| "The name of the remote is missing.".to_owned())
}

/// Returns the address from `arguments`, trimmed, or a sentence that it is missing.
fn remote_address_argument(arguments: &CommandArguments, name: &str) -> Result<String, String> {
    arguments.get(name).map(str::trim).filter(|value| !value.is_empty()).map(str::to_owned).ok_or_else(|| "The address of the remote is missing.".to_owned())
}

/// Returns the pushing address from `arguments`, or `None` when it is left out or empty.
fn optional_remote_address(arguments: &CommandArguments) -> Option<String> {
    arguments.get("push-address").map(str::trim).filter(|value| !value.is_empty()).map(str::to_owned)
}

/// Returns the remote and the branch that `branch` names, such as `origin` and `main` for `origin/main`, when `snapshot` knows the remote.
pub(crate) fn remote_branch_parts(snapshot: &RepositorySnapshot, branch: &str) -> Option<(String, String)> {
    snapshot
        .remotes
        .iter()
        .filter_map(|remote| {
            let rest = branch.strip_prefix(remote.name.as_str())?.strip_prefix('/')?;
            (!rest.is_empty()).then(|| (remote.name.clone(), rest.to_owned()))
        })
        .max_by_key(|(remote, _)| remote.len())
}

/// Returns the permissions that an agent needs for `git.delete-branch` with `branch` in `snapshot`: those for the branch that the name stands for
/// (GITBASE-087, GITBRANCH-073).
pub(crate) fn delete_branch_agent_needs(
    snapshot: Option<&RepositorySnapshot>,
    listing: Option<&BranchList>,
    branch: Option<&str>,
) -> Vec<&'static rustide_commands::AgentPermission> {
    let Some((snapshot, branch)) = snapshot.zip(branch) else { return vec![&COMMIT] };
    let named = snapshot.named_branch(listing, branch).or_else(|| BranchReference::whole(branch));
    if named.is_some_and(|reference| reference.is_remote()) { vec![&PUSH_PERMISSION] } else { vec![&COMMIT] }
}

/// Returns the operation that replaces a file in conflict by one side's version (GITCONFLICT-022).
fn resolve_conflict_operation(places: &NamedPlaces<'_>, path: Option<&str>, selected: &SelectedRows, side: ConflictSide) -> Result<GitOperation, String> {
    let snapshot = places.snapshot();
    let place = match path {
        Some(path) => places.named(path)?.ok_or_else(|| "A file is needed, not the repository's folder.".to_owned())?,
        None => match selected.unmerged.as_ref() {
            Some(SelectedPath::At(selected_path)) => {
                places.check(Some(selected_path))?;
                selected_path.clone()
            }
            Some(SelectedPath::Repository) | None => return Err("No file is selected in Unmerged Changes.".to_owned()),
        },
    };
    if !snapshot.files.iter().any(|file| file.section == ChangeSection::Unmerged && file.path == place) {
        return Err(format!("{} is not in conflict.", place.to_shown_text()));
    }
    Ok(GitOperation::ResolveConflict { path: place, side })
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

/// Returns the branch that a command names, without spaces around it, or why the name cannot be used as a branch name (GITBRANCH-061, GITBRANCH-070).
fn branch_argument(arguments: &CommandArguments) -> Result<String, String> {
    let branch = arguments.get("branch").map_or_default(str::trim);
    if branch.is_empty() {
        return Err("A branch is needed.".to_owned());
    }
    if let Some(problem) = name_rules_problem(branch) {
        return Err(problem.to_owned());
    }
    Ok(branch.to_owned())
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
    let kind = required_argument(arguments, "base-kind")?;
    let base = BranchReference::from_kind_and_name(&kind, base_name).ok_or_else(|| format!("{kind} is not a kind of base. Use local, remote or revision."))?;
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

/// Returns the text of the argument `name`, which is called `what`, without spaces around it, or why it is missing.
fn text_argument(arguments: &CommandArguments, name: &str, what: &str) -> Result<String, String> {
    let value = arguments.get(name).map_or_default(str::trim);
    if value.is_empty() { Err(format!("{what} is missing.")) } else { Ok(value.to_owned()) }
}

/// Returns the commit argument of a command.
fn commit_argument(arguments: &CommandArguments) -> Result<String, String> {
    text_argument(arguments, "commit", "The commit")
}

/// Returns whether `commit` names the newest commit of the branch of `snapshot` (GITHISTORY-051, GITHISTORY-060).
pub(crate) fn is_newest_commit(snapshot: &RepositorySnapshot, commit: &str) -> bool {
    let commit = commit.trim();
    if commit.is_empty() {
        return false;
    }
    if commit == "HEAD" || snapshot.is_current_branch(commit) {
        return snapshot.commit.is_some();
    }
    if snapshot.last_commit.as_ref().is_some_and(|last| last.short_id == commit) {
        return snapshot.commit.is_some();
    }
    snapshot.commit.as_deref().is_some_and(|head| is_commit_id_or_prefix(head, commit))
}

/// Returns the mode argument of `git.reset-branch`.
fn reset_mode_argument(arguments: &CommandArguments) -> Result<ResetMode, String> {
    let value = arguments.get("mode").map_or_default(str::trim);
    ResetMode::parse(value).ok_or_else(|| format!("{value} is not a reset mode. Use keep-changes or delete-changes."))
}

/// Returns the operation that squashes the commits that `arguments` names into one with its message.
fn squash_operation(arguments: &CommandArguments) -> Result<GitOperation, String> {
    let text = arguments.get("commits").unwrap_or_default();
    let mut commits: Vec<String> = Vec::new();
    for part in text.split([',', ' ', '\t', '\n', '\r']) {
        let trimmed = part.trim();
        if !trimmed.is_empty() && !commits.iter().any(|known| known == trimmed) {
            commits.push(trimmed.to_owned());
        }
    }
    if commits.len() < 2 {
        return Err("At least two commits are needed to squash them.".to_owned());
    }
    let message = arguments.get("message").unwrap_or_default();
    if message.trim().is_empty() {
        return Err("Type a message for the squashed commit first.".to_owned());
    }
    Ok(GitOperation::SquashCommits { commits, message: committed_text(message) })
}

/// Returns the pattern of the ignored extension: the one in `arguments`, or made from the changed file that `path` or the selected row names
/// (GITCHANGES-083).
fn ignore_extension_pattern(places: &NamedPlaces<'_>, path: Option<&str>, selected: &SelectedRows, arguments: &CommandArguments) -> Result<String, String> {
    let Some(pattern) = arguments.get("pattern").filter(|pattern| !pattern.is_empty()) else {
        let (file, _) = changed_file_argument(places, path, selected)?;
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
fn undo_changes_operation(places: &NamedPlaces<'_>, path: Option<&str>, selected: &SelectedRows) -> Result<GitOperation, String> {
    let snapshot = places.snapshot();
    let place = if let Some(path) = path {
        let place = places.named(path)?;
        if let Some(place) = &place
            && !snapshot.files.iter().any(|file| file.section == ChangeSection::Changes && (&file.path == place || file.path.is_inside(place)))
        {
            return Err(format!("There are no changes to undo at {}.", place.to_shown_text()));
        }
        place
    } else {
        let row = selected.changes.as_ref().ok_or_else(|| "No row is selected in Changes.".to_owned())?;
        places.check(row.place())?;
        row.place().cloned()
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
fn changed_file_argument(places: &NamedPlaces<'_>, path: Option<&str>, selected: &SelectedRows) -> Result<(ChangedFile, ChangeSection), String> {
    let snapshot = places.snapshot();
    let wanted = if let Some(path) = path {
        places.named(path)?.ok_or_else(|| "A file is needed, not the repository's folder.".to_owned())?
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
            Some(SelectedPath::At(place)) => {
                places.check(Some(place))?;
                place.clone()
            }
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
fn stage_rename(places: &NamedPlaces<'_>, arguments: &CommandArguments) -> Result<GitOperation, String> {
    let snapshot = places.snapshot();
    let (Some(old_path), Some(new_path)) = (arguments.get("oldPath"), arguments.get("path")) else {
        return Err("The old and the new path of the rename are needed.".to_owned());
    };
    let old = places.named(old_path)?.ok_or_else(|| format!("{old_path} is not a file of the repository."))?;
    let new = places.named(new_path)?.ok_or_else(|| format!("{new_path} is not a file of the repository."))?;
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
fn stage_named(places: &NamedPlaces<'_>, path: &str) -> Result<GitOperation, String> {
    let snapshot = places.snapshot();
    let place = places.named(path)?;
    // A file in conflict is staged only when it is named itself, because that marks the conflict as solved (GITCHANGES-040).
    let conflict = place.as_ref().filter(|place| snapshot.files.iter().any(|file| file.section == ChangeSection::Unmerged && file.path == **place));
    let paths = conflict.map_or_else(|| snapshot.files_at(ChangeSection::Changes, place.as_ref()), |place| vec![place.clone()]);
    if paths.is_empty() { Err(format!("There are no changes to stage at {path}.")) } else { Ok(GitOperation::Stage { paths }) }
}

/// Returns the operation that stages the files under the row of Changes with the path `selected`, or all of Changes when it is the repository row.
fn stage_selected(places: &NamedPlaces<'_>, selected: Option<&SelectedPath>) -> Result<Vec<RepositoryPath>, String> {
    let place = selected.ok_or_else(|| "No row is selected in Changes.".to_owned())?;
    places.check(place.place())?;
    let paths = places.snapshot().files_at(ChangeSection::Changes, place.place());
    if paths.is_empty() {
        return Err(format!("There are no changes to stage at {}.", selected_place_name(place)));
    }
    Ok(paths)
}

/// Returns the operation that unstages the file or folder that `path` names.
fn unstage_named(places: &NamedPlaces<'_>, path: &str) -> Result<GitOperation, String> {
    let place = places.named(path)?;
    let paths = places.snapshot().files_at(ChangeSection::Staged, place.as_ref());
    if paths.is_empty() { Err(format!("Nothing is staged at {path}.")) } else { Ok(GitOperation::Unstage { paths }) }
}

/// Returns the operation that unstages the files under the row of Staged Changes with the path `selected`, or all of Staged Changes when it is the
/// repository row.
fn unstage_selected(places: &NamedPlaces<'_>, selected: Option<&SelectedPath>) -> Result<Vec<RepositoryPath>, String> {
    let place = selected.ok_or_else(|| "No row is selected in Staged Changes.".to_owned())?;
    places.check(place.place())?;
    let paths = places.snapshot().files_at(ChangeSection::Staged, place.place());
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
