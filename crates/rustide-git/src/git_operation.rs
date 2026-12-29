//! The [`GitOperation`] type and what can come out of one.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use rustide_platform::path_from_bytes;
use rustide_workspace::AgentChange;

use crate::{
    AcceptedMerge, GitMessage, IndexPart, OngoingOperationKind, RepositoryPath,
    compared_commits_read::REMOTE_BRANCHES,
    history_types::{LOCAL_BRANCHES, TAGS},
};

/// Something that changes the repository or the user's Git configuration, or exchanges commits with a server (GITBASE-030).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GitOperation {
    /// Puts the present content of files into the next commit (GITCHANGES-060). A file in conflict counts as resolved, unless it still holds conflict markers
    /// (GITCONFLICT-021).
    Stage {
        /// The files, none of them a folder or a pattern. A deleted file is staged as deleted.
        paths: Vec<RepositoryPath>,
    },
    /// Takes files out of the next commit and leaves them on disk as they are (GITCHANGES-061).
    Unstage {
        /// The files, none of them a folder or a pattern. For a renamed file both names are here.
        paths: Vec<RepositoryPath>,
    },
    /// Puts lines of a file into the next commit, and nothing else of the file (COMPARE-080, COMPARE-083).
    StagePart {
        /// The lines.
        part: Arc<IndexPart>,
    },
    /// Takes lines of a file out of the next commit and leaves the file on disk as it is (COMPARE-081).
    UnstagePart {
        /// The lines.
        part: Arc<IndexPart>,
    },
    /// Makes a commit, which also finishes a merge (GITCHANGES-037, GITCONFLICT-025).
    Commit {
        /// The message exactly as it is committed, with lines that start with "#" (GITCHANGES-032).
        message: String,
        /// What is committed.
        scope: CommitScope,
    },
    /// Writes the name and the e-mail address of the user's commits into Git's own configuration (GITBASE-043, GITBASE-096).
    SetIdentity {
        /// The name.
        name: String,
        /// The e-mail address.
        email: String,
        /// Where Git keeps them: for all repositories, or for this one only.
        scope: IdentityScope,
    },
    /// Puts files of the Changes section back to their staged content or, when they have none, to their content in the last commit, and deletes new files
    /// (GITCHANGES-062).
    UndoChanges {
        /// Files that Git knows: their content goes back to the index or the last commit.
        restore: Vec<RepositoryPath>,
        /// New files that Git does not know yet: they are deleted, into the recycle bin where there is one.
        delete: Vec<RepositoryPath>,
    },
    /// Adds lines to `.gitignore` and, when `untrack` names a file, stops Git from tracking it without deleting it (GITCHANGES-065, GITCHANGES-083).
    Ignore {
        /// The lines to add, as `.gitignore` patterns.
        entries: Vec<String>,
        /// The file whose index entry is removed, keeping it on disk.
        untrack: Option<RepositoryPath>,
    },
    /// Deletes a new file that Git does not know yet (GITCHANGES-083).
    DeleteFile {
        /// The file's path.
        path: RepositoryPath,
    },
    /// Makes a commit that replaces the last one (GITCHANGES-070).
    Amend {
        /// The message exactly as it is committed, with lines that start with "#" (GITCHANGES-032).
        message: String,
        /// What is committed.
        scope: CommitScope,
    },
    /// Sets changes aside in a stash (GITSTASH-010, GITSTASH-011).
    Stash {
        /// The message of the stash; empty lets Git write its own description (GITSTASH-011).
        message: String,
        /// What goes into the stash and what stays.
        kind: StashKind,
    },
    /// Brings the changes of a stash back and keeps the stash (GITSTASH-021).
    ApplyStash {
        /// The commit id of the stash (GITSTASH-025).
        stash: String,
        /// How what was staged comes back.
        mode: StashApplyMode,
    },
    /// Brings the changes of a stash back and removes the stash afterwards (GITSTASH-021).
    PopStash {
        /// The commit id of the stash (GITSTASH-025).
        stash: String,
        /// How what was staged comes back.
        mode: StashApplyMode,
    },
    /// Deletes one stash (GITSTASH-024).
    DropStash {
        /// The commit id of the stash (GITSTASH-025).
        stash: String,
    },
    /// Deletes all stashes (GITSTASH-024).
    DropAllStashes,
    /// Puts a dropped stash back into the list (GITSTASH-024).
    RestoreStash {
        /// The commit id of the stash that was dropped.
        id: String,
        /// The reflog subject that Git kept for it.
        subject: String,
    },
    /// Merges a branch into the current one (GITBRANCH-060).
    Merge {
        /// The branch to merge.
        branch: String,
        /// Whether Git makes the commit by itself when the merge has no conflict (GITBRANCH-060).
        is_commit_made: bool,
    },
    /// Puts the current branch's own commits on top of another branch (GITBRANCH-061).
    Rebase {
        /// The branch to rebase onto.
        branch: String,
    },
    /// Stashes the changes, checks a branch out or rebases onto one, and applies the changes again or leaves them in the stash (GITBRANCH-022,
    /// GITBRANCH-063).
    SwitchWithStash {
        /// The branch to check out or rebase onto.
        branch: String,
        /// Which of the two happens.
        kind: SwitchKind,
        /// Whether the changes are applied again afterwards.
        reapply: StashReapply,
    },
    /// Stashes the changes, makes a local branch that follows a remote branch and checks it out, and applies the changes again or leaves them in the
    /// stash (GITBRANCH-022, GITBRANCH-023).
    CheckoutRemoteWithStash {
        /// The remote branch's name as the picker shows it, such as `origin/main`.
        remote_branch: String,
        /// The local branch's name, without the remote's name before it.
        local_branch: String,
        /// Whether the changes are applied again afterwards.
        reapply: StashReapply,
    },
    /// Switches to an existing local branch (GITBRANCH-020).
    CheckoutBranch {
        /// The branch's name as the picker shows it.
        branch: String,
    },
    /// Creates a local branch that follows a branch on a server and switches to it (GITBRANCH-023).
    CheckoutRemoteBranch {
        /// The remote branch's name as the picker shows it, such as `origin/main`.
        remote_branch: String,
        /// The local branch's name, without the remote's name before it.
        local_branch: String,
    },
    /// Makes a new branch, and checks it out when `is_checked_out` says so (GITBRANCH-040 to GITBRANCH-042).
    CreateBranch {
        /// The new branch's name.
        name: String,
        /// The branch it starts at.
        base: BranchReference,
        /// Whether it is checked out after it is made.
        is_checked_out: bool,
        /// Whether it follows the remote branch it starts at.
        tracks_remote: bool,
    },
    /// Renames a local branch, leaving the branch on the server as it is (GITBRANCH-050).
    RenameBranch {
        /// The branch's present name.
        branch: String,
        /// Its new name.
        new_name: String,
    },
    /// Deletes a local branch (GITBRANCH-052).
    DeleteBranch {
        /// The branch's name.
        branch: String,
        /// The whole id of the commit the branch pointed at, which Undo recreates it at (GITBRANCH-054).
        commit: String,
    },
    /// Makes a deleted local branch again at its commit (GITBRANCH-054).
    RestoreBranch {
        /// The branch's name.
        branch: String,
        /// The whole id of the commit to make it at.
        commit: String,
    },
    /// Gets the new commits and branches of `remote` without changing any file (GITREMOTE-030).
    Fetch {
        /// The remote's name.
        remote: String,
    },
    /// Fetches `upstream_branch` from `remote` and brings its commits into the checked-out branch, by merging or, where the configuration says so, by rebasing
    /// (GITREMOTE-032).
    Pull {
        /// The remote's name.
        remote: String,
        /// The branch's name on the server.
        upstream_branch: String,
    },
    /// Sends `branch` to `remote`, and makes it follow the branch there when it follows none yet (GITREMOTE-040).
    Push {
        /// The remote's name.
        remote: String,
        /// The checked-out branch's name.
        branch: String,
        /// Whether the branch is made to follow the branch on `remote` after the push.
        set_upstream: bool,
    },
    /// Sends the tags that `remote` does not have (GITREMOTE-046).
    PushTags {
        /// The remote's name.
        remote: String,
    },
    /// Replaces `branch` on `remote` with the checked-out branch, if the server still has what was last fetched (GITREMOTE-044).
    ForcePush {
        /// The remote's name.
        remote: String,
        /// The checked-out branch's name.
        branch: String,
    },
    /// Pulls and then pushes, as one operation (GITREMOTE-050).
    Sync {
        /// The remote to pull from.
        pull_remote: String,
        /// The branch's name on the server that is pulled.
        upstream_branch: String,
        /// The remote to push to.
        push_remote: String,
        /// The checked-out branch's name.
        branch: String,
        /// Whether the branch is made to follow the branch on `push_remote` after the push.
        set_upstream: bool,
    },
    /// Commits and then pushes, as one operation (GITCHANGES-039).
    CommitAndPush {
        /// The message exactly as it is committed, with lines that start with "#" (GITCHANGES-032).
        message: String,
        /// What is committed.
        scope: CommitScope,
        /// Whether the commit replaces the last one (GITCHANGES-070).
        is_amend: bool,
        /// The remote's name.
        remote: String,
        /// The checked-out branch's name.
        branch: String,
        /// Whether the branch is made to follow the branch on `remote` after the push.
        set_upstream: bool,
    },
    /// Commits and then syncs, as one operation (GITCHANGES-039).
    CommitAndSync {
        /// The message exactly as it is committed, with lines that start with "#" (GITCHANGES-032).
        message: String,
        /// What is committed.
        scope: CommitScope,
        /// Whether the commit replaces the last one (GITCHANGES-070).
        is_amend: bool,
        /// The remote to pull from.
        pull_remote: String,
        /// The branch's name on the server that is pulled.
        upstream_branch: String,
        /// The remote to push to.
        push_remote: String,
        /// The checked-out branch's name.
        branch: String,
        /// Whether the branch is made to follow the branch on `push_remote` after the push.
        set_upstream: bool,
    },
    /// Aborts the merge, rebase, cherry-pick or revert in progress (GITCONFLICT-030).
    AbortOperation {
        /// What is in progress.
        operation: OngoingOperationKind,
    },
    /// Continues the rebase, cherry-pick or revert in progress (GITCONFLICT-003, GITCONFLICT-050).
    ContinueOperation {
        /// What is in progress.
        operation: OngoingOperationKind,
    },
    /// Leaves out the commit that a rebase, cherry-pick or revert stopped at (GITCONFLICT-003, GITCONFLICT-050).
    SkipCommit {
        /// What is in progress.
        operation: OngoingOperationKind,
    },
    /// Replaces a file in conflict by the whole version of one side and resolves it (GITCONFLICT-022).
    ResolveConflict {
        /// The file in conflict.
        path: RepositoryPath,
        /// The side whose version is kept.
        side: ConflictSide,
    },
    /// Writes the result of a merge editor into the file and resolves it (MERGEEDITOR-060).
    AcceptMerge {
        /// The file and its merged text.
        merge: Arc<AcceptedMerge>,
    },
    /// Adds a remote to the repository (GITREMOTE-060).
    AddRemote {
        /// The remote's name.
        name: String,
        /// The address to fetch from.
        fetch_address: String,
        /// The address to push to, which is the fetch address when left out.
        push_address: Option<String>,
    },
    /// Changes a remote's name and addresses (GITREMOTE-060).
    EditRemote {
        /// The remote's present name.
        remote: String,
        /// The remote's new name, which is its present name when it stays.
        name: String,
        /// The address to fetch from.
        fetch_address: String,
        /// The address to push to, which is the fetch address when left out.
        push_address: Option<String>,
    },
    /// Removes a remote from the repository (GITREMOTE-060).
    RemoveRemote {
        /// The remote's name.
        name: String,
    },
    /// Deletes a branch on a server (GITBRANCH-053).
    DeleteRemoteBranch {
        /// The remote's name.
        remote: String,
        /// The branch's name on the server.
        branch: String,
    },
    /// Checks a commit or a tag out, which leaves the repository without a branch (GITBRANCH-033).
    CheckoutCommit {
        /// The commit or tag, as Git resolves it.
        commit: String,
    },
    /// Makes a new commit that undoes `commit` (GITHISTORY-060).
    RevertCommit {
        /// The commit to undo.
        commit: String,
    },
    /// Moves the current branch to `commit`, keeping or deleting the changes of files (GITHISTORY-061).
    ResetBranch {
        /// The commit the branch moves to.
        commit: String,
        /// What happens to changes in files.
        mode: ResetMode,
    },
    /// Copies `commit` onto the current branch (GITHISTORY-060).
    CherryPickCommit {
        /// The commit to copy.
        commit: String,
    },
    /// Joins the commits `commits`, oldest first, into one with `message` (GITHISTORY-062).
    SquashCommits {
        /// The commits, oldest first, which follow each other and end at the newest commit of the branch.
        commits: Vec<String>,
        /// The message of the new commit.
        message: String,
    },
    /// Creates a tag at `commit` with `message`, when it has one (GITHISTORY-060).
    NewTag {
        /// The tag's name.
        tag: String,
        /// The commit it points at.
        commit: String,
        /// Its message, for an annotated tag.
        message: Option<String>,
    },
    /// Deletes the tag `tag` from this repository (GITHISTORY-064).
    DeleteTag {
        /// The tag's name.
        tag: String,
    },
    /// Pushes the tag `tag` to the server (GISTORY-014).
    PushTag {
        /// The tag's name.
        tag: String,
    },
    /// Stops the branch `branch` from following a branch on the server (GITBRANCH-011).
    UnsetUpstream {
        /// The local branch.
        branch: String,
    },
    /// Replaces the message of the newest commit, which must be `commit` (GITHISTORY-051).
    AmendMessage {
        /// The commit whose message is replaced, which must be the newest one.
        commit: String,
        /// The new message.
        message: String,
    },
    /// Moves the branch back to `commit`, after a reset, a squash or an amend (GITHISTORY-063).
    UndoBranchChange {
        /// The commit the branch was at before.
        commit: String,
    },
}

/// What a stash puts aside and what stays (GITSTASH-010).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StashKind {
    /// Staged, unstaged and new files go into the stash, and the new ones leave the folder (--include-untracked).
    All,
    /// Staged changes stay in the files and in the index; new files that are not staged stay where they are (--keep-index).
    KeepStaged,
}

/// How applying a stash deals with what was staged (GITSTASH-021).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StashApplyMode {
    /// Brings back staged what was staged (--index).
    RestoreStaged,
    /// Brings everything back unstaged.
    AllUnstaged,
}

/// Which switch stashed changes make way for (GITBRANCH-022, GITBRANCH-063).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SwitchKind {
    /// Checking out a branch.
    Checkout,
    /// Rebasing the current branch onto another.
    Rebase,
}

/// Whether stashed changes are applied again after the switch (GITBRANCH-022).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StashReapply {
    /// Applies them on the other branch.
    Reapply,
    /// Leaves them in the stash.
    Leave,
}

/// One side of a file in conflict, as Rustide calls it (GITCONFLICT-023).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ConflictSide {
    /// The side with the user's own commits, which is Git's "ours" except during a rebase.
    Current,
    /// The other side, which is Git's "theirs" except during a rebase.
    Incoming,
}

/// What a reset does to changes in files (GITHISTORY-061).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ResetMode {
    /// Keeps the files as they are: `git reset --mixed`.
    KeepChanges,
    /// Puts all files back to the commit: `git reset --hard`.
    DeleteChanges,
}

impl ResetMode {
    /// Returns the mode that `name` names, with spaces around it aside.
    pub(crate) fn parse(name: &str) -> Option<Self> {
        match name.trim() {
            "keep-changes" => Some(Self::KeepChanges),
            "delete-changes" => Some(Self::DeleteChanges),
            _ => None,
        }
    }

    /// Returns the argument that `git reset` takes for it.
    pub(crate) const fn git_flag(self) -> &'static str {
        match self {
            Self::KeepChanges => "--mixed",
            Self::DeleteChanges => "--hard",
        }
    }
}

impl GitOperation {
    /// Returns the files on disk that the operation changes, as paths below `top_folder`, so that open documents can follow them (GITBASE-052).
    pub(crate) fn changed_paths(&self, top_folder: &Path) -> Vec<PathBuf> {
        let path_of = |path: &RepositoryPath| path_from_bytes(path.as_bytes()).map(|relative| top_folder.join(relative));
        let paths: Vec<Option<PathBuf>> = match self {
            Self::UndoChanges { restore, delete } => restore.iter().chain(delete).map(path_of).collect(),
            Self::Ignore { .. } => vec![Some(top_folder.join(".gitignore"))],
            Self::DeleteFile { path } | Self::ResolveConflict { path, .. } => vec![path_of(path)],
            Self::AcceptMerge { merge } => vec![path_of(&merge.path)],
            Self::Stage { .. }
            | Self::Unstage { .. }
            | Self::StagePart { .. }
            | Self::UnstagePart { .. }
            | Self::Commit { .. }
            | Self::SetIdentity { .. }
            | Self::Amend { .. }
            | Self::Stash { .. }
            | Self::ApplyStash { .. }
            | Self::PopStash { .. }
            | Self::DropStash { .. }
            | Self::DropAllStashes
            | Self::RestoreStash { .. }
            | Self::Merge { .. }
            | Self::Rebase { .. }
            | Self::SwitchWithStash { .. }
            | Self::CheckoutRemoteWithStash { .. }
            | Self::CheckoutBranch { .. }
            | Self::CheckoutRemoteBranch { .. }
            | Self::CreateBranch { .. }
            | Self::RenameBranch { .. }
            | Self::DeleteBranch { .. }
            | Self::RestoreBranch { .. }
            | Self::Fetch { .. }
            | Self::Pull { .. }
            | Self::Push { .. }
            | Self::PushTags { .. }
            | Self::ForcePush { .. }
            | Self::Sync { .. }
            | Self::CommitAndPush { .. }
            | Self::CommitAndSync { .. }
            | Self::AbortOperation { .. }
            | Self::ContinueOperation { .. }
            | Self::SkipCommit { .. }
            | Self::AddRemote { .. }
            | Self::EditRemote { .. }
            | Self::RemoveRemote { .. }
            | Self::DeleteRemoteBranch { .. }
            | Self::CheckoutCommit { .. }
            | Self::RevertCommit { .. }
            | Self::ResetBranch { .. }
            | Self::CherryPickCommit { .. }
            | Self::SquashCommits { .. }
            | Self::NewTag { .. }
            | Self::DeleteTag { .. }
            | Self::PushTag { .. }
            | Self::UnsetUpstream { .. }
            | Self::AmendMessage { .. }
            | Self::UndoBranchChange { .. } => Vec::new(),
        };
        paths.into_iter().flatten().collect()
    }

    /// Returns the files of the work tree below `top_folder` that the operation changes: some, or all when nobody knows which ones before it has run. `None`
    /// when it leaves the work tree alone (MCPOPTIONS-061).
    pub(crate) fn work_tree_change(&self, top_folder: &Path) -> Option<AgentChange> {
        match self {
            Self::UndoChanges { .. } | Self::Ignore { .. } | Self::DeleteFile { .. } | Self::ResolveConflict { .. } | Self::AcceptMerge { .. } => {
                Some(AgentChange::of_files(self.changed_paths(top_folder)))
            }
            Self::Stage { .. }
            | Self::Unstage { .. }
            | Self::StagePart { .. }
            | Self::UnstagePart { .. }
            | Self::Commit { .. }
            | Self::SetIdentity { .. }
            | Self::Amend { .. }
            | Self::DropStash { .. }
            | Self::DropAllStashes
            | Self::RestoreStash { .. }
            | Self::CreateBranch { is_checked_out: false, .. }
            | Self::RenameBranch { .. }
            | Self::DeleteBranch { .. }
            | Self::RestoreBranch { .. }
            | Self::Fetch { .. }
            | Self::Push { .. }
            | Self::PushTags { .. }
            | Self::ForcePush { .. }
            | Self::CommitAndPush { .. }
            | Self::AddRemote { .. }
            | Self::EditRemote { .. }
            | Self::RemoveRemote { .. }
            | Self::DeleteRemoteBranch { .. }
            | Self::NewTag { .. }
            | Self::DeleteTag { .. }
            | Self::PushTag { .. }
            | Self::UnsetUpstream { .. }
            | Self::AmendMessage { .. } => None,
            Self::Stash { .. }
            | Self::ApplyStash { .. }
            | Self::PopStash { .. }
            | Self::Merge { .. }
            | Self::Rebase { .. }
            | Self::SwitchWithStash { .. }
            | Self::CheckoutRemoteWithStash { .. }
            | Self::CheckoutBranch { .. }
            | Self::CheckoutRemoteBranch { .. }
            | Self::CreateBranch { is_checked_out: true, .. }
            | Self::Pull { .. }
            | Self::Sync { .. }
            | Self::CommitAndSync { .. }
            | Self::AbortOperation { .. }
            | Self::ContinueOperation { .. }
            | Self::SkipCommit { .. }
            | Self::CheckoutCommit { .. }
            | Self::RevertCommit { .. }
            | Self::ResetBranch { .. }
            | Self::CherryPickCommit { .. }
            | Self::SquashCommits { .. }
            | Self::UndoBranchChange { .. } => Some(AgentChange::of_unknown_files_in(top_folder)),
        }
    }

    /// Returns whether files of the work tree below `top_folder` can be other ones after the operation, by itself or by the user's hooks, which may write files
    /// before a commit (DIAG-016).
    pub(crate) fn can_change_files(&self, top_folder: &Path) -> bool {
        let runs_commit_hooks = matches!(self, Self::Commit { .. } | Self::Amend { .. } | Self::AmendMessage { .. } | Self::CommitAndPush { .. });
        let only_moves_branch = matches!(self, Self::ResetBranch { mode: ResetMode::KeepChanges, .. } | Self::UndoBranchChange { .. });
        runs_commit_hooks || (!only_moves_branch && self.work_tree_change(top_folder).is_some())
    }

    /// Returns whether files of the work tree below `top_folder` can be other ones after the operation, however it ended, so that open documents have to look
    /// at theirs (GITBASE-052). When there is doubt it says so, since a document whose file is the same stays as it is.
    pub(crate) fn is_followed_by_documents(&self, top_folder: &Path) -> bool {
        self.can_change_files(top_folder) || self.work_tree_change(top_folder).is_some()
    }

    /// Returns whether the operation can replace files of the working folder in ways that are not known before it runs (GITBASE-051, GITBASE-052).
    pub(crate) const fn changes_working_folder(&self) -> bool {
        matches!(
            self,
            Self::Pull { .. }
                | Self::Sync { .. }
                | Self::CommitAndSync { .. }
                | Self::AbortOperation { .. }
                | Self::ContinueOperation { .. }
                | Self::SkipCommit { .. }
        )
    }

    /// Returns whether the operation can replace files on disk, so that before it unsaved documents are dealt with (GITBASE-051) and afterwards
    /// open documents follow the files (GITBASE-052).
    pub(crate) const fn can_replace_files(&self) -> bool {
        matches!(
            self,
            Self::UndoChanges { .. }
                | Self::CheckoutCommit { .. }
                | Self::RevertCommit { .. }
                | Self::CherryPickCommit { .. }
                | Self::ResetBranch { mode: ResetMode::DeleteChanges, .. }
                | Self::UndoBranchChange { .. }
        )
    }
}

/// A branch, or another revision, that an operation starts at: one of the repository, one last seen on a server, or a tag or commit that Git resolves
/// (GITBRANCH-040, GITHISTORY-014, GITHISTORY-060).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BranchReference {
    /// A local branch, named as the picker shows it.
    Local(String),
    /// A branch on a server, named as the picker shows it, such as `origin/main`.
    Remote(String),
    /// A tag, a commit or another revision that Git resolves, as Git names it; used when no branch has that name (GITHISTORY-014, GITHISTORY-060).
    Revision(String),
}

/// Returns `name` as the windows show it: a whole name of a branch or a tag without what it begins with, and every other name as it is (GITBRANCH-073).
pub(crate) fn shown_name(name: &str) -> &str {
    [LOCAL_BRANCHES, REMOTE_BRANCHES, TAGS].into_iter().find_map(|start| name.strip_prefix(start)).unwrap_or(name)
}

/// Returns the short name of the branch of this repository that `name` names, whole or as the windows show it, or `None` when `name` is the whole name of
/// something else (GITBRANCH-073).
pub(crate) fn local_branch_argument(name: &str) -> Option<&str> {
    match BranchReference::whole(name) {
        Some(BranchReference::Local(_)) => name.strip_prefix(LOCAL_BRANCHES),
        Some(BranchReference::Remote(_) | BranchReference::Revision(_)) => None,
        None => Some(name),
    }
}

impl BranchReference {
    /// Returns what the whole name `name` names, such as `refs/remotes/origin/main`, or `None` when `name` is a short one. A tag keeps its whole name, which
    /// tells it from a branch (GITBRANCH-073).
    pub(crate) fn whole(name: &str) -> Option<Self> {
        let local = name.strip_prefix(LOCAL_BRANCHES).map(|short| Self::Local(short.to_owned()));
        let branch = local.or_else(|| name.strip_prefix(REMOTE_BRANCHES).map(|short| Self::Remote(short.to_owned())));
        branch.or_else(|| name.starts_with(TAGS).then(|| Self::Revision(name.to_owned())))
    }

    /// Returns the branch that `name` stands for, or `None` when it stands for none: a whole name for exactly that branch, and a short one for the branch of
    /// this repository, which `is_local` tells, or else for the one of the server, which `is_remote` tells (GITBRANCH-073).
    pub(crate) fn named(name: &str, is_local: impl Fn(&str) -> bool, is_remote: impl Fn(&str) -> bool) -> Option<Self> {
        match Self::whole(name) {
            Some(Self::Local(short)) => is_local(&short).then_some(Self::Local(short)),
            Some(Self::Remote(short)) => is_remote(&short).then_some(Self::Remote(short)),
            Some(Self::Revision(_)) => None,
            None if is_local(name) => Some(Self::Local(name.to_owned())),
            None => is_remote(name).then(|| Self::Remote(name.to_owned())),
        }
    }

    /// Returns its name as the picker shows it.
    pub(crate) fn name(&self) -> &str {
        match self {
            Self::Local(name) | Self::Remote(name) | Self::Revision(name) => name,
        }
    }

    /// Returns whether it is a branch on a server.
    pub(crate) const fn is_remote(&self) -> bool {
        matches!(self, Self::Remote(_))
    }

    /// Returns its full reference name, which tells a branch from a tag of the same name.
    pub(crate) fn full_name(&self) -> String {
        match self {
            Self::Local(name) => format!("refs/heads/{name}"),
            Self::Remote(name) => format!("refs/remotes/{name}"),
            Self::Revision(revision) => revision.clone(),
        }
    }

    /// Returns the name of its kind, as the operation that creates a branch takes it.
    pub(crate) const fn kind_name(&self) -> &'static str {
        match self {
            Self::Local(_) => "local",
            Self::Remote(_) => "remote",
            Self::Revision(_) => "revision",
        }
    }

    /// Returns the reference of `kind` with `name`, or `None` when `kind` names none.
    pub(crate) fn from_kind_and_name(kind: &str, name: String) -> Option<Self> {
        match kind {
            "local" => Some(Self::Local(name)),
            "remote" => Some(Self::Remote(name)),
            "revision" => Some(Self::Revision(name)),
            _ => None,
        }
    }
}

/// Where Git keeps the name and the e-mail address of commits (GITBASE-043).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IdentityScope {
    /// Every repository: the user's own Git configuration, `git config --global`.
    AllRepositories,
    /// Only the repository that is open: its own Git configuration, `git config --local`.
    ThisRepository,
}

impl IdentityScope {
    /// Returns the name that comments, states and agents use: `all` or `repository`.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::AllRepositories => "all",
            Self::ThisRepository => "repository",
        }
    }

    /// Returns the scope that `name` names, with spaces around it aside, or `None` when it names none.
    pub fn parse(name: &str) -> Option<Self> {
        match name.trim() {
            "all" => Some(Self::AllRepositories),
            "repository" => Some(Self::ThisRepository),
            _ => None,
        }
    }
}

/// What a commit holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CommitScope {
    /// What is staged and nothing else.
    Staged,
    /// All changes on disk, new files included. When the commit fails, nothing is staged that was not staged before.
    AllChanges,
    /// As [`CommitScope::AllChanges`], without the files Git does not know yet (GITCHANGES-036).
    ChangesToKnownFiles,
}

/// How an operation ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OperationOutcome {
    /// It did what it was to do.
    Succeeded {
        /// The short id of the commit it made, if it made one.
        commit: Option<String>,
    },
    /// It did what it was to do and has a result that the message bar names, such as what a fetch brought (GITREMOTE-030, GITREMOTE-040).
    Reported {
        /// What the message bar says.
        report: OperationReport,
    },
    /// It ran and stopped where the user has work to do, such as a pull that met conflicts (GITREMOTE-034). It is a result, not a failure.
    Stopped,
    /// It did not.
    Failed {
        /// Why.
        reason: FailureReason,
        /// Everything that Git and the user's hooks wrote.
        message: GitMessage,
    },
    /// It was cancelled, and the repository is as it was before.
    Cancelled,
}

/// A result of an operation that the message bar says in our own words (GITBASE-034).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OperationReport {
    /// A fetch brought these commits for the branch (GITREMOTE-030).
    Fetched {
        /// The remote's name.
        remote: String,
        /// The branch that was counted, when there is one checked out.
        branch: Option<String>,
        /// How many commits are new on the branch, zero when nothing came.
        new_commits: u64,
    },
    /// A push sent `branch` to `remote` (GITREMOTE-040).
    Pushed {
        /// The branch that was sent.
        branch: String,
        /// The remote's name.
        remote: String,
        /// The commit that was made first, when the operation also committed (GITCHANGES-039).
        after_commit: Option<String>,
    },
    /// A push sent the tags to `remote` (GITREMOTE-046).
    TagsPushed {
        /// The remote's name.
        remote: String,
    },
    /// A branch was deleted on `remote` (GITBRANCH-053).
    RemoteBranchDeleted {
        /// The remote's name.
        remote: String,
        /// The branch's name on the server.
        branch: String,
    },
}

/// Why an operation failed, as far as it makes a difference to what the user can do.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum FailureReason {
    /// Git does not know who the author of the commit is (GITBASE-043).
    UnknownAuthor,
    /// Another Git program uses the repository, or one left its lock file behind. The message names the file (GITBASE-095).
    Locked,
    /// The operation stopped because changes do not fit: files are in conflict (GITCONFLICT-002, GITSTASH-022).
    Conflicts,
    /// Git refused to change branches because uncommitted changes are in the way, and named these files (GITBRANCH-022, GITBRANCH-063, GITREMOTE-033).
    ChangesInTheWay {
        /// The files that Git named.
        files: Vec<String>,
    },
    /// The commit that the operation made first was created, and the part after it failed (GITCHANGES-039).
    AfterCommit,
    /// Anything else.
    Other,
}

#[cfg(test)]
#[path = "../tests/unit/git_operation.rs"]
mod tests;
