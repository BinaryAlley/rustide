//! The [`OperationRun`] type.

use std::{
    collections::HashSet,
    fs::{self, File},
    io::{self, BufRead, BufReader, Read as _, Seek as _, SeekFrom, Write as _},
    mem,
    path::{Path, PathBuf},
    process::{Command, ExitStatus, Stdio},
    slice,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use async_channel::Sender;
use rustide_platform::{RecycleBin, RecycleBinError, path_from_bytes, write_whole_file};
use tempfile::NamedTempFile;

use crate::{
    BranchReference, CommitScope, ConflictSide, FailureReason, GitMessage, GitOperation, GitProgram, IdentityScope, OngoingOperationKind, OperationOutcome,
    OperationProgress, OperationReport, RepositoryPath, RepositoryReading, ResetMode, StashApplyMode, StashKind, StashReapply, SwitchKind,
    commit_cancellation::CommitCancellation,
    compared_commits_read::REMOTE_BRANCHES,
    git_operation::shown_name,
    history_questions::looks_like_commit_id,
    history_types::LOCAL_BRANCHES,
    ignore_rules::with_entries,
    operation_files::OperationFiles,
    operation_progress::progress_percent,
    repository_read::{GitRun, RepositoryRead, read_text},
    repository_status::read_record,
    running_program::RunningProgram,
};

/// How long one step of an operation waits in all for other programs to let go of their locks before it gives up (GITBASE-037).
const LOCK_PATIENCE: Duration = Duration::from_secs(2);

/// How long to wait before trying again.
const LOCK_PAUSE: Duration = Duration::from_millis(100);

/// The most bytes that are read of what Git and the hooks wrote. It is more than a [`GitMessage`] keeps.
const MAXIMUM_OUTPUT: u64 = 1024 * 1024;

/// The most bytes of a line that are looked at to find out whether it is a conflict marker.
const MARKER_PLACE: u64 = 256;

/// One operation in a repository, with several runs of Git after each other.
///
/// What Git reads and writes while it changes something are files that no program has to be there for: when Rustide exits, Git goes on and finishes
/// (GITBASE-095). For the same reason the last thing an operation needs is always done by Git in one run.
///
/// The steps return the outcome that the whole operation ends with as an error when they find that it cannot go on.
#[derive(Debug)]
pub(crate) struct OperationRun {
    /// The Git program.
    program: GitProgram,
    /// The repository's top folder.
    top_folder: PathBuf,
    /// Finds out what an operation has to know.
    questions: RepositoryRead,
    /// What stops a commit.
    cancellation: Arc<CommitCancellation>,
    /// How long one step waits for the locks of other programs. The time that Git itself takes does not count.
    lock_patience: Duration,
    /// Where new files go when they are deleted (GITCHANGES-062, GITCHANGES-083).
    recycle_bin: RecycleBin,
    /// Where Git's progress goes while the operation runs (GITBASE-031).
    progress: Option<Sender<OperationProgress>>,
    /// Whether the operation can be stopped right now, shared with the service (GITBASE-032).
    is_cancellable: Option<Arc<AtomicBool>>,
    /// Whether the user confirmed staging files in conflict that still hold conflict markers (GITCONFLICT-021).
    is_conflict_markers_confirmed: bool,
}

/// The commit that an operation makes before it pushes or syncs (GITCHANGES-039).
#[derive(Clone, Copy)]
struct NewCommit<'a> {
    /// The commit message.
    message: &'a str,
    /// Which changes go into the commit.
    scope: CommitScope,
    /// Whether it changes the last commit instead of making a new one.
    is_amend: bool,
}

/// Where an operation pushes a branch (GITREMOTE-040).
#[derive(Clone, Copy)]
struct PushTarget<'a> {
    /// The remote to push to.
    remote: &'a str,
    /// The branch on the server.
    branch: &'a str,
    /// Whether the branch starts to follow the remote branch.
    set_upstream: bool,
}

/// What came out of one run of Git that was to change something.
#[derive(Debug)]
pub(crate) struct ChangingRun {
    /// How it ended.
    pub(crate) status: ExitStatus,
    /// Everything that Git and the hooks wrote.
    pub(crate) message: GitMessage,
}

impl ChangingRun {
    /// Returns whether Git did not succeed because of a lock, as far as its message says.
    fn met_lock(&self) -> bool {
        let text = self.message.as_str();
        !self.status.success() && (text.contains(".lock") || text.contains("could not lock"))
    }

    /// Returns whether a commit ended because of the index's lock, before any hook ran: Git takes the lock first and ends with its own code, 128, after it has
    /// said so. A hook that meets a lock ends the commit with another one.
    fn met_lock_before_hooks(&self) -> bool {
        let first_line = self.message.as_str().lines().find(|line| !line.trim().is_empty());
        self.status.code() == Some(128) && first_line.is_some_and(|line| line.contains("index.lock"))
    }
}

impl OperationRun {
    /// Creates an operation in the repository whose top folder is `top_folder`, with `program`. When it is a commit, `cancellation` stops it.
    pub(crate) fn new(program: GitProgram, top_folder: PathBuf, cancellation: Arc<CommitCancellation>) -> Self {
        let questions = RepositoryRead::new(program.clone(), top_folder.clone(), Arc::default());
        let recycle_bin = program.recycle_bin();
        Self {
            program,
            top_folder,
            questions,
            cancellation,
            lock_patience: LOCK_PATIENCE,
            recycle_bin,
            progress: None,
            is_cancellable: None,
            is_conflict_markers_confirmed: false,
        }
    }

    /// Returns the Git program.
    pub(crate) const fn program(&self) -> &GitProgram {
        &self.program
    }

    /// Returns the repository's top folder.
    pub(crate) fn top_folder(&self) -> &Path {
        &self.top_folder
    }

    /// Returns the operation that stages files whose conflict markers the user confirmed to stage anyway (GITCONFLICT-021).
    pub(crate) fn with_confirmed_conflict_markers(mut self) -> Self {
        self.is_conflict_markers_confirmed = true;
        self
    }

    /// Returns the operation that reports Git's progress to `progress` and shares whether it can be stopped right now through `is_cancellable`
    /// (GITBASE-031, GITBASE-032).
    pub(crate) fn with_progress(mut self, progress: Sender<OperationProgress>, is_cancellable: Arc<AtomicBool>) -> Self {
        self.progress = Some(progress);
        self.is_cancellable = Some(is_cancellable);
        self
    }

    /// Does `operation` and returns how it ended.
    #[expect(clippy::too_many_lines, reason = "the Git call of every operation is made in one place, which reads best in order")]
    pub(crate) fn finish(&self, operation: &GitOperation) -> OperationOutcome {
        let outcome = match operation {
            GitOperation::Stage { paths } => self.stage(paths).map(|()| None),
            GitOperation::Unstage { paths } => self.unstage(paths).map(|()| None),
            GitOperation::StagePart { part } => self.stage_part(part).map(|()| None),
            GitOperation::UnstagePart { part } => self.unstage_part(part).map(|()| None),
            GitOperation::Commit { message, scope } => self.commit(message, *scope, false),
            GitOperation::SetIdentity { name, email, scope } => self.set_identity(name, email, *scope).map(|()| None),
            GitOperation::UndoChanges { restore, delete } => self.undo_changes(restore, delete).map(|()| None),
            GitOperation::Ignore { entries, untrack } => self.ignore(entries, untrack.as_ref()).map(|()| None),
            GitOperation::DeleteFile { path } => self.delete_new_file(path).map(|()| None),
            GitOperation::Amend { message, scope } => self.commit(message, *scope, true),
            GitOperation::Stash { message, kind } => self.stash(message, *kind).map(|()| None),
            GitOperation::ApplyStash { stash, mode } => self.apply_stash(stash, *mode, false).map(|()| None),
            GitOperation::PopStash { stash, mode } => self.apply_stash(stash, *mode, true).map(|()| None),
            GitOperation::DropStash { stash } => self.drop_stash(stash).map(|()| None),
            GitOperation::DropAllStashes => self.drop_all_stashes().map(|()| None),
            GitOperation::RestoreStash { id, subject } => self.restore_stash(id, subject).map(|()| None),
            GitOperation::Merge { branch, is_commit_made } => self.merge(branch, *is_commit_made).map(|()| None),
            GitOperation::Rebase { branch } => self.rebase(branch).map(|()| None),
            GitOperation::SwitchWithStash { branch, kind, reapply } => self.switch_with_stash(branch, *kind, *reapply).map(|()| None),
            GitOperation::CheckoutRemoteWithStash { remote_branch, local_branch, reapply } => {
                self.checkout_remote_with_stash(remote_branch, local_branch, *reapply).map(|()| None)
            }
            GitOperation::CheckoutBranch { branch } => self.checkout_branch(branch).map(|()| None),
            GitOperation::CheckoutRemoteBranch { remote_branch, local_branch } => self.checkout_remote_branch(remote_branch, local_branch).map(|()| None),
            GitOperation::CreateBranch { name, base, is_checked_out, tracks_remote } => {
                self.create_branch(name, base, *is_checked_out, *tracks_remote).map(|()| None)
            }
            GitOperation::RenameBranch { branch, new_name } => self.rename_branch(branch, new_name).map(|()| None),
            GitOperation::DeleteBranch { branch, .. } => self.delete_branch(branch).map(|()| None),
            GitOperation::RestoreBranch { branch, commit } => self.restore_branch(branch, commit).map(|()| None),
            GitOperation::Fetch { remote } => return self.fetch(remote),
            GitOperation::Pull { remote, upstream_branch } => return self.pull(remote, upstream_branch),
            GitOperation::Push { remote, branch, set_upstream } => return self.push(remote, branch, *set_upstream),
            GitOperation::PushTags { remote } => return self.push_tags(remote),
            GitOperation::ForcePush { remote, branch } => return self.force_push(remote, branch),
            GitOperation::Sync { pull_remote, upstream_branch, push_remote, branch, set_upstream } => {
                return self.sync(pull_remote, upstream_branch, push_remote, branch, *set_upstream);
            }
            GitOperation::CommitAndPush { message, scope, is_amend, remote, branch, set_upstream } => {
                let commit = NewCommit { message, scope: *scope, is_amend: *is_amend };
                let target = PushTarget { remote, branch, set_upstream: *set_upstream };
                return self.commit_and_push(commit, target);
            }
            GitOperation::CommitAndSync { message, scope, is_amend, pull_remote, upstream_branch, push_remote, branch, set_upstream } => {
                let commit = NewCommit { message, scope: *scope, is_amend: *is_amend };
                let target = PushTarget { remote: push_remote, branch, set_upstream: *set_upstream };
                return self.commit_and_sync(commit, pull_remote, upstream_branch, target);
            }
            GitOperation::AbortOperation { operation } => self.abort_operation(*operation).map(|()| None),
            GitOperation::ContinueOperation { operation } => self.continue_operation(*operation).map(|()| None),
            GitOperation::SkipCommit { operation } => self.skip_commit(*operation).map(|()| None),
            GitOperation::ResolveConflict { path, side } => self.resolve_conflict(path, *side).map(|()| None),
            GitOperation::AcceptMerge { merge } => self.accept_merge(merge).map(|()| None),
            GitOperation::AddRemote { name, fetch_address, push_address } => self.add_remote(name, fetch_address, push_address.as_deref()).map(|()| None),
            GitOperation::EditRemote { remote, name, fetch_address, push_address } => {
                self.edit_remote(remote, name, fetch_address, push_address.as_deref()).map(|()| None)
            }
            GitOperation::RemoveRemote { name } => self.remove_remote(name).map(|()| None),
            GitOperation::DeleteRemoteBranch { remote, branch } => return self.delete_remote_branch(remote, branch),
            GitOperation::CheckoutCommit { commit } => self.checkout_commit(commit).map(|()| None),
            GitOperation::RevertCommit { commit } => self.revert(commit),
            GitOperation::ResetBranch { commit, mode } => self.reset_branch(commit, *mode),
            GitOperation::CherryPickCommit { commit } => self.cherry_pick(commit),
            GitOperation::SquashCommits { commits, message } => self.squash(commits, message),
            GitOperation::NewTag { tag, commit, message } => self.new_tag(tag, commit, message.as_deref()).map(|()| None),
            GitOperation::DeleteTag { tag } => self.delete_tag(tag).map(|()| None),
            GitOperation::PushTag { tag } => self.push_tag(tag).map(|()| None),
            GitOperation::UnsetUpstream { branch } => self.unset_upstream(branch).map(|()| None),
            GitOperation::AmendMessage { commit, message } => self.amend_message(commit, message),
            GitOperation::UndoBranchChange { commit } => self.undo_branch_change(commit),
        };
        outcome.map_or_else(|outcome| outcome, |commit| OperationOutcome::Succeeded { commit })
    }

    /// Sets changes aside in a stash (GITSTASH-010, GITSTASH-011). Temporary files of saves stay on the disk and out of the stash (GITBASE-099).
    fn stash(&self, message: &str, kind: StashKind) -> Result<(), OperationOutcome> {
        let temporary_files = self.temporary_files()?;
        let mut arguments: Vec<&str> = vec!["stash", "push"];
        match kind {
            StashKind::All => arguments.push("--include-untracked"),
            StashKind::KeepStaged => arguments.push("--keep-index"),
        }
        if !message.is_empty() {
            arguments.extend(["-m", message]);
        }
        if temporary_files.is_empty() {
            return self.change(&arguments, b"");
        }
        arguments.extend(["--pathspec-from-file=-", "--pathspec-file-nul"]);
        let paths = everything_except(&temporary_files);
        self.change(&arguments, &paths)
    }

    /// Applies the stash with the commit `stash`, or pops it when `is_pop` is set, which removes it only when nothing conflicts (GITSTASH-021,
    /// GITSTASH-022). A stash is found by its commit, never by its place in the list (GITSTASH-025).
    fn apply_stash(&self, stash: &str, mode: StashApplyMode, is_pop: bool) -> Result<(), OperationOutcome> {
        let reference = self.stash_reference(stash)?;
        let mut arguments = vec!["stash", if is_pop { "pop" } else { "apply" }];
        if mode == StashApplyMode::RestoreStaged {
            arguments.push("--index");
        }
        arguments.push(&reference);
        self.change_stash_command(&arguments)
    }

    /// Deletes the stash with the commit `stash` (GITSTASH-024, GITSTASH-025).
    fn drop_stash(&self, stash: &str) -> Result<(), OperationOutcome> {
        let reference = self.stash_reference(stash)?;
        self.change(&["stash", "drop", &reference], b"")
    }

    /// Deletes all stashes (GITSTASH-024).
    fn drop_all_stashes(&self) -> Result<(), OperationOutcome> {
        self.change(&["stash", "clear"], b"")
    }

    /// Puts a dropped stash back into the list (GITSTASH-024).
    fn restore_stash(&self, id: &str, subject: &str) -> Result<(), OperationOutcome> {
        self.change(&["stash", "store", "-m", subject, id], b"")
    }

    /// Runs a stash command that may stop with conflicts, and reports those as [`FailureReason::Conflicts`] (GITSTASH-022, GITCONFLICT-031).
    fn change_stash_command(&self, arguments: &[&str]) -> Result<(), OperationOutcome> {
        let run = self.change_run(arguments, b"")?;
        if run.status.success() {
            return Ok(());
        }
        let reason = if self.has_unmerged()? { FailureReason::Conflicts } else { failure_reason(&run.message) };
        Err(OperationOutcome::Failed { reason, message: run.message })
    }

    /// Returns the reference of the stash with the commit `stash`, such as `stash@{0}`, which Git's stash commands take, or fails when there is none
    /// (GITSTASH-025).
    fn stash_reference(&self, stash: &str) -> Result<String, OperationOutcome> {
        let listed = self.ask(&["stash", "list", "--format=%H%x1f%gd", "-z"], |output| {
            let mut bytes = Vec::new();
            output.read_to_end(&mut bytes)?;
            Ok(bytes)
        })?;
        let wanted = stash.as_bytes();
        let reference = listed.split(|byte| *byte == 0).filter(|record| !record.is_empty()).find_map(|record| {
            let separator = record.iter().position(|byte| *byte == 0x1F)?;
            let (id, rest) = record.split_at(separator);
            let reference = rest.get(1..)?;
            (id == wanted).then(|| String::from_utf8_lossy(reference).into_owned())
        });
        reference.ok_or_else(|| failed(&format!("There is no stash with commit {stash}.")))
    }

    /// Merges `branch` into the current branch (GITBRANCH-060). A conflict is reported as [`FailureReason::Conflicts`]; changes that are in the way are
    /// left to Git, which refuses them (GITBRANCH-063).
    fn merge(&self, branch: &str, is_commit_made: bool) -> Result<(), OperationOutcome> {
        let branch = checked_argument(branch, "The branch")?;
        let reference = self.branch_reference(branch);
        let mode = if is_commit_made { "--no-edit" } else { "--no-commit" };
        let message = self.merge_message(&reference);
        let mut arguments = vec!["merge", mode];
        arguments.extend(message.iter().flat_map(|message| ["-m", message.as_str()]));
        arguments.push(&reference);
        let run = self.change_run(&arguments, b"")?;
        if run.status.success() {
            return Ok(());
        }
        let reason = if self.has_merge_in_progress()? || self.has_unmerged()? { FailureReason::Conflicts } else { failure_reason(&run.message) };
        Err(OperationOutcome::Failed { reason, message: run.message })
    }

    /// Returns the message that Git writes for a merge of the branch with the full name `reference`, in which the branch has the name that the windows show,
    /// because Git repeats the name that it is given (GITBRANCH-073). It is `None` when Git does not tell it, and Git then names the branch itself.
    fn merge_message(&self, reference: &str) -> Option<String> {
        let commit = self.ask(&["rev-parse", "--verify", "--quiet", reference], read_text).ok()?;
        let kind = if reference.starts_with(REMOTE_BRANCHES) { "remote-tracking branch" } else { "branch" };
        let mut merged = NamedTempFile::new().ok()?;
        writeln!(merged, "{commit}\t\t{kind} '{}' of .", shown_name(reference)).ok()?;
        self.ask(&["fmt-merge-msg", "--no-log", "--file", merged.path().to_str()?], read_text).ok().filter(|message| !message.is_empty())
    }

    /// Puts the current branch's own commits on top of `branch` (GITBRANCH-061). Conflicts leave the rebase in progress; a refusal because of uncommitted
    /// changes is [`FailureReason::ChangesInTheWay`] (GITBRANCH-063).
    fn rebase(&self, branch: &str) -> Result<(), OperationOutcome> {
        let branch = checked_argument(branch, "The branch")?;
        let reference = self.branch_reference(branch);
        let run = self.change_run(&["rebase", &reference], b"")?;
        if run.status.success() {
            return Ok(());
        }
        let reason = if self.has_ongoing_rebase()? {
            FailureReason::Conflicts
        } else if is_rebase_refusal(run.message.as_str()) {
            FailureReason::ChangesInTheWay { files: overwritten_files(run.message.as_str()) }
        } else {
            failure_reason(&run.message)
        };
        Err(OperationOutcome::Failed { reason, message: run.message })
    }

    /// Stashes the changes, checks out or rebases onto `branch`, and applies the changes again or leaves them in the stash (GITBRANCH-022,
    /// GITBRANCH-063). When applying them meets conflicts, the conflicts stay and so does the stash (GITSTASH-022).
    fn switch_with_stash(&self, branch: &str, kind: SwitchKind, reapply: StashReapply) -> Result<(), OperationOutcome> {
        let shown = shown_name(branch);
        let message = match kind {
            SwitchKind::Checkout => format!("Changes before checking out {shown}"),
            SwitchKind::Rebase => format!("Changes before rebasing onto {shown}"),
        };
        self.stash(&message, StashKind::All)?;
        let stash = self.ask(&["rev-parse", "--verify", "--quiet", "refs/stash"], read_text).ok();
        let switched = match kind {
            SwitchKind::Checkout => self.checkout_branch(branch),
            SwitchKind::Rebase => self.rebase(branch),
        };
        self.after_switch_with_stash(switched, stash, reapply)
    }

    /// Stashes the changes, makes the local branch `local_branch` follow the remote branch `remote_branch` and checks it out, and applies the changes
    /// again or leaves them in the stash (GITBRANCH-022, GITBRANCH-023).
    fn checkout_remote_with_stash(&self, remote_branch: &str, local_branch: &str, reapply: StashReapply) -> Result<(), OperationOutcome> {
        let message = format!("Changes before checking out {local_branch}");
        self.stash(&message, StashKind::All)?;
        let stash = self.ask(&["rev-parse", "--verify", "--quiet", "refs/stash"], read_text).ok();
        let switched = self.checkout_remote_branch(remote_branch, local_branch);
        self.after_switch_with_stash(switched, stash, reapply)
    }

    /// Applies the changes of `stash` again after a switch that stashed them, when `reapply` says so, and drops the stash when they applied cleanly
    /// (GITBRANCH-022, GITSTASH-022).
    fn after_switch_with_stash(&self, switched: Result<(), OperationOutcome>, stash: Option<String>, reapply: StashReapply) -> Result<(), OperationOutcome> {
        switched?;
        let Some(stash) = stash else { return Ok(()) };
        if reapply == StashReapply::Leave {
            return Ok(());
        }
        let reference = self.stash_reference(&stash)?;
        let applied = self.change_run(&["stash", "apply", &reference], b"")?;
        if !applied.status.success() {
            let reason = if self.has_unmerged()? { FailureReason::Conflicts } else { failure_reason(&applied.message) };
            return Err(OperationOutcome::Failed { reason, message: applied.message });
        }
        if let Err(error) = self.change(&["stash", "drop", &reference], b"") {
            tracing::warn!(?error, "the stash of the changes could not be dropped after they were applied");
        }
        Ok(())
    }

    /// Returns the folder that holds the repository's own data for this working folder.
    fn git_data_folder(&self) -> Result<PathBuf, OperationOutcome> {
        self.ask(&["rev-parse", "--path-format=absolute", "--git-dir"], read_text).map(PathBuf::from)
    }

    /// Returns whether a rebase is in progress (GITCONFLICT-001).
    fn has_ongoing_rebase(&self) -> Result<bool, OperationOutcome> {
        let folder = self.git_data_folder()?;
        Ok(OperationFiles::read(&folder).is_some_and(|files| files.kind == OngoingOperationKind::Rebase))
    }

    /// Returns whether a merge waits for its commit (GITCONFLICT-001).
    fn has_merge_in_progress(&self) -> Result<bool, OperationOutcome> {
        let folder = self.git_data_folder()?;
        Ok(OperationFiles::read(&folder).is_some_and(|files| files.kind == OngoingOperationKind::Merge))
    }

    /// Returns whether the index has files in conflict (GITCONFLICT-010).
    fn has_unmerged(&self) -> Result<bool, OperationOutcome> {
        let unmerged = self.ask(&["ls-files", "--unmerged", "-z"], |output| read_paths(output, |record| record.get(..)))?;
        Ok(!unmerged.is_empty())
    }

    /// Returns the full reference of `branch`, which tells a branch from a tag of the same name: the local branch when there is one, otherwise the
    /// remote branch as the picker shows it, and the local reference when there is neither so that Git refuses it (GITBRANCH-060, GITBRANCH-061). A whole
    /// name stays as it is (GITBRANCH-073).
    fn branch_reference(&self, branch: &str) -> String {
        if BranchReference::whole(branch).is_some() {
            return branch.to_owned();
        }
        self.reference_of_branch(branch).unwrap_or_else(|| format!("{LOCAL_BRANCHES}{branch}"))
    }

    /// Returns what `commit` is given to Git as: the full reference of the branch when a branch has that name, because Git takes a tag of the same name
    /// first, and otherwise `commit` itself (GITBRANCH-073).
    fn commit_reference(&self, commit: &str) -> String {
        let is_whole_id = commit.len() >= 40 && looks_like_commit_id(commit);
        if is_whole_id || BranchReference::whole(commit).is_some() {
            return commit.to_owned();
        }
        self.reference_of_branch(commit).unwrap_or_else(|| commit.to_owned())
    }

    /// Returns the full reference of the branch that is shown as `branch`, the local one first, or `None` when there is none.
    fn reference_of_branch(&self, branch: &str) -> Option<String> {
        [LOCAL_BRANCHES, REMOTE_BRANCHES].into_iter().map(|start| format!("{start}{branch}")).find(|reference| self.reference_exists(reference))
    }

    /// Returns whether `reference` names a commit in the repository.
    fn reference_exists(&self, reference: &str) -> bool {
        self.ask(&["rev-parse", "--verify", "--quiet", reference], read_text).is_ok()
    }

    /// Switches to the local branch `branch` (GITBRANCH-020).
    fn checkout_branch(&self, branch: &str) -> Result<(), OperationOutcome> {
        self.change(&["switch", "--no-guess", branch], b"").map_err(with_worktree_changes)
    }

    /// Makes the local branch `local_branch` follow the remote branch `remote_branch` and switches to it (GITBRANCH-023).
    fn checkout_remote_branch(&self, remote_branch: &str, local_branch: &str) -> Result<(), OperationOutcome> {
        let remote = format!("refs/remotes/{remote_branch}");
        self.change(&["switch", "-c", local_branch, "--track", &remote], b"").map_err(with_worktree_changes)
    }

    /// Makes the branch `name` at `base`, and checks it out when `is_checked_out` says so (GITBRANCH-040 to GITBRANCH-042).
    fn create_branch(&self, name: &str, base: &BranchReference, is_checked_out: bool, tracks_remote: bool) -> Result<(), OperationOutcome> {
        let full_base = base.full_name();
        let track_flag = match (base.is_remote(), tracks_remote) {
            (true, true) => Some("--track"),
            (true, false) => Some("--no-track"),
            (false, _) => None,
        };
        let outcome = if is_checked_out {
            let mut arguments = vec!["switch", "-c", name];
            arguments.extend(track_flag);
            arguments.push(full_base.as_str());
            self.change(&arguments, b"")
        } else {
            let mut arguments = vec!["branch"];
            arguments.extend(track_flag);
            arguments.push(name);
            arguments.push(full_base.as_str());
            self.change(&arguments, b"")
        };
        outcome.map_err(with_worktree_changes)
    }

    /// Renames the local branch `branch` to `new_name`, leaving the branch on the server as it is (GITBRANCH-050).
    fn rename_branch(&self, branch: &str, new_name: &str) -> Result<(), OperationOutcome> {
        self.change(&["branch", "-m", branch, new_name], b"")
    }

    /// Deletes the local branch `branch` (GITBRANCH-052).
    fn delete_branch(&self, branch: &str) -> Result<(), OperationOutcome> {
        self.change(&["branch", "-D", branch], b"")
    }

    /// Makes the local branch `branch` again at `commit` (GITBRANCH-054).
    fn restore_branch(&self, branch: &str, commit: &str) -> Result<(), OperationOutcome> {
        self.change(&["branch", branch, commit], b"")
    }

    /// Checks the commit or tag `commit` out without a branch (GITBRANCH-033).
    fn checkout_commit(&self, commit: &str) -> Result<(), OperationOutcome> {
        let commit = self.commit_reference(checked_argument(commit, "The commit")?);
        self.change(&["checkout", "--quiet", "--detach", &commit, "--"], b"")
    }

    /// Makes a new commit that undoes `commit`, which cannot be a merge (GITHISTORY-060).
    fn revert(&self, commit: &str) -> Result<Option<String>, OperationOutcome> {
        let commit = self.commit_reference(checked_argument(commit, "The commit")?);
        let parents = self.ask(&["rev-list", "--parents", "-n", "1", &commit, "--"], read_text)?;
        if parents.split_whitespace().count() > 2 {
            return Err(failed("A merge commit cannot be reverted."));
        }
        self.change(&["revert", "--no-edit", &commit], b"")?;
        Ok(self.short_id())
    }

    /// Moves the current branch to `commit`, keeping or deleting the changes of files (GITHISTORY-061).
    fn reset_branch(&self, commit: &str, mode: ResetMode) -> Result<Option<String>, OperationOutcome> {
        let commit = self.commit_reference(checked_argument(commit, "The commit")?);
        self.change(&["reset", "--quiet", mode.git_flag(), &commit, "--"], b"")?;
        Ok(self.short_id())
    }

    /// Copies `commit` onto the current branch (GITHISTORY-060).
    fn cherry_pick(&self, commit: &str) -> Result<Option<String>, OperationOutcome> {
        let commit = self.commit_reference(checked_argument(commit, "The commit")?);
        let resolved = self.ask(&["rev-parse", "--verify", &format!("{commit}^{{commit}}")], read_text)?;
        let head = self.head()?.ok_or_else(|| failed("This repository has no commits yet."))?;
        if resolved == head {
            return Err(failed("The newest commit of the branch cannot be cherry-picked onto itself."));
        }
        self.change(&["cherry-pick", &commit], b"")?;
        Ok(self.short_id())
    }

    /// Joins the commits `commits`, oldest first, which follow each other and end at the newest commit of the branch, into one commit with `message`
    /// (GITHISTORY-062).
    fn squash(&self, commits: &[String], message: &str) -> Result<Option<String>, OperationOutcome> {
        if commits.len() < 2 {
            return Err(failed("At least two commits are needed to squash them."));
        }
        if message.trim().is_empty() {
            return Err(failed("Type a message for the squashed commit first."));
        }
        let mut resolved = Vec::with_capacity(commits.len());
        for commit in commits {
            let commit = checked_argument(commit, "The commit")?;
            let full = self.ask(&["rev-parse", "--verify", &format!("{commit}^{{commit}}")], read_text)?;
            resolved.push(full);
        }
        let head = self.head()?.ok_or_else(|| failed("This repository has no commits yet."))?;
        let Some(newest) = resolved.last() else { return Err(failed("At least two commits are needed to squash them.")) };
        if *newest != head {
            return Err(failed("The commits to squash have to end at the newest commit of the branch."));
        }
        for pair in resolved.windows(2) {
            let [older, newer] = pair else { continue };
            let parents = self.ask(&["rev-list", "--parents", "-n", "1", newer, "--"], read_text)?;
            if parents.split_whitespace().nth(1) != Some(older.as_str()) {
                return Err(failed("The commits to squash have to follow each other, from the oldest to the newest."));
            }
        }
        let Some(oldest) = resolved.first() else { return Err(failed("At least two commits are needed to squash them.")) };
        let parents = self.ask(&["rev-list", "--parents", "-n", "1", oldest, "--"], read_text)?;
        let Some(base) = parents.split_whitespace().nth(1) else {
            return Err(failed("The oldest commit to squash has no parent, so the commits cannot be squashed into one."));
        };
        let old_head = head;
        self.change(&["reset", "--quiet", "--soft", base, "--"], b"")?;
        match self.commit_staged(message, Some(&old_head), false, false) {
            Ok(commit) => Ok(commit),
            Err(outcome) => {
                if let Err(problem) = self.change(&["reset", "--quiet", "--soft", &old_head, "--"], b"") {
                    return Err(with_undo_problem(outcome, &problem));
                }
                Err(outcome)
            }
        }
    }

    /// Creates the tag `tag` at `commit`, annotated with `message` when it has one (GITHISTORY-060).
    fn new_tag(&self, tag: &str, commit: &str, message: Option<&str>) -> Result<(), OperationOutcome> {
        checked_argument(tag, "The tag")?;
        let commit = self.commit_reference(checked_argument(commit, "The commit")?);
        let reference = format!("refs/tags/{tag}");
        if !self.run_question(&["check-ref-format", &reference])? {
            return Err(failed(&format!("{tag} is not a valid tag name.")));
        }
        let _resolved = self.ask(&["rev-parse", "--verify", &format!("{commit}^{{commit}}")], read_text)?;
        match message.filter(|message| !message.is_empty()) {
            Some(message) => {
                self.change(&["-c", "i18n.commitEncoding=UTF-8", "tag", "--annotate", "--cleanup=verbatim", "--message", message, tag, &commit], b"")
            }
            None => self.change(&["tag", tag, &commit], b""),
        }
    }

    /// Deletes the tag `tag` from this repository (GITHISTORY-064).
    fn delete_tag(&self, tag: &str) -> Result<(), OperationOutcome> {
        checked_argument(tag, "The tag")?;
        self.change(&["tag", "--delete", tag], b"")
    }

    /// Pushes the tag `tag` to the server, which is `origin` when there is one and otherwise the first remote (GITHISTORY-014).
    fn push_tag(&self, tag: &str) -> Result<(), OperationOutcome> {
        checked_argument(tag, "The tag")?;
        let remotes = self.ask(&["remote"], read_text)?;
        let names: Vec<&str> = remotes.lines().map(str::trim).filter(|name| !name.is_empty()).collect();
        let Some(remote) = names.iter().find(|name| **name == "origin").or_else(|| names.first()).copied() else {
            return Err(failed("This repository has no server to push the tag to."));
        };
        let reference = format!("refs/tags/{tag}");
        self.change(&["push", "--quiet", remote, &reference], b"")
    }

    /// Stops the local branch `branch` from following a branch on the server (GITBRANCH-011).
    fn unset_upstream(&self, branch: &str) -> Result<(), OperationOutcome> {
        checked_argument(branch, "The branch")?;
        self.change(&["branch", "--unset-upstream", branch], b"")
    }

    /// Replaces the message of the newest commit, which must be `commit` (GITHISTORY-051).
    fn amend_message(&self, commit: &str, message: &str) -> Result<Option<String>, OperationOutcome> {
        let commit = checked_argument(commit, "The commit")?;
        if message.trim().is_empty() {
            return Err(failed("Type a message for the commit first."));
        }
        let resolved = self.ask(&["rev-parse", "--verify", &format!("{commit}^{{commit}}")], read_text)?;
        let head = self.head()?.ok_or_else(|| failed("This repository has no commits yet."))?;
        if resolved != head {
            return Err(failed("Only the newest commit of the branch can be amended here."));
        }
        let input = format!("{message}\n");
        let arguments = ["-c", "i18n.commitEncoding=UTF-8", "commit", "--amend", "--only", "--file=-", "--cleanup=verbatim"];
        self.change(&arguments, input.as_bytes())?;
        Ok(self.short_id())
    }

    /// Moves the branch back to `commit` with `git reset --mixed`, so that files stay as they are (GITHISTORY-063).
    fn undo_branch_change(&self, commit: &str) -> Result<Option<String>, OperationOutcome> {
        let commit = checked_argument(commit, "The commit")?;
        self.change(&["reset", "--quiet", "--mixed", commit, "--"], b"")?;
        Ok(self.short_id())
    }

    /// Puts the files of `restore` back to their staged or last committed content and deletes the new files of `delete`, into the recycle bin where there is
    /// one (GITCHANGES-062).
    fn undo_changes(&self, restore: &[RepositoryPath], delete: &[RepositoryPath]) -> Result<(), OperationOutcome> {
        if !restore.is_empty() {
            self.change(&["checkout", "--pathspec-from-file=-", "--pathspec-file-nul"], &zero_separated(restore))?;
        }
        for path in delete {
            self.delete_new_file(path)?;
        }
        Ok(())
    }

    /// Deletes the new file `path`, into the recycle bin where there is one (GITCHANGES-062, GITCHANGES-083).
    fn delete_new_file(&self, path: &RepositoryPath) -> Result<(), OperationOutcome> {
        let name = path.to_shown_text();
        let Some(place) = self.path_on_disk(path) else {
            return Err(failed(&format!("{name} cannot be deleted on this computer.")));
        };
        match self.recycle_bin.take(&place) {
            Ok(_) => Ok(()),
            Err(RecycleBinError::Missing) => fs::remove_file(&place).map_err(|error| failed(&format!("{name} could not be deleted: {error}"))),
            Err(error) => Err(failed(&format!("{name} could not be deleted: {error}"))),
        }
    }

    /// Adds `entries` to `.gitignore` and, when `untrack` is a file, stops Git from tracking it without deleting it (GITCHANGES-065, GITCHANGES-083).
    ///
    /// `.gitignore` is written first and put back as it was when Git refuses to change the index, so a failed ignore changes nothing.
    fn ignore(&self, entries: &[String], untrack: Option<&RepositoryPath>) -> Result<(), OperationOutcome> {
        let ignore_file = self.top_folder.join(".gitignore");
        let existing = match fs::read(&ignore_file) {
            Ok(content) => Some(content),
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(error) => return Err(failed(&format!(".gitignore could not be read: {error}"))),
        };
        let content = with_entries(existing.as_deref().unwrap_or_default(), entries);
        let is_written = existing.as_deref() != Some(content.as_slice());
        if is_written {
            write_whole_file(&ignore_file, &content).map_err(|error| failed(&format!(".gitignore could not be written: {error}")))?;
        }
        let Some(path) = untrack else { return Ok(()) };
        if let Err(outcome) = self.change(&["update-index", "--force-remove", "-z", "--stdin"], &zero_separated(slice::from_ref(path))) {
            if is_written && let Err(error) = restore_ignore_file(&ignore_file, existing.as_deref()) {
                return Err(with_ignore_problem(outcome, &error));
            }
            return Err(outcome);
        }
        Ok(())
    }

    /// Stages `paths`. Git gets them as plain names and not as patterns, which would take a folder for the files in it: where a deleted file was replaced by a
    /// folder, staging the deletion must not stage what is in the folder.
    fn stage(&self, paths: &[RepositoryPath]) -> Result<(), OperationOutcome> {
        self.check_temporary_files(paths)?;
        if !self.is_conflict_markers_confirmed {
            self.check_conflicts(paths)?;
        }
        self.check_presence(paths)?;
        self.change(&["update-index", "--add", "--remove", "--replace", "-z", "--stdin"], &zero_separated(paths))
    }

    /// Checks that none of `paths` is a temporary file of a save, unless Git tracks it already (GITBASE-099).
    pub(crate) fn check_temporary_files(&self, paths: &[RepositoryPath]) -> Result<(), OperationOutcome> {
        let temporary_files: Vec<&RepositoryPath> = paths.iter().filter(|path| path.is_temporary_file()).collect();
        if temporary_files.is_empty() {
            return Ok(());
        }
        let tracked = self.ask(&["ls-files", "-z"], |output| read_paths(output, |record| record.get(..)))?;
        temporary_files.iter().find(|path| !tracked.contains(**path)).map_or(Ok(()), |path| {
            Err(failed(&format!("{} was left by a save that was cut off. Such files stay out of Git, so nothing was staged.", path.to_shown_text())))
        })
    }

    /// Checks that none of `paths` that are in conflict still holds a conflict marker (GITCONFLICT-021).
    fn check_conflicts(&self, paths: &[RepositoryPath]) -> Result<(), OperationOutcome> {
        let unmerged = self.ask(&["ls-files", "--unmerged", "-z"], |output| {
            read_paths(output, |entry| entry.iter().position(|byte| *byte == b'\t').and_then(|tab| entry.get(tab.saturating_add(1)..)))
        })?;
        if unmerged.is_empty() {
            return Ok(());
        }
        for path in paths.iter().filter(|path| unmerged.contains(path)) {
            let name = path.to_shown_text();
            match self.path_on_disk(path).map_or(Ok(None), |place| marker_line(&place)) {
                Ok(None) => {}
                Ok(Some(line)) => {
                    return Err(failed(&format!("{name} still holds a conflict marker in line {line}. Solve the conflict there, then stage the file.")));
                }
                Err(error) => return Err(failed(&format!("{name} could not be searched for conflict markers: {error}"))),
            }
        }
        Ok(())
    }

    /// Checks that each of `paths` is on disk or at least known to Git, which passes silently over a name that is neither.
    fn check_presence(&self, paths: &[RepositoryPath]) -> Result<(), OperationOutcome> {
        let missing: Vec<&RepositoryPath> = paths.iter().filter(|path| self.path_on_disk(path).is_some_and(|place| is_missing(&place))).collect();
        if missing.is_empty() {
            return Ok(());
        }
        let deleted = self.ask(&["ls-files", "--deleted", "-z"], |output| read_paths(output, |record| record.get(..)))?;
        missing.iter().find(|path| !deleted.contains(**path)).map_or(Ok(()), |path| {
            Err(failed(&format!("There is no file {} any more, and Git does not know one with this name either.", path.to_shown_text())))
        })
    }

    /// Takes `paths` out of the next commit: what the last commit has of exactly these files is put into the list of what is staged. The files on disk are not
    /// touched.
    fn unstage(&self, paths: &[RepositoryPath]) -> Result<(), OperationOutcome> {
        if self.head()?.is_none() {
            return self.change(&["update-index", "--force-remove", "-z", "--stdin"], &zero_separated(paths));
        }
        let wanted: HashSet<&[u8]> = paths.iter().map(RepositoryPath::as_bytes).collect();
        let arguments = ["diff-index", "--cached", "--raw", "-z", "--no-renames", "--no-abbrev", "--ignore-submodules=none", "HEAD", "--"];
        let entries = self.ask(&arguments, |output| read_committed_entries(output, &wanted))?;
        self.change(&["update-index", "-z", "--index-info"], &entries)
    }

    /// Makes a commit of `scope` with `message`, and returns its short id.
    ///
    /// All changes are staged first, and Git then commits what is staged, in one run that nothing has to follow. `git commit --all` would leave new files out,
    /// and on Windows it would leave its lock behind when it is cancelled. Temporary files of saves are left out (GITBASE-099).
    fn commit(&self, message: &str, scope: CommitScope, is_amend: bool) -> Result<Option<String>, OperationOutcome> {
        let lock = self.ask(&["rev-parse", "--path-format=absolute", "--git-path", "index.lock"], read_text)?;
        self.cancellation.set_index_lock(lock.into());
        let last_commit = self.head()?;
        let all_files = match scope {
            CommitScope::Staged => None,
            CommitScope::AllChanges => Some("--all"),
            CommitScope::ChangesToKnownFiles => Some("--update"),
        };
        let Some(all_files) = all_files else { return self.commit_staged(message, last_commit.as_deref(), is_amend, false) };
        // What is staged by now was staged by another program since the user decided, and it could not be told apart from the rest afterwards.
        if !self.run_question(&["diff", "--cached", "--quiet", "--no-ext-diff", "--ignore-submodules=none"])? {
            return Err(failed("Some files were staged or came into conflict meanwhile. Look at them, then commit again."));
        }
        let temporary_files = self.temporary_files()?;
        let staged = if temporary_files.is_empty() || scope == CommitScope::ChangesToKnownFiles {
            self.change(&["add", all_files], b"")
        } else {
            self.change(&["add", all_files, "--pathspec-from-file=-", "--pathspec-file-nul"], &everything_except(&temporary_files))
        };
        let committed = staged.and_then(|()| {
            if !temporary_files.is_empty() && self.is_nothing_to_commit()? {
                // Git would name the temporary files as ones that could be added.
                return Err(failed("There is nothing to commit, because no file has changed that would be in the commit."));
            }
            self.commit_staged(message, last_commit.as_deref(), is_amend, true)
        });
        committed.map_err(|outcome| match self.change(&["reset", "--quiet", "--", "."], b"") {
            Ok(()) => outcome,
            Err(problem) => with_problem(outcome, &problem),
        })
    }

    /// Returns the temporary files of saves in the folders of the repository that Git does not track.
    fn temporary_files(&self) -> Result<Vec<RepositoryPath>, OperationOutcome> {
        let new_files = self.ask(&["ls-files", "--others", "--exclude-standard", "-z"], |output| read_paths(output, |record| record.get(..)))?;
        Ok(new_files.into_iter().filter(RepositoryPath::is_temporary_file).collect())
    }

    /// Returns whether a commit of what is staged would be empty. One that ends a merge may be.
    fn is_nothing_to_commit(&self) -> Result<bool, OperationOutcome> {
        Ok(self.run_question(&["diff", "--cached", "--quiet", "--no-ext-diff", "--ignore-submodules=none"])?
            && !self.run_question(&["rev-parse", "--verify", "--quiet", "MERGE_HEAD"])?)
    }

    /// Commits what is staged with `message`. `last_commit` is the commit before it. `is_amend` replaces that commit instead of adding one (GITCHANGES-070);
    /// `allows_empty` says whether amending may change only the message, which Commit All does when nothing has changed (GITCHANGES-072).
    fn commit_staged(&self, message: &str, last_commit: Option<&str>, is_amend: bool, allows_empty: bool) -> Result<Option<String>, OperationOutcome> {
        // Git would give up at once, so a lock that can be seen is waited for first.
        let mut patience = self.lock_patience;
        wait_while(|| self.cancellation.is_locked() && !self.cancellation.is_requested(), &mut patience);
        // The message is in UTF-8, whatever the user has set up for messages from elsewhere.
        let mut arguments = vec!["-c", "i18n.commitEncoding=UTF-8", "commit"];
        if is_amend {
            arguments.push("--amend");
            if allows_empty {
                arguments.push("--allow-empty");
            }
        }
        arguments.extend(["--file=-", "--cleanup=verbatim"]);
        let input = format!("{message}\n");
        let commit = || {
            if self.cancellation.is_requested() {
                Err(OperationOutcome::Cancelled)
            } else {
                self.run(self.cancellation.program(), &arguments, input.as_bytes())
            }
        };
        let run = Self::run_until_unlocked(commit, |run| !self.cancellation.is_requested() && run.met_lock_before_hooks(), patience);
        if self.cancellation.is_requested() {
            // It may have been too late to stop it, for example while a hook ran that comes after the commit.
            return if self.head()?.as_deref() == last_commit { Err(OperationOutcome::Cancelled) } else { Ok(self.short_id()) };
        }
        let ended = run?;
        if ended.status.success() {
            return Ok(self.short_id());
        }
        let reason = if names_lock(ended.message.as_str()) {
            FailureReason::Locked
        } else if self.is_author_known()? {
            FailureReason::Other
        } else {
            FailureReason::UnknownAuthor
        };
        Err(OperationOutcome::Failed { reason, message: ended.message })
    }

    /// Writes the name and the e-mail address into Git's own configuration, at `scope` (GITBASE-043).
    fn set_identity(&self, name: &str, email: &str, scope: IdentityScope) -> Result<(), OperationOutcome> {
        let place = match scope {
            IdentityScope::AllRepositories => "--global",
            IdentityScope::ThisRepository => "--local",
        };
        let set = |setting: &str, value: &str| self.change(&["config", place, "--replace-all", setting, value], b"");
        set("user.name", name)?;
        set("user.email", email)
    }

    /// Returns the commit that is checked out, or `None` while there is none yet.
    pub(crate) fn head(&self) -> Result<Option<String>, OperationOutcome> {
        let run = self.questions.run_in_folder(&["rev-parse", "--verify", "--quiet", "HEAD"], read_text).map_err(to_failure)?;
        if run.status.success() { run.into_output().map(Some).map_err(to_failure) } else { Ok(None) }
    }

    /// Returns the short id of the commit that was just made.
    fn short_id(&self) -> Option<String> {
        self.ask(&["rev-parse", "--short", "HEAD"], read_text).ok()
    }

    /// Returns whether Git knows who makes commits.
    fn is_author_known(&self) -> Result<bool, OperationOutcome> {
        Ok(self.run_question(&["var", "GIT_AUTHOR_IDENT"])? && self.run_question(&["var", "GIT_COMMITTER_IDENT"])?)
    }

    /// Runs Git with `arguments`, which change nothing, and returns whether it says yes.
    pub(crate) fn run_question(&self, arguments: &[&str]) -> Result<bool, OperationOutcome> {
        self.questions.run_in_folder(arguments, read_text).map(|run| run.status.success()).map_err(to_failure)
    }

    /// Runs Git with `arguments`, which change nothing, and makes of its output what `read` does.
    pub(crate) fn ask<Output>(&self, arguments: &[&str], read: impl FnOnce(&mut dyn BufRead) -> io::Result<Output>) -> Result<Output, OperationOutcome> {
        self.questions.run_in_folder(arguments, read).and_then(GitRun::into_output).map_err(to_failure)
    }

    /// Runs Git with `arguments`, which change something, and hands it `input`. While another program has the lock, it is tried again (GITBASE-037).
    pub(crate) fn change(&self, arguments: &[&str], input: &[u8]) -> Result<(), OperationOutcome> {
        let ChangingRun { status, message } = self.change_run(arguments, input)?;
        if status.success() {
            return Ok(());
        }
        let reason = if names_lock(message.as_str()) { FailureReason::Locked } else { FailureReason::Other };
        Err(OperationOutcome::Failed { reason, message })
    }

    /// Runs Git with `arguments`, which change something, as [`Self::change`] does, and returns how it ended, whatever its status says.
    pub(crate) fn change_run(&self, arguments: &[&str], input: &[u8]) -> Result<ChangingRun, OperationOutcome> {
        Self::run_until_unlocked(|| self.run(&RunningProgram::default(), arguments, input), ChangingRun::met_lock, self.lock_patience)
    }

    /// Does `run`, and again as long as it says that another program has a lock, which is what `is_locked` finds out, and waits for at
    /// most `patience` in between (GITBASE-037). Returns the last run.
    ///
    /// Only waiting uses up the patience, so a slow Git is tried as well as a quick one: at least twice, and once more when the lock it names at the end is
    /// gone by then. Each other try follows some waiting, which bounds their number.
    fn run_until_unlocked(
        run: impl Fn() -> Result<ChangingRun, OperationOutcome>,
        is_locked: impl Fn(&ChangingRun) -> bool,
        mut patience: Duration,
    ) -> Result<ChangingRun, OperationOutcome> {
        let mut last = run()?;
        while is_locked(&last) {
            // Not every message says where the lock is, so there is a pause in any case.
            let mut is_first = true;
            wait_while(|| mem::take(&mut is_first) || names_existing_lock(last.message.as_str()), &mut patience);
            last = run()?;
            if patience.is_zero() {
                break;
            }
        }
        if is_locked(&last) && !names_existing_lock(last.message.as_str()) { run() } else { Ok(last) }
    }

    /// Runs Git once with `arguments`, which change something, hands it `input`, and waits for its end. `running` can end it.
    fn run(&self, running: &RunningProgram, arguments: &[&str], input: &[u8]) -> Result<ChangingRun, OperationOutcome> {
        self.run_command(running, self.program.changing_command(arguments), input)
    }

    /// Runs Git once with `arguments`, which change nothing of the repository but the index at `index`, a file of its own, and hands it `input`.
    pub(crate) fn run_with_index(&self, index: &Path, arguments: &[&str], input: &[u8]) -> Result<ChangingRun, OperationOutcome> {
        let mut command = self.program.changing_command(arguments);
        command.env("GIT_INDEX_FILE", index);
        self.run_command(&RunningProgram::default(), command, input)
    }

    /// Runs `command`, one of Git, once, hands it `input`, and waits for its end. `running` can end it.
    fn run_command(&self, running: &RunningProgram, mut command: Command, input: &[u8]) -> Result<ChangingRun, OperationOutcome> {
        if self.program.is_missing() {
            return Err(failed("Git was not found on this computer."));
        }
        let mut run_program = || -> io::Result<ChangingRun> {
            let mut input_file = tempfile::tempfile()?;
            input_file.write_all(input)?;
            input_file.rewind()?;
            let output_file = tempfile::tempfile()?;
            // Both streams go into one file, which keeps the order in which Git and the hooks wrote.
            command.current_dir(&self.top_folder).stdin(input_file).stdout(output_file.try_clone()?).stderr(output_file.try_clone()?);
            let (program, _) = running.start(&mut command)?;
            let status = program.wait()?;
            let output = read_end(output_file)?;
            let message = if output.trim_ascii().is_empty() {
                GitMessage::from_output(format!("Git ended without saying why ({status}).").as_bytes())
            } else {
                GitMessage::from_output(&output)
            };
            Ok(ChangingRun { status, message })
        };
        run_program().map_err(|error| failed(&format!("Git could not be run: {error}")))
    }

    /// Reports Git's progress `activity` with `percent` to the service, and that the operation can or cannot be stopped right now (GITBASE-031,
    /// GITBASE-032).
    fn report_progress(&self, activity: &str, percent: Option<u8>, can_cancel: bool) {
        if let Some(flag) = &self.is_cancellable {
            flag.store(can_cancel, Ordering::SeqCst);
        }
        if let Some(progress) = &self.progress {
            let _is_sent: bool = progress.try_send(OperationProgress { activity: activity.to_owned(), percent, is_cancellable: can_cancel }).is_ok();
        }
    }

    /// Reports the percentage that `line` of Git's progress output names, when it is a new one (GITBASE-031).
    fn report_progress_line(&self, activity: &str, line: &[u8], last_percent: &mut Option<u8>) {
        let text = String::from_utf8_lossy(line);
        if let Some(percent) = progress_percent(&text)
            && *last_percent != Some(percent)
        {
            *last_percent = Some(percent);
            self.report_progress(activity, Some(percent), true);
        }
    }

    /// Runs Git with `arguments` that talks to a server, streaming what Git writes about its progress (GITBASE-031). The operation can be stopped while
    /// this runs (GITBASE-032).
    fn run_network(&self, arguments: &[&str], activity: &str) -> Result<ChangingRun, OperationOutcome> {
        if self.program.is_missing() {
            return Err(failed("Git was not found on this computer."));
        }
        self.report_progress(activity, None, true);
        let mut command = self.program.changing_command(arguments);
        command.current_dir(&self.top_folder).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let (program, streams) =
            self.cancellation.program().start(&mut command).map_err(|error| {
                if self.cancellation.is_requested() { OperationOutcome::Cancelled } else { failed(&format!("Git could not be run: {error}")) }
            })?;
        let (Some(mut standard_output), Some(mut standard_error)) = (streams.stdout, streams.stderr) else {
            return Err(failed("Git could not be followed to its end."));
        };
        let output_reader = thread::Builder::new().name("git network output".to_owned()).spawn(move || {
            let mut bytes = Vec::new();
            let _is_read = standard_output.read_to_end(&mut bytes).is_ok();
            bytes
        });
        let mut error_bytes = Vec::new();
        let mut line = Vec::new();
        let mut last_percent: Option<u8> = None;
        let mut chunk = [0_u8; 4096];
        loop {
            let count = match standard_error.read(&mut chunk) {
                Ok(count) => count,
                Err(_) if self.cancellation.is_requested() => return Err(OperationOutcome::Cancelled),
                Err(error) => return Err(failed(&format!("What Git printed could not be read: {error}"))),
            };
            if count == 0 {
                break;
            }
            let Some(bytes) = chunk.get(..count) else { break };
            error_bytes.extend_from_slice(bytes);
            for byte in bytes {
                if *byte == b'\r' || *byte == b'\n' {
                    if !line.is_empty() {
                        self.report_progress_line(activity, &line, &mut last_percent);
                        line.clear();
                    }
                } else if line.len() < 4096 {
                    line.push(*byte);
                }
            }
        }
        if !line.is_empty() {
            self.report_progress_line(activity, &line, &mut last_percent);
        }
        let status = program.wait().map_err(|error| failed(&format!("Git could not be waited for: {error}")))?;
        let output_bytes = output_reader.ok().and_then(|handle| handle.join().ok()).unwrap_or_default();
        if self.cancellation.is_requested() && !status.success() {
            return Err(OperationOutcome::Cancelled);
        }
        let mut output = output_bytes;
        output.extend_from_slice(&error_bytes);
        let message = if output.trim_ascii().is_empty() {
            GitMessage::from_output(format!("Git ended without saying why ({status}).").as_bytes())
        } else {
            GitMessage::from_output(&output)
        };
        Ok(ChangingRun { status, message })
    }

    /// Returns the branch that is checked out, or `None` when a commit is checked out instead.
    fn current_branch(&self) -> Option<String> {
        self.ask(&["symbolic-ref", "--short", "-q", "HEAD"], read_text).ok().filter(|branch| !branch.is_empty())
    }

    /// Returns the tips of the remote-tracking branches of `remote`, as their whole reference names and commit ids, leaving out symbolic references
    /// such as `origin/HEAD` that point at another branch (GITREMOTE-030).
    fn remote_branch_tips(&self, remote: &str) -> Result<Vec<(String, String)>, OperationOutcome> {
        let prefix = format!("refs/remotes/{remote}/");
        let format = "--format=%(refname)%00%(objectname)%00%(symref)";
        let text = self.ask(&["for-each-ref", format, "refs/remotes"], read_text)?;
        Ok(text
            .lines()
            .filter_map(|line| {
                let mut fields = line.split('\0');
                let name = fields.next()?;
                let tip = fields.next()?;
                let symref = fields.next().unwrap_or_default();
                (name.starts_with(&prefix) && symref.is_empty()).then(|| (name.to_owned(), tip.to_owned()))
            })
            .collect())
    }

    /// Returns how many commits `revisions` name, as `git rev-list --count` says.
    fn count_commits(&self, revisions: &[&str]) -> Result<u64, OperationOutcome> {
        let mut arguments = vec!["rev-list", "--count"];
        arguments.extend_from_slice(revisions);
        arguments.push("--");
        let text = self.ask(&arguments, read_text)?;
        text.trim().parse().map_err(|_| failed(&format!("Git did not print a number of commits: {text}")))
    }

    /// Returns how many commits a fetch of `remote` brought, for the checked-out branch or, without one, for all branches that changed (GITREMOTE-030).
    fn new_commits_after_fetch(
        &self,
        remote: &str,
        branch: Option<&str>,
        before: &[(String, String)],
        after: &[(String, String)],
    ) -> Result<u64, OperationOutcome> {
        let old_tip = |name: &str| before.iter().find(|(known, _)| known == name).map(|(_, tip)| tip.as_str());
        let mut has_head: Option<bool> = None;
        if let Some(branch) = branch {
            let name = format!("refs/remotes/{remote}/{branch}");
            let Some((_, new_tip)) = after.iter().find(|(known, _)| *known == name) else { return Ok(0) };
            return self.count_fetched_commits(old_tip(&name), new_tip, &mut has_head);
        }
        let mut total = 0_u64;
        for (name, new_tip) in after {
            total = total.saturating_add(self.count_fetched_commits(old_tip(name), new_tip, &mut has_head)?);
        }
        Ok(total)
    }

    /// Returns how many commits are between `old_tip` and `new_tip`, or, when `old_tip` is `None`, how many commits of `new_tip` the checked-out commit does
    /// not have yet. A repository without commits yet has no `HEAD`, so every commit of `new_tip` is new (GITREMOTE-030). `has_head` remembers whether
    /// `HEAD` exists once it has been checked.
    fn count_fetched_commits(&self, old_tip: Option<&str>, new_tip: &str, has_head: &mut Option<bool>) -> Result<u64, OperationOutcome> {
        match old_tip {
            Some(old) if old == new_tip => Ok(0),
            Some(old) => {
                let range = format!("{old}..{new_tip}");
                self.count_commits(&[&range])
            }
            None => {
                let has_head = if let Some(value) = *has_head {
                    value
                } else {
                    let value = self.head()?.is_some();
                    *has_head = Some(value);
                    value
                };
                if has_head { self.count_commits(&[new_tip, "--not", "HEAD"]) } else { self.count_commits(&[new_tip]) }
            }
        }
    }

    /// Fetches `remote` and says what came (GITREMOTE-030).
    fn fetch(&self, remote: &str) -> OperationOutcome {
        let branch = self.current_branch();
        let before = self.remote_branch_tips(remote).unwrap_or_default();
        let activity = format!("Fetching from {remote}");
        match self.run_network(&["fetch", "--progress", remote], &activity) {
            Ok(run) if run.status.success() => {}
            Ok(run) => return OperationOutcome::Failed { reason: FailureReason::Other, message: run.message },
            Err(outcome) => return outcome,
        }
        let after = match self.remote_branch_tips(remote) {
            Ok(after) => after,
            Err(outcome) => return outcome,
        };
        match self.new_commits_after_fetch(remote, branch.as_deref(), &before, &after) {
            Ok(new_commits) => OperationOutcome::Reported { report: OperationReport::Fetched { remote: remote.to_owned(), branch, new_commits } },
            Err(outcome) => outcome,
        }
    }

    /// Returns whether the user's configuration rebases when pulling the checked-out branch (GITREMOTE-032).
    fn should_rebase_on_pull(&self) -> bool {
        let branch_value = self.current_branch().and_then(|branch| self.ask(&["config", "--get", &format!("branch.{branch}.rebase")], read_text).ok());
        let configured = branch_value.or_else(|| self.ask(&["config", "--get", "pull.rebase"], read_text).ok());
        matches!(configured.as_deref().map(str::trim).map(str::to_ascii_lowercase).as_deref(), Some("true" | "yes" | "on" | "1" | "interactive" | "preserve"))
    }

    /// Returns whether Git says that local changes are in the way (GITBRANCH-022, GITREMOTE-033).
    fn names_local_changes(message: &str) -> bool {
        let lower = message.to_ascii_lowercase();
        [
            "your local changes to the following files would be overwritten",
            "would be overwritten by merge",
            "would be overwritten by checkout",
            "cannot pull with rebase: you have unstaged changes",
            "cannot pull with rebase: your index contains uncommitted changes",
            "cannot rebase: you have unstaged changes",
            "cannot rebase: your index contains uncommitted changes",
            "please commit your changes or stash them",
            "please commit or stash them",
        ]
        .iter()
        .any(|hint| lower.contains(hint))
    }

    /// Returns whether the repository has files in conflict.
    fn has_unmerged_files(&self) -> Result<bool, OperationOutcome> {
        self.ask(&["ls-files", "--unmerged", "-z"], |output| {
            let mut bytes = Vec::new();
            output.read_to_end(&mut bytes)?;
            Ok(!bytes.is_empty())
        })
    }

    /// Returns the operation that is in progress in the repository, if Git says there is one.
    fn operation_in_progress(&self) -> Option<OngoingOperationKind> {
        let data = self.ask(&["rev-parse", "--path-format=absolute", "--git-dir"], read_text).ok()?;
        OperationFiles::read(Path::new(&data)).map(|files| files.kind)
    }

    /// Returns the outcome of a pull or rebase step that failed with `run`, as conflicts that stopped it, local changes in the way, or a failure.
    fn pull_step_outcome(&self, run: &ChangingRun) -> OperationOutcome {
        if self.has_unmerged_files().unwrap_or(false) || self.operation_in_progress().is_some() {
            OperationOutcome::Stopped
        } else if Self::names_local_changes(run.message.as_str()) {
            OperationOutcome::Failed { reason: FailureReason::ChangesInTheWay { files: Vec::new() }, message: run.message.clone() }
        } else if names_lock(run.message.as_str()) {
            OperationOutcome::Failed { reason: FailureReason::Locked, message: run.message.clone() }
        } else {
            OperationOutcome::Failed { reason: FailureReason::Other, message: run.message.clone() }
        }
    }

    /// Fetches `remote` and brings `upstream_branch` into the checked-out branch, by merging or rebasing (GITREMOTE-032).
    fn do_pull(&self, remote: &str, upstream_branch: &str) -> Result<(), OperationOutcome> {
        let activity = format!("Fetching from {remote}");
        match self.run_network(&["fetch", "--progress", remote], &activity) {
            Ok(run) if run.status.success() => {}
            Ok(run) => return Err(OperationOutcome::Failed { reason: FailureReason::Other, message: run.message }),
            Err(outcome) => return Err(outcome),
        }
        if self.cancellation.is_requested() {
            return Err(OperationOutcome::Cancelled);
        }
        let pulling = format!("Pulling from {remote}");
        self.report_progress(&pulling, None, false);
        let target = format!("refs/remotes/{remote}/{upstream_branch}");
        let arguments: Vec<&str> = if self.should_rebase_on_pull() { vec!["rebase", &target] } else { vec!["merge", "--no-edit", &target] };
        let run = self.change_run(&arguments, b"")?;
        if run.status.success() { Ok(()) } else { Err(self.pull_step_outcome(&run)) }
    }

    /// Pulls from `remote` (GITREMOTE-032).
    fn pull(&self, remote: &str, upstream_branch: &str) -> OperationOutcome {
        match self.do_pull(remote, upstream_branch) {
            Ok(()) => OperationOutcome::Succeeded { commit: None },
            Err(outcome) => outcome,
        }
    }

    /// Returns the refspec that pushes HEAD to `branch` on the server.
    fn push_refspec(branch: &str) -> String {
        format!("HEAD:refs/heads/{branch}")
    }

    /// Pushes the checked-out branch to `remote`, and makes it follow there when `set_upstream` says so (GITREMOTE-040).
    fn do_push(&self, remote: &str, branch: &str, set_upstream: bool) -> Result<ChangingRun, OperationOutcome> {
        let activity = format!("Pushing to {remote}");
        let refspec = Self::push_refspec(branch);
        let mut arguments = vec!["push", "--progress"];
        if set_upstream {
            arguments.push("--set-upstream");
        }
        arguments.extend([remote, refspec.as_str()]);
        self.run_network(&arguments, &activity)
    }

    /// Pushes the checked-out branch to `remote` (GITREMOTE-040).
    fn push(&self, remote: &str, branch: &str, set_upstream: bool) -> OperationOutcome {
        match self.do_push(remote, branch, set_upstream) {
            Ok(run) if run.status.success() => {
                OperationOutcome::Reported { report: OperationReport::Pushed { branch: branch.to_owned(), remote: remote.to_owned(), after_commit: None } }
            }
            Ok(run) => OperationOutcome::Failed { reason: FailureReason::Other, message: run.message },
            Err(outcome) => outcome,
        }
    }

    /// Pushes the tags that `remote` does not have (GITREMOTE-046).
    fn push_tags(&self, remote: &str) -> OperationOutcome {
        let activity = format!("Pushing tags to {remote}");
        match self.run_network(&["push", "--progress", "--tags", remote], &activity) {
            Ok(run) if run.status.success() => OperationOutcome::Reported { report: OperationReport::TagsPushed { remote: remote.to_owned() } },
            Ok(run) => OperationOutcome::Failed { reason: FailureReason::Other, message: run.message },
            Err(outcome) => outcome,
        }
    }

    /// Replaces `branch` on `remote`, if the server still has what was last fetched (GITREMOTE-044).
    fn force_push(&self, remote: &str, branch: &str) -> OperationOutcome {
        let activity = format!("Force pushing to {remote}");
        let refspec = Self::push_refspec(branch);
        let arguments = ["push", "--progress", "--force-with-lease", "--force-if-includes", remote, refspec.as_str()];
        match self.run_network(&arguments, &activity) {
            Ok(run) if run.status.success() => {
                OperationOutcome::Reported { report: OperationReport::Pushed { branch: branch.to_owned(), remote: remote.to_owned(), after_commit: None } }
            }
            Ok(run) => OperationOutcome::Failed { reason: FailureReason::Other, message: run.message },
            Err(outcome) => outcome,
        }
    }

    /// Pulls from `pull_remote` and then pushes the checked-out branch to `push_remote` (GITREMOTE-050).
    fn sync(&self, pull_remote: &str, upstream_branch: &str, push_remote: &str, branch: &str, set_upstream: bool) -> OperationOutcome {
        if let Err(outcome) = self.do_pull(pull_remote, upstream_branch) {
            return outcome;
        }
        match self.do_push(push_remote, branch, set_upstream) {
            Ok(run) if run.status.success() => {
                OperationOutcome::Reported { report: OperationReport::Pushed { branch: branch.to_owned(), remote: push_remote.to_owned(), after_commit: None } }
            }
            Ok(run) => OperationOutcome::Failed { reason: FailureReason::Other, message: run.message },
            Err(outcome) => outcome,
        }
    }

    /// Converts the outcome of the part that follows a commit: the commit stays, and the message bar says which part failed (GITCHANGES-039).
    fn after_commit(outcome: OperationOutcome) -> OperationOutcome {
        match outcome {
            OperationOutcome::Failed { message, .. } => OperationOutcome::Failed { reason: FailureReason::AfterCommit, message },
            OperationOutcome::Cancelled => {
                OperationOutcome::Failed { reason: FailureReason::AfterCommit, message: GitMessage::from_output(b"The operation was cancelled.") }
            }
            OperationOutcome::Succeeded { .. } | OperationOutcome::Reported { .. } | OperationOutcome::Stopped => outcome,
        }
    }

    /// Commits and then pushes, as one operation (GITCHANGES-039).
    fn commit_and_push(&self, new_commit: NewCommit<'_>, target: PushTarget<'_>) -> OperationOutcome {
        let commit = match self.commit(new_commit.message, new_commit.scope, new_commit.is_amend) {
            Ok(commit) => commit,
            Err(outcome) => return outcome,
        };
        match self.do_push(target.remote, target.branch, target.set_upstream) {
            Ok(run) if run.status.success() => OperationOutcome::Reported {
                report: OperationReport::Pushed { branch: target.branch.to_owned(), remote: target.remote.to_owned(), after_commit: commit },
            },
            Ok(run) => OperationOutcome::Failed { reason: FailureReason::AfterCommit, message: run.message },
            Err(outcome) => Self::after_commit(outcome),
        }
    }

    /// Commits and then syncs, as one operation (GITCHANGES-039, GITREMOTE-050).
    fn commit_and_sync(&self, new_commit: NewCommit<'_>, pull_remote: &str, upstream_branch: &str, target: PushTarget<'_>) -> OperationOutcome {
        let commit = match self.commit(new_commit.message, new_commit.scope, new_commit.is_amend) {
            Ok(commit) => commit,
            Err(outcome) => return outcome,
        };
        if let Err(outcome) = self.do_pull(pull_remote, upstream_branch) {
            if matches!(outcome, OperationOutcome::Stopped) {
                return OperationOutcome::Stopped;
            }
            return Self::after_commit(outcome);
        }
        match self.do_push(target.remote, target.branch, target.set_upstream) {
            Ok(run) if run.status.success() => OperationOutcome::Reported {
                report: OperationReport::Pushed { branch: target.branch.to_owned(), remote: target.remote.to_owned(), after_commit: commit },
            },
            Ok(run) => OperationOutcome::Failed { reason: FailureReason::AfterCommit, message: run.message },
            Err(outcome) => Self::after_commit(outcome),
        }
    }

    /// Aborts the merge, rebase, cherry-pick or revert in progress (GITCONFLICT-030).
    fn abort_operation(&self, operation: OngoingOperationKind) -> Result<(), OperationOutcome> {
        let arguments: &[&str] = match operation {
            OngoingOperationKind::Merge => &["merge", "--abort"],
            OngoingOperationKind::Rebase => &["rebase", "--abort"],
            OngoingOperationKind::CherryPick => &["cherry-pick", "--abort"],
            OngoingOperationKind::Revert => &["revert", "--abort"],
        };
        self.change(arguments, b"")
    }

    /// Continues the rebase, cherry-pick or revert in progress (GITCONFLICT-003, GITCONFLICT-050). Git would open the user's editor for the commit
    /// message, which a window of Rustide cannot show, so it takes the prepared message.
    fn continue_operation(&self, operation: OngoingOperationKind) -> Result<(), OperationOutcome> {
        let verb = match operation {
            OngoingOperationKind::Rebase => "rebase",
            OngoingOperationKind::CherryPick => "cherry-pick",
            OngoingOperationKind::Revert => "revert",
            OngoingOperationKind::Merge => return Err(failed("A merge is finished by committing, not by continuing.")),
        };
        let run = self.run_with_editor(&[verb, "--continue"])?;
        if run.status.success() {
            Ok(())
        } else if self.has_unmerged_files().unwrap_or(false) {
            Err(OperationOutcome::Stopped)
        } else {
            Err(OperationOutcome::Failed { reason: FailureReason::Other, message: run.message })
        }
    }

    /// Runs Git with `arguments` that continue an operation, with the commit message that Git prepared and no editor.
    fn run_with_editor(&self, arguments: &[&str]) -> Result<ChangingRun, OperationOutcome> {
        let run = || self.run_in_editor(arguments);
        Self::run_until_unlocked(run, ChangingRun::met_lock, self.lock_patience)
    }

    /// Runs Git once with `arguments` with `GIT_EDITOR` set so that it accepts the prepared commit message.
    fn run_in_editor(&self, arguments: &[&str]) -> Result<ChangingRun, OperationOutcome> {
        if self.program.is_missing() {
            return Err(failed("Git was not found on this computer."));
        }
        let run_program = || -> io::Result<ChangingRun> {
            let mut input_file = tempfile::tempfile()?;
            input_file.write_all(b"")?;
            input_file.rewind()?;
            let output_file = tempfile::tempfile()?;
            let mut command = self.program.changing_command(arguments);
            command.env("GIT_EDITOR", "true");
            command.current_dir(&self.top_folder).stdin(input_file).stdout(output_file.try_clone()?).stderr(output_file.try_clone()?);
            let (program, _) = RunningProgram::default().start(&mut command)?;
            let status = program.wait()?;
            let output = read_end(output_file)?;
            let message = if output.trim_ascii().is_empty() {
                GitMessage::from_output(format!("Git ended without saying why ({status}).").as_bytes())
            } else {
                GitMessage::from_output(&output)
            };
            Ok(ChangingRun { status, message })
        };
        run_program().map_err(|error| failed(&format!("Git could not be run: {error}")))
    }

    /// Leaves out the commit that a rebase, cherry-pick or revert stopped at (GITCONFLICT-003, GITCONFLICT-050).
    fn skip_commit(&self, operation: OngoingOperationKind) -> Result<(), OperationOutcome> {
        let arguments: &[&str] = match operation {
            OngoingOperationKind::Rebase => &["rebase", "--skip"],
            OngoingOperationKind::CherryPick => &["cherry-pick", "--skip"],
            OngoingOperationKind::Revert => &["revert", "--skip"],
            OngoingOperationKind::Merge => return Err(failed("A merge has no commit to skip.")),
        };
        let run = self.change_run(arguments, b"")?;
        if run.status.success() {
            Ok(())
        } else if self.has_unmerged_files().unwrap_or(false) {
            Err(OperationOutcome::Stopped)
        } else {
            Err(OperationOutcome::Failed { reason: FailureReason::Other, message: run.message })
        }
    }

    /// Returns whether the index has a version of `path` in `stage`, which is 2 for Git's "ours" and 3 for its "theirs".
    pub(crate) fn has_stage(&self, path: &RepositoryPath, stage: u8) -> Result<bool, OperationOutcome> {
        self.ask(&["ls-files", "--unmerged", "-z"], |output| {
            let mut found = false;
            let mut record = Vec::new();
            while read_record(output, &mut record)? {
                let Some(tab) = record.iter().position(|byte| *byte == b'\t') else { continue };
                if record.get(tab.saturating_add(1)..) != Some(path.as_bytes()) {
                    continue;
                }
                let Some(description) = record.get(..tab) else { continue };
                let text = String::from_utf8_lossy(description);
                if text.split(' ').nth(2).and_then(|stage_text| stage_text.parse::<u8>().ok()) == Some(stage) {
                    found = true;
                }
            }
            Ok(found)
        })
    }

    /// Replaces a file in conflict by one side's whole version and resolves it (GITCONFLICT-022).
    fn resolve_conflict(&self, path: &RepositoryPath, side: ConflictSide) -> Result<(), OperationOutcome> {
        let is_rebase = self.operation_in_progress() == Some(OngoingOperationKind::Rebase);
        let take_ours = matches!((side, is_rebase), (ConflictSide::Current, false) | (ConflictSide::Incoming, true));
        let has_version = if take_ours { self.has_stage(path, 2)? } else { self.has_stage(path, 3)? };
        let input = zero_separated(slice::from_ref(path));
        if has_version {
            let flag = if take_ours { "--ours" } else { "--theirs" };
            self.change(&["checkout", flag, "--pathspec-from-file=-", "--pathspec-file-nul"], &input)?;
            self.change(&["add", "--pathspec-from-file=-", "--pathspec-file-nul"], &input)
        } else {
            self.change(&["rm", "-f", "--ignore-unmatch", "--pathspec-from-file=-", "--pathspec-file-nul"], &input)
        }
    }

    /// Adds a remote to the repository (GITREMOTE-060).
    fn add_remote(&self, name: &str, fetch_address: &str, push_address: Option<&str>) -> Result<(), OperationOutcome> {
        self.change(&["remote", "add", name, fetch_address], b"")?;
        let push = push_address.filter(|address| !address.is_empty() && *address != fetch_address);
        if let Some(push) = push
            && let Err(outcome) = self.change(&["remote", "set-url", "--push", name, push], b"")
        {
            let _rolled_back = self.change(&["remote", "remove", name], b"");
            return Err(outcome);
        }
        Ok(())
    }

    /// Changes a remote's name and addresses (GITREMOTE-060).
    fn edit_remote(&self, remote: &str, name: &str, fetch_address: &str, push_address: Option<&str>) -> Result<(), OperationOutcome> {
        if remote != name {
            self.change(&["remote", "rename", remote, name], b"")?;
        }
        self.change(&["remote", "set-url", name, fetch_address], b"")?;
        let push = push_address.filter(|address| !address.is_empty()).unwrap_or(fetch_address);
        self.change(&["remote", "set-url", "--push", name, push], b"")
    }

    /// Removes a remote from the repository (GITREMOTE-060).
    fn remove_remote(&self, name: &str) -> Result<(), OperationOutcome> {
        self.change(&["remote", "remove", name], b"")
    }

    /// Deletes a branch on a server (GITBRANCH-053). It is named whole, because the server can have a tag of the same name (GITBRANCH-073).
    fn delete_remote_branch(&self, remote: &str, branch: &str) -> OperationOutcome {
        let activity = format!("Deleting {branch} on {remote}");
        match self.run_network(&["push", "--progress", remote, "--delete", &format!("{LOCAL_BRANCHES}{branch}")], &activity) {
            Ok(run) if run.status.success() => {
                OperationOutcome::Reported { report: OperationReport::RemoteBranchDeleted { remote: remote.to_owned(), branch: branch.to_owned() } }
            }
            Ok(run) => OperationOutcome::Failed { reason: FailureReason::Other, message: run.message },
            Err(outcome) => outcome,
        }
    }

    /// Returns where `path` is on disk, or `None` when no file on this computer can have that name.
    pub(crate) fn path_on_disk(&self, path: &RepositoryPath) -> Option<PathBuf> {
        path_from_bytes(path.as_bytes()).map(|relative| self.top_folder.join(relative))
    }
}

/// Returns `argument`, which is called `what`, or fails when it is empty or would be taken for an option.
fn checked_argument<'argument>(argument: &'argument str, what: &str) -> Result<&'argument str, OperationOutcome> {
    let trimmed = argument.trim();
    if trimmed.is_empty() {
        return Err(failed(&format!("{what} is missing.")));
    }
    if trimmed.starts_with('-') {
        return Err(failed(&format!("{what} {argument} cannot be used.")));
    }
    Ok(trimmed)
}

/// Returns `paths` as Git reads them from its input: each followed by a zero byte, so that a name can hold anything.
pub(crate) fn zero_separated(paths: &[RepositoryPath]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(paths.iter().map(|path| path.as_bytes().len().saturating_add(1)).sum());
    for path in paths {
        bytes.extend_from_slice(path.as_bytes());
        bytes.push(0);
    }
    bytes
}

/// Returns the patterns, as Git reads them from its input, that stand for every file except `left_out`.
fn everything_except(left_out: &[RepositoryPath]) -> Vec<u8> {
    let mut patterns = b".\0".to_vec();
    for path in left_out {
        patterns.extend_from_slice(b":(top,exclude,literal)");
        patterns.extend_from_slice(path.as_bytes());
        patterns.push(0);
    }
    patterns
}

/// Reads the paths that `path_in` finds in the records of `output`, which each end with a zero byte.
fn read_paths(mut output: &mut dyn BufRead, path_in: impl Fn(&[u8]) -> Option<&[u8]>) -> io::Result<HashSet<RepositoryPath>> {
    let mut paths = HashSet::new();
    let mut record = Vec::new();
    while read_record(&mut output, &mut record)? {
        paths.extend(path_in(&record).map(|path| RepositoryPath::from_bytes(path.to_vec())));
    }
    Ok(paths)
}

/// Reads what `git diff-index --raw -z` prints about staged files, and returns what the last commit has of those in `wanted`, as `git update-index
/// --index-info` takes it. A file that is new in the next commit has the mode 0 there, which takes it out.
fn read_committed_entries(mut output: &mut dyn BufRead, wanted: &HashSet<&[u8]>) -> io::Result<Vec<u8>> {
    let (mut taken_out, mut put_back) = (Vec::new(), Vec::new());
    let (mut change, mut path) = (Vec::new(), Vec::new());
    while read_record(&mut output, &mut change)? {
        let invalid = || io::Error::new(io::ErrorKind::InvalidData, "git printed a list of staged files that cannot be understood");
        let description = str::from_utf8(&change).ok().and_then(|text| text.strip_prefix(':')).ok_or_else(invalid)?;
        let [old_mode, _, old_id, _, letter] = description.split(' ').collect::<Vec<_>>().try_into().map_err(|_| invalid())?;
        if !read_record(&mut output, &mut path)? {
            return Err(invalid());
        }
        // A file in conflict is not staged.
        if letter == "U" || !wanted.contains(path.as_slice()) {
            continue;
        }
        // A file has to go before another one can take the place of its folder.
        let entries = if letter == "A" { &mut taken_out } else { &mut put_back };
        entries.extend_from_slice(format!("{old_mode} {old_id}\t").as_bytes());
        entries.extend_from_slice(&path);
        entries.push(0);
    }
    taken_out.append(&mut put_back);
    Ok(taken_out)
}

/// Returns the number of the first line of the file at `path` that is a conflict marker, or `None` when there is none or no such file. Git leaves at least
/// seven of the same character at the start of a line, with a space or nothing after them. The line of "=" between the versions is not looked for, because it
/// can be a heading, and it never stands alone.
pub(crate) fn marker_line(path: &Path) -> io::Result<Option<usize>> {
    let file = match File::open(path) {
        Ok(file) if file.metadata()?.is_file() => file,
        Ok(_) => return Ok(None),
        Err(_) if is_missing(path) || path.is_dir() => return Ok(None),
        Err(error) => return Err(error),
    };
    let mut reader = BufReader::new(file);
    let mut beginning = Vec::new();
    let mut number = 1_usize;
    loop {
        beginning.clear();
        if reader.by_ref().take(MARKER_PLACE).read_until(b'\n', &mut beginning)? == 0 {
            return Ok(None);
        }
        if is_marker(&beginning) {
            return Ok(Some(number));
        }
        if !beginning.ends_with(b"\n") {
            reader.skip_until(b'\n')?;
        }
        number = number.saturating_add(1);
    }
}

/// Returns whether a line that begins with `beginning` is a conflict marker.
fn is_marker(beginning: &[u8]) -> bool {
    b"<>".iter().any(|character| {
        let count = beginning.iter().take_while(|byte| *byte == character).count();
        count >= 7 && beginning.get(count).is_none_or(u8::is_ascii_whitespace)
    })
}

/// Returns whether there is nothing at `path`.
fn is_missing(path: &Path) -> bool {
    path.symlink_metadata().is_err_and(|error| matches!(error.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory))
}

/// Waits as long as `is_locked` says so and there is some of `patience` left, and takes the time from it.
fn wait_while(mut is_locked: impl FnMut() -> bool, patience: &mut Duration) {
    let start = Instant::now();
    while start.elapsed() < *patience && is_locked() {
        thread::park_timeout(LOCK_PAUSE);
    }
    *patience = patience.saturating_sub(start.elapsed());
}

/// Returns whether `text`, which Git wrote, names a lock file that is in the way (GITBASE-095).
fn names_lock(text: &str) -> bool {
    names_existing_lock(text) || text.lines().any(|line| line.contains("could not lock config file") && line.contains("File exists"))
}

/// Returns whether `text`, which Git wrote, names a lock file in quotation marks that is there right now.
fn names_existing_lock(text: &str) -> bool {
    text.lines().any(|line| {
        let end = line.find(".lock'").map(|start| start.saturating_add(".lock".len()));
        // The path itself can hold a quotation mark.
        end.and_then(|end| line.get(..end))
            .is_some_and(|before| before.match_indices('\'').any(|(quote, _)| before.get(quote.saturating_add(1)..).is_some_and(is_file)))
    })
}

/// Returns whether there is a file at `path`.
fn is_file(path: &str) -> bool {
    Path::new(path).is_file()
}

/// Reads the end of `file`, which is all of it unless somebody wrote very much.
fn read_end(mut file: File) -> io::Result<Vec<u8>> {
    let start = file.metadata()?.len().saturating_sub(MAXIMUM_OUTPUT);
    file.seek(SeekFrom::Start(start))?;
    let mut bytes = Vec::new();
    file.take(MAXIMUM_OUTPUT).read_to_end(&mut bytes)?;
    if start > 0 {
        // An address that is cut in the middle would not be recognized, and what is secret in it would stay.
        let cut_word = bytes.iter().position(u8::is_ascii_whitespace).unwrap_or(bytes.len());
        bytes.drain(..cut_word);
    }
    Ok(bytes)
}

/// Returns why a changing Git run did not succeed, as far as its message says.
fn failure_reason(message: &GitMessage) -> FailureReason {
    if names_lock(message.as_str()) { FailureReason::Locked } else { FailureReason::Other }
}

/// Returns whether Git's refusal of a rebase is because the working folder or the index holds uncommitted changes (GITBRANCH-063).
fn is_rebase_refusal(message: &str) -> bool {
    let text = message.to_lowercase();
    text.contains("cannot rebase") || text.contains("you have unstaged changes") || text.contains("your index contains uncommitted changes")
}

/// Returns the outcome of an operation that failed because of `problem`.
pub(crate) fn failed(problem: &str) -> OperationOutcome {
    OperationOutcome::Failed { reason: FailureReason::Other, message: GitMessage::from_output(problem.as_bytes()) }
}

/// Returns `outcome`, the failure of a checkout-like operation, with the reason that changes are in the way when Git refused because of them
/// (GITBRANCH-022).
fn with_worktree_changes(outcome: OperationOutcome) -> OperationOutcome {
    match outcome {
        OperationOutcome::Failed { reason: FailureReason::Other, message } => {
            let files = overwritten_files(message.as_str());
            if files.is_empty() {
                OperationOutcome::Failed { reason: FailureReason::Other, message }
            } else {
                OperationOutcome::Failed { reason: FailureReason::ChangesInTheWay { files }, message }
            }
        }
        outcome @ (OperationOutcome::Failed { .. }
        | OperationOutcome::Reported { .. }
        | OperationOutcome::Stopped
        | OperationOutcome::Cancelled
        | OperationOutcome::Succeeded { .. }) => outcome,
    }
}

/// Returns the files that Git says would be overwritten, from the message of a refused checkout: the indented lines that follow the line that ends with a
/// colon and says what would be overwritten (GITBRANCH-022).
fn overwritten_files(text: &str) -> Vec<String> {
    let mut files = Vec::new();
    let mut is_list = false;
    for line in text.lines() {
        if is_list {
            if line.starts_with('\t') || line.starts_with("    ") {
                let name = line.trim();
                if !name.is_empty() {
                    files.push(name.to_owned());
                }
                continue;
            }
            if line.trim().is_empty() {
                continue;
            }
            is_list = false;
        }
        if line.contains("would be overwritten by") && line.trim_end().ends_with(':') {
            is_list = true;
        }
    }
    files
}

/// Puts `.gitignore` back as it was before an ignore whose index change failed: its old bytes, or no file when there was none.
fn restore_ignore_file(ignore_file: &Path, existing: Option<&[u8]>) -> io::Result<()> {
    match existing {
        Some(content) => write_whole_file(ignore_file, content),
        None => match fs::remove_file(ignore_file) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error),
        },
    }
}

/// Returns `outcome`, the failure of an ignore whose `.gitignore` could not be put back, with that said after Git's message.
fn with_ignore_problem(outcome: OperationOutcome, error: &io::Error) -> OperationOutcome {
    match outcome {
        OperationOutcome::Failed { reason, message } => {
            let text = format!("{}\n.gitignore could not be put back as it was: {error}", message.as_str());
            OperationOutcome::Failed { reason, message: GitMessage::from_output(text.as_bytes()) }
        }
        OperationOutcome::Cancelled | OperationOutcome::Succeeded { .. } | OperationOutcome::Reported { .. } | OperationOutcome::Stopped => outcome,
    }
}

/// Returns the outcome of an operation that could not find out what it has to know.
fn to_failure(reading: RepositoryReading) -> OperationOutcome {
    match reading {
        RepositoryReading::Unreadable { message } => OperationOutcome::Failed { reason: FailureReason::Other, message },
        RepositoryReading::GitNotFound => failed("Git was not found on this computer."),
        RepositoryReading::Ready(_) | RepositoryReading::NoRepository | RepositoryReading::GitTooOld { .. } => failed("The repository cannot be used."),
    }
}

/// Returns `outcome`, the failure of a squash whose soft reset could not be undone because of `problem`, with that said after its message.
fn with_undo_problem(outcome: OperationOutcome, problem: &OperationOutcome) -> OperationOutcome {
    let detail = match problem {
        OperationOutcome::Failed { message, .. } => message.as_str(),
        OperationOutcome::Cancelled | OperationOutcome::Succeeded { .. } | OperationOutcome::Reported { .. } | OperationOutcome::Stopped => "",
    };
    match outcome {
        OperationOutcome::Failed { reason, message } => {
            let text = format!("{}\nThe branch could not be put back as it was: {detail}", message.as_str());
            OperationOutcome::Failed { reason, message: GitMessage::from_output(text.as_bytes()) }
        }
        OperationOutcome::Cancelled | OperationOutcome::Succeeded { .. } | OperationOutcome::Reported { .. } | OperationOutcome::Stopped => outcome,
    }
}

/// Returns the outcome of a commit that ended with `outcome`, after which the files could not be taken out of the next commit again because of `problem`.
fn with_problem(outcome: OperationOutcome, problem: &OperationOutcome) -> OperationOutcome {
    let (reason, text) = match outcome {
        OperationOutcome::Failed { reason, message } => (reason, message.as_str().to_owned()),
        OperationOutcome::Cancelled | OperationOutcome::Succeeded { .. } | OperationOutcome::Reported { .. } | OperationOutcome::Stopped => {
            (FailureReason::Other, "The commit was cancelled.".to_owned())
        }
    };
    let detail = match problem {
        OperationOutcome::Failed { message, .. } => message.as_str(),
        OperationOutcome::Cancelled | OperationOutcome::Succeeded { .. } | OperationOutcome::Reported { .. } | OperationOutcome::Stopped => "",
    };
    let message = GitMessage::from_output(format!("{text}\nAll changes are still staged, because they could not be unstaged again: {detail}").as_bytes());
    OperationOutcome::Failed { reason, message }
}

#[cfg(test)]
#[path = "../tests/unit/operation_run.rs"]
mod tests;
