//! The [`OperationList`] type.

use std::{
    collections::VecDeque,
    fmt, mem,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use rustide_commands::CommandOrigin;
use rustide_user_interface::DocumentEntry;
use serde_json::{Value, json};

use crate::{GitOperation, OperationOutcome, OperationProgress, agent_operations::AgentClaim, operation_kind::OperationKind};

/// How many operations automation can read about (GITBASE-082).
const RECORD_COUNT: usize = 20;

/// The operations: the one that runs, those that wait for it, and how the last ones ended. One runs at a time (GITBASE-030).
#[derive(Debug, Default)]
pub(crate) struct OperationList {
    /// The number of the last operation.
    last_number: u64,
    /// The operations that wait for their turn, in order, with their numbers.
    waiting: VecDeque<(u64, RequestedOperation)>,
    /// The operations of agents that wait until it is known where the paths they name lead, in order: their numbers, what they do and the top folders of
    /// their repositories (GITBASE-085).
    looked_up: Vec<(u64, OperationKind, PathBuf)>,
    /// The operation that runs.
    running: Option<RunningEntry>,
    /// The operations that have ended while the state after them was not read yet (GITBASE-083).
    ended: Vec<EndedOperation>,
    /// How the last operations went, the oldest first.
    records: VecDeque<OperationRecord>,
    /// Which repository's operations automation shows (GITBASE-015, GITBASE-081).
    shown_repository: ShownRepository,
}

/// Which repository the operations that automation shows belong to (GITBASE-015, GITBASE-081).
#[derive(Debug, Default)]
enum ShownRepository {
    /// Every repository, until a repository is shown.
    #[default]
    All,
    /// Only the repository with this top folder; none while there is no repository.
    Only(Option<PathBuf>),
}

/// An operation that the user asked for.
#[derive(Debug)]
pub(crate) struct RequestedOperation {
    /// What to do.
    pub(crate) operation: GitOperation,
    /// The top folder of the repository.
    pub(crate) top_folder: PathBuf,
    /// The documents that have to be saved first.
    pub(crate) documents: Vec<DocumentEntry>,
    /// Who wants it, on whose behalf the documents are saved.
    pub(crate) origin: CommandOrigin,
    /// The text of the message box that a commit takes its message from.
    pub(crate) typed_message: Option<String>,
    /// Whether it is a commit that finishes a merge or the like.
    pub(crate) is_finishing: bool,
    /// What the message bar says when it succeeded, when it says something other than a commit (GITSTASH-011, GITSTASH-024).
    pub(crate) success_message: Option<String>,
    /// Whether it is the operation that the open branch dialog asked for (GITBRANCH-042).
    pub(crate) is_from_dialog: bool,
    /// The branch that it deletes or restores, for the message bar and Undo (GITBRANCH-052, GITBRANCH-054).
    pub(crate) branch_outcome: Option<BranchOutcome>,
    /// The commit the branch was at before a reset, a squash or an amend, which Undo moves it back to (GITHISTORY-063).
    pub(crate) undo_commit: Option<String>,
    /// What is checked again when its turn comes, when an agent is responsible for it (GITBASE-102).
    pub(crate) claim: Option<AgentClaim>,
}

impl RequestedOperation {
    /// Returns the branch outcome of `operation`, if it has one.
    pub(crate) fn branch_outcome_of(operation: &GitOperation) -> Option<BranchOutcome> {
        if let GitOperation::DeleteBranch { branch, commit } = operation {
            Some(BranchOutcome::Deleted { branch: branch.clone(), commit: commit.clone() })
        } else if let GitOperation::RestoreBranch { branch, .. } = operation {
            Some(BranchOutcome::Restored { branch: branch.clone() })
        } else {
            None
        }
    }
}

/// What a branch operation that succeeded leaves behind for the message bar (GITBRANCH-052, GITBRANCH-054).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum BranchOutcome {
    /// A branch was deleted, which Undo makes again at its commit.
    Deleted {
        /// The branch's name.
        branch: String,
        /// The whole id of the commit it pointed at.
        commit: String,
    },
    /// A deleted branch was made again.
    Restored {
        /// The branch's name.
        branch: String,
    },
}

/// What is known about an operation from its start on.
#[derive(Debug, Clone)]
pub(crate) struct StartedOperation {
    /// Its number.
    pub(crate) number: u64,
    /// What it does.
    pub(crate) kind: OperationKind,
    /// The top folder of the repository.
    pub(crate) top_folder: PathBuf,
    /// The text of the message box that a commit took its message from.
    pub(crate) typed_message: Option<String>,
    /// Whether it is a commit that finishes a merge or the like.
    pub(crate) is_finishing: bool,
    /// What the message bar says when it succeeded, when it says something other than a commit (GITSTASH-011, GITSTASH-024).
    pub(crate) success_message: Option<String>,
    /// Who wants it, which a question asked after it still says (QUESTION-065).
    pub(crate) origin: CommandOrigin,
    /// Whether it is the operation that the open branch dialog asked for (GITBRANCH-042).
    pub(crate) is_from_dialog: bool,
    /// The branch that it deletes or restores (GITBRANCH-052, GITBRANCH-054).
    pub(crate) branch_outcome: Option<BranchOutcome>,
    /// Whether files of the work tree can be other ones afterwards, so that open documents look at theirs (GITBASE-052).
    pub(crate) is_followed_by_documents: bool,
    /// The commit the branch was at before a reset, a squash or an amend, which Undo moves it back to (GITHISTORY-063).
    pub(crate) undo_commit: Option<String>,
}

/// The operation that runs.
struct RunningEntry {
    /// What is known about it.
    started: StartedOperation,
    /// Asks it to stop, if it can be and was not asked yet.
    canceller: Option<Box<dyn FnOnce() + Send>>,
    /// What Git last reported about its progress (GITBASE-031).
    progress: Option<OperationProgress>,
    /// Whether the operation can be stopped right now, when that changes while it runs (GITBASE-032).
    is_cancellable: Option<Arc<AtomicBool>>,
}

impl fmt::Debug for RunningEntry {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("RunningEntry")
            .field("started", &self.started)
            .field("can_cancel", &self.canceller.is_some())
            .field("progress", &self.progress)
            .field("is_cancellable", &self.is_cancellable.is_some())
            .finish_non_exhaustive()
    }
}

/// An operation that has ended.
#[derive(Debug)]
pub(crate) struct EndedOperation {
    /// What is known about it.
    pub(crate) started: StartedOperation,
    /// How it ended, or `None` when nobody knows.
    pub(crate) outcome: Option<OperationOutcome>,
    /// Whether the repository has been read, or is being read, since it ended.
    is_read: bool,
}

/// What automation can read about an operation.
#[derive(Debug)]
struct OperationRecord {
    /// Its number.
    number: u64,
    /// What it does.
    kind: OperationKind,
    /// The top folder of its repository.
    top_folder: PathBuf,
    /// The word for how it went so far.
    result: &'static str,
    /// Why it failed.
    problem: Option<String>,
}

impl OperationList {
    /// Returns why an operation of `kind` cannot be started now, if another one is in the way (GITBASE-030).
    pub(crate) fn check_can_start(&self, kind: OperationKind) -> Result<(), String> {
        self.current().filter(|(_, running)| !running.lets_wait(kind)).map_or(Ok(()), |(number, running)| Err(in_the_way(number, running)))
    }

    /// Adds `requested` behind those that wait, and returns its number.
    pub(crate) fn add(&mut self, requested: RequestedOperation) -> u64 {
        let number = self.new_number(OperationKind::of(&requested.operation), &requested.top_folder);
        self.waiting.push_back((number, requested));
        number
    }

    /// Adds `requested` behind those that wait under `number`, which [`Self::begin_look_up`] gave it before, or under a new one.
    pub(crate) fn add_as(&mut self, number: Option<u64>, requested: RequestedOperation) -> u64 {
        let Some(number) = number else { return self.add(requested) };
        self.waiting.push_back((number, requested));
        number
    }

    /// Takes note of an agent's operation of `kind` in the repository `top_folder` that cannot wait for its turn before it is known where the paths it names
    /// lead, and returns its number. For whoever reads the state it is going on (GITBASE-085).
    pub(crate) fn begin_look_up(&mut self, kind: OperationKind, top_folder: &Path) -> u64 {
        let number = self.new_number(kind, top_folder);
        self.looked_up.push((number, kind, top_folder.to_path_buf()));
        number
    }

    /// Takes note that it is known where the paths lead that the operation `number` names.
    pub(crate) fn end_look_up(&mut self, number: u64) {
        self.looked_up.retain(|(looked_up, _, _)| *looked_up != number);
    }

    /// Returns whether it is being looked up where the paths of an operation lead.
    pub(crate) const fn is_looking_up(&self) -> bool {
        !self.looked_up.is_empty()
    }

    /// Returns why an agent cannot start an operation of `kind` now, if one of an agent whose paths are looked up is in the way as it would be while it runs
    /// (GITBASE-030, GITBASE-085).
    pub(crate) fn check_look_ups(&self, kind: OperationKind) -> Result<(), String> {
        self.looked_up.iter().find(|(_, earlier, _)| !earlier.lets_wait(kind)).map_or(Ok(()), |(number, earlier, _)| Err(in_the_way(*number, *earlier)))
    }

    /// Returns the next number, under which automation shows an operation of `kind` in the repository `top_folder` as running from now on.
    fn new_number(&mut self, kind: OperationKind, top_folder: &Path) -> u64 {
        self.last_number = self.last_number.saturating_add(1);
        if self.records.len() >= RECORD_COUNT {
            self.records.pop_front();
        }
        self.records.push_back(OperationRecord { number: self.last_number, kind, top_folder: top_folder.to_path_buf(), result: "running", problem: None });
        self.last_number
    }

    /// Shows in automation only the operations of the repository with `top_folder`, and none while there is no repository
    /// (GITBASE-015, GITBASE-081).
    pub(crate) fn show_repository(&mut self, top_folder: Option<&Path>) {
        self.shown_repository = ShownRepository::Only(top_folder.map(Path::to_path_buf));
    }

    /// Removes the operations that wait for their turn and are not for the repository `top_folder`, or are all of them when it is `None`, and
    /// returns their numbers (GITBASE-015, GITBASE-030, GITBASE-033).
    pub(crate) fn drop_waiting_except(&mut self, top_folder: Option<&Path>) -> Vec<u64> {
        let mut dropped = Vec::new();
        self.waiting.retain(|(number, requested)| {
            let is_kept = top_folder.is_some_and(|top_folder| requested.top_folder == top_folder);
            if !is_kept {
                dropped.push(*number);
            }
            is_kept
        });
        dropped
    }

    /// Makes the next operation that waits the one that runs, and returns its number and what to do, or `None` when one runs already or none waits.
    pub(crate) fn start_next(&mut self) -> Option<(u64, RequestedOperation)> {
        if self.running.is_some() {
            return None;
        }
        let (number, mut requested) = self.waiting.pop_front()?;
        let branch_outcome = requested.branch_outcome.take();
        let started = StartedOperation {
            number,
            kind: OperationKind::of(&requested.operation),
            top_folder: requested.top_folder.clone(),
            typed_message: requested.typed_message.take(),
            is_finishing: requested.is_finishing,
            success_message: requested.success_message.take(),
            origin: requested.origin,
            is_from_dialog: requested.is_from_dialog,
            branch_outcome,
            is_followed_by_documents: requested.operation.is_followed_by_documents(&requested.top_folder),
            undo_commit: requested.undo_commit.take(),
        };
        self.running = Some(RunningEntry { started, canceller: None, progress: None, is_cancellable: None });
        Some((number, requested))
    }

    /// Returns the operation that runs.
    pub(crate) fn running(&self) -> Option<&StartedOperation> {
        self.running.as_ref().map(|running| &running.started)
    }

    /// Returns whether no operation runs or waits, for its turn or until its paths are looked up.
    pub(crate) fn is_idle(&self) -> bool {
        self.running.is_none() && self.waiting.is_empty() && self.looked_up.is_empty()
    }

    /// Notes what asks the operation that runs to stop.
    pub(crate) fn set_canceller(&mut self, canceller: Option<Box<dyn FnOnce() + Send>>) {
        if let Some(running) = &mut self.running {
            running.canceller = canceller;
        }
    }

    /// Notes whether the operation that runs can be stopped right now, when that changes while it runs (GITBASE-032).
    pub(crate) fn set_is_cancellable(&mut self, is_cancellable: Option<Arc<AtomicBool>>) {
        if let Some(running) = &mut self.running {
            running.is_cancellable = is_cancellable;
        }
    }

    /// Notes what Git last reported about the progress of the operation `number` that runs (GITBASE-031).
    pub(crate) fn set_progress(&mut self, number: u64, progress: OperationProgress) {
        if let Some(running) = &mut self.running
            && running.started.number == number
        {
            running.progress = Some(progress);
        }
    }

    /// Returns what Git last reported about the progress of the operation that runs, if it has (GITBASE-031).
    pub(crate) fn running_progress(&self) -> Option<&OperationProgress> {
        self.running.as_ref().and_then(|running| running.progress.as_ref())
    }

    /// Returns why nothing can be cancelled now, if so (GITBASE-032).
    pub(crate) fn check_can_cancel(&self) -> Result<(), String> {
        match &self.running {
            Some(RunningEntry { is_cancellable: Some(flag), started, .. }) if !flag.load(Ordering::SeqCst) => {
                Err(format!("{} cannot be cancelled.", started.kind.activity()))
            }
            Some(RunningEntry { progress: Some(progress), started, .. }) if !progress.is_cancellable => {
                Err(format!("{} cannot be cancelled.", started.kind.activity()))
            }
            Some(RunningEntry { canceller: Some(_), .. }) => Ok(()),
            Some(RunningEntry { started, .. }) if started.kind == OperationKind::Commit => {
                Err("The commit is being cancelled, or has not begun yet.".to_owned())
            }
            Some(RunningEntry { started, .. }) => Err(format!("{} cannot be cancelled.", started.kind.activity())),
            None => Err("There is no operation to cancel.".to_owned()),
        }
    }

    /// Asks the operation that runs to stop, and returns whether it can be.
    pub(crate) fn cancel(&mut self) -> bool {
        let canceller = self.running.as_mut().and_then(|running| running.canceller.take());
        canceller.map(|cancel| cancel()).is_some()
    }

    /// Notes that the operation that runs has ended with `outcome`, and returns what is known about it.
    pub(crate) fn end(&mut self, outcome: Option<OperationOutcome>) -> Option<StartedOperation> {
        let started = self.running.take()?.started;
        self.ended.push(EndedOperation { started: started.clone(), outcome, is_read: false });
        Some(started)
    }

    /// Ends the operation that runs before it has begun, and returns what is known about it.
    pub(crate) fn give_up(&mut self) -> Option<StartedOperation> {
        self.running.take().map(|running| running.started)
    }

    /// Notes that the repository is read from now on, and with it what all operations have done that have ended.
    pub(crate) fn note_read(&mut self) {
        for ended in &mut self.ended {
            ended.is_read = true;
        }
    }

    /// Returns the operations whose effect was read, which are then over, and with `is_unread_too` the others that have ended as well.
    pub(crate) fn take_over(&mut self, is_unread_too: bool) -> Vec<EndedOperation> {
        let (over, unread) = mem::take(&mut self.ended).into_iter().partition(|ended| ended.is_read || is_unread_too);
        self.ended = unread;
        over
    }

    /// Notes how the operation `number` went: `outcome`, and `problem` when it failed.
    pub(crate) fn record(&mut self, number: u64, outcome: Option<&OperationOutcome>, problem: Option<String>) {
        if let Some(record) = self.records.iter_mut().find(|record| record.number == number) {
            record.result = match outcome {
                Some(OperationOutcome::Succeeded { .. } | OperationOutcome::Reported { .. } | OperationOutcome::Stopped) => "succeeded",
                Some(OperationOutcome::Cancelled) => "cancelled",
                Some(OperationOutcome::Failed { .. }) | None => "failed",
            };
            record.problem = problem;
        }
    }

    /// Notes that a question came before the operation `number`, so that it did not start: what follows the answer is an operation of its own (GITBASE-085).
    pub(crate) fn record_asked(&mut self, number: u64) {
        if let Some(record) = self.records.iter_mut().find(|record| record.number == number) {
            record.result = "asked";
        }
    }

    /// Returns the operation that runs as automation shows it, or null. Until its effect was read, one that has ended counts as running, and so does one
    /// whose paths are looked up while no other runs.
    pub(crate) fn running_to_json(&self) -> Value {
        let is_shown_running = self.running().is_some_and(|started| self.belongs(&started.top_folder));
        let can_cancel = is_shown_running && self.check_can_cancel().is_ok();
        let progress = self.running_progress().map(|progress| json!({ "activity": progress.activity, "percent": progress.percent, "text": progress.text() }));
        self.current_shown()
            .map_or(Value::Null, |(number, kind)| json!({ "number": number, "kind": kind.name(), "progress": progress, "canCancel": can_cancel }))
    }

    /// Returns how the last operations went, as automation shows it.
    pub(crate) fn records_to_json(&self) -> Value {
        self.records
            .iter()
            .filter(|record| self.belongs(&record.top_folder))
            .map(|record| json!({ "number": record.number, "kind": record.kind.name(), "result": record.result, "problem": record.problem }))
            .collect()
    }

    /// Returns whether an operation of the repository with `top_folder` is shown in automation (GITBASE-015).
    fn belongs(&self, top_folder: &Path) -> bool {
        match &self.shown_repository {
            ShownRepository::All => true,
            ShownRepository::Only(Some(shown)) => shown == top_folder,
            ShownRepository::Only(None) => false,
        }
    }

    /// Returns the number and the kind of the operation that is going on as far as anybody can see.
    fn current(&self) -> Option<(u64, OperationKind)> {
        self.running().or_else(|| self.ended.last().map(|ended| &ended.started)).map(|started| (started.number, started.kind))
    }

    /// Returns the number and the kind of the operation that is going on in the shown repository, as far as anybody can see.
    fn current_shown(&self) -> Option<(u64, OperationKind)> {
        self.running()
            .filter(|started| self.belongs(&started.top_folder))
            .or_else(|| self.ended.iter().rev().find(|ended| self.belongs(&ended.started.top_folder)).map(|ended| &ended.started))
            .map(|started| (started.number, started.kind))
            .or_else(|| self.looked_up.iter().find(|(_, _, top_folder)| self.belongs(top_folder)).map(|(number, kind, _)| (*number, *kind)))
    }
}

/// Returns the sentence that says that the operation `number` of `kind` is in the way of another one.
fn in_the_way(number: u64, kind: OperationKind) -> String {
    format!("{} is still going on (operation {number}). Try again when it has ended.", kind.activity())
}

#[cfg(test)]
#[path = "../tests/unit/operation_list.rs"]
mod tests;
