//! The [`GitProgram`] type.

use std::{
    ffi::{OsStr, OsString},
    io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

use parking_lot::Mutex;
use rustide_platform::{RecycleBin, hide_console_window, ignores_letter_case};
use rustide_text::EncodingDetection;
use rustide_workspace::find_program;

use crate::{
    AnnotationRequest, CommitFile, CommitSets, CommittedVersion, ComparedNames, GitConfiguration, GitMessage, GitOperation, HistoryCommit, HistoryReading,
    HistoryRequest, OperationRunner, RefsReading, RepositoryPath, RepositoryReader, RunningAnnotationRead, RunningBranchRead, RunningComparedRead,
    RunningOperation, RunningRead, StoredText,
    annotation_read::read_annotations,
    branch_read::read_branch_list,
    commit_cancellation::CommitCancellation,
    commit_files, committed_file,
    compared_commits_read::{find_commit, read_compared},
    git_configuration::read_configuration,
    history_read,
    operation_run::OperationRun,
    repository_hooks::{hooks_setting, read_hooks_folder},
    repository_read::RepositoryRead,
    running_program::{EndOnDrop, RunningProgram},
    taken_parts::TakenParts,
};

/// The variables with which a program that starts Rustide, such as a hook, can point Git to another repository than the one of the solution.
const REPOSITORY_VARIABLES: [&str; 8] =
    ["GIT_DIR", "GIT_WORK_TREE", "GIT_COMMON_DIR", "GIT_INDEX_FILE", "GIT_OBJECT_DIRECTORY", "GIT_ALTERNATE_OBJECT_DIRECTORIES", "GIT_NAMESPACE", "GIT_PREFIX"];

/// The variables that keep reading from disturbing anybody (GITBASE-016): no lock is taken for writing down what was found out, nothing is asked, and no server
/// is contacted, also not for content that is missing in a partial clone. An address can name a program, so no kind of address is allowed; only newer versions
/// of Git know the last variable.
const READING_VARIABLES: [(&str, &str); 4] =
    [("GIT_OPTIONAL_LOCKS", "0"), ("GIT_TERMINAL_PROMPT", "0"), ("GIT_ALLOW_PROTOCOL", "none"), ("GIT_NO_LAZY_FETCH", "1")];

/// The settings that count more than those of the repository: a file monitor can be any program (GITBASE-097), and without the second one Git for Windows does
/// not read paths of more than 260 characters. With the third one Git takes no folder for a repository only because of the files in it (GITBASE-098); versions
/// before 2.38 do not know it and go on without. Rustide shows no signatures, and Git would start a program for each one that it checks (GITBASE-097).
const READING_SETTINGS: [&str; 8] =
    ["-c", "core.fsmonitor=false", "-c", "core.longPaths=true", "-c", "safe.bareRepository=explicit", "-c", "log.showSignature=false"];

/// The variable that makes an operation fail instead of asking something in a terminal that nobody sees. Everything else is as on the command line
/// (GITBASE-044), so programs that ask in a window of their own still do.
const CHANGING_VARIABLE: (&str, &str) = ("GIT_TERMINAL_PROMPT", "0");

/// The setting that counts more than those of the user in an operation, for paths of more than 260 characters on Windows.
const CHANGING_SETTINGS: [&str; 2] = ["-c", "core.longPaths=true"];

/// The Git program on the user's computer (ADR 0005). Each read looks for it again, so one that is installed while Rustide runs is found.
///
/// Reading runs on a thread of its own, starts no program that the repository names, except the filters Git needs to compare files, and changes nothing.
/// An operation runs on a thread of its own as well, with the user's whole configuration, hooks and signing as on the command line (GITBASE-044).
#[derive(Debug, Clone)]
pub struct GitProgram {
    /// The program's path, or its name, which is then looked for in the absolute folders of the `PATH`.
    path: PathBuf,
    /// The path at which it was found.
    found_path: Arc<OnceLock<PathBuf>>,
    /// The variables it gets besides those of Rustide.
    variables: Vec<(OsString, OsString)>,
    /// Whether it was found to be new enough, which is not asked again.
    is_new_enough: Arc<AtomicBool>,
    /// Where new files go when an operation deletes them (GITCHANGES-062, GITCHANGES-083).
    recycle_bin: RecycleBin,
    /// The folder from which operations take the hooks, in place of the one that the configuration names (GITBASE-101).
    hooks_folder: Option<PathBuf>,
    /// The lines that operations staged or unstaged last, so that the next ones find their place among equal lines (COMPARE-086).
    taken_parts: Arc<Mutex<Option<TakenParts>>>,
}

impl GitProgram {
    /// Creates the program at `path`.
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            found_path: Arc::default(),
            variables: Vec::new(),
            is_new_enough: Arc::default(),
            recycle_bin: RecycleBin::of_the_system(),
            hooks_folder: None,
            taken_parts: Arc::default(),
        }
    }

    /// Returns the program whose operations delete new files into `recycle_bin`.
    #[must_use]
    pub fn with_recycle_bin(mut self, recycle_bin: RecycleBin) -> Self {
        self.recycle_bin = recycle_bin;
        self
    }

    /// Returns where the operations of this program delete new files.
    pub(crate) fn recycle_bin(&self) -> RecycleBin {
        self.recycle_bin.clone()
    }

    /// Returns the note of the lines that were staged or unstaged last, which all operations of this program share.
    pub(crate) fn taken_parts(&self) -> &Mutex<Option<TakenParts>> {
        &self.taken_parts
    }

    /// Creates the program that a terminal would run as `git`.
    pub fn from_environment() -> Self {
        Self::new("git")
    }

    /// Returns the program that gets the variable `name` with `value` as well.
    #[must_use]
    pub fn with_variable(mut self, name: impl AsRef<OsStr>, value: impl AsRef<OsStr>) -> Self {
        self.variables.push((name.as_ref().to_owned(), value.as_ref().to_owned()));
        self
    }

    /// Returns the command that runs Git with `arguments` in such a way that it only reads.
    pub(crate) fn reading_command(&self, arguments: &[&str]) -> Command {
        let mut command = self.command();
        command.envs(READING_VARIABLES).args(READING_SETTINGS).args(arguments);
        command
    }

    /// Returns the command that runs Git with `arguments` to change something, as the user would on the command line, only that it never waits for an answer in
    /// a terminal.
    pub(crate) fn changing_command(&self, arguments: &[&str]) -> Command {
        let (name, value) = CHANGING_VARIABLE;
        let mut command = self.command();
        command.env(name, value).args(CHANGING_SETTINGS);
        if let Some(folder) = &self.hooks_folder {
            command.arg("-c").arg(hooks_setting(folder));
        }
        command.args(arguments);
        command
    }

    /// Returns whether there is no such program. Whoever runs a command of this program asks this first (NEWPROJ-115). Windows does not fail to start a script
    /// that is not there, because it starts another program to run it.
    pub(crate) fn is_missing(&self) -> bool {
        self.found().is_none_or(|path| path.is_absolute() && !path.is_file())
    }

    /// Returns whether the program was found to be new enough.
    pub(crate) fn is_new_enough(&self) -> bool {
        self.is_new_enough.load(Ordering::Relaxed)
    }

    /// Notes that the program is new enough.
    pub(crate) fn set_new_enough(&self) {
        self.is_new_enough.store(true, Ordering::Relaxed);
    }

    /// Returns the command that runs Git without arguments, in an environment that points it to no other repository and without a console window of its
    /// own on Windows (GITBASE-016).
    fn command(&self) -> Command {
        let mut command = Command::new(self.found().as_ref().unwrap_or(&self.path));
        hide_console_window(&mut command);
        for variable in REPOSITORY_VARIABLES {
            command.env_remove(variable);
        }
        command.envs(self.variables.iter().map(|(name, value)| (name, value)));
        command
    }

    /// Returns the path at which the program is started, or `None` when it is only a name that no absolute folder of the `PATH` has. It is looked for until it
    /// is found, so one that is installed while Rustide runs is found too.
    fn found(&self) -> Option<PathBuf> {
        if let Some(path) = self.found_path.get() {
            return Some(path.clone());
        }
        let path = find_program(&self.path)?;
        Some(self.found_path.get_or_init(|| path).clone())
    }

    /// Starts `operation` in the repository whose top folder is `top_folder`, with whether the user confirmed staging conflict markers (GITCONFLICT-021).
    fn start_operation_with(&self, top_folder: &Path, operation: GitOperation, allows_conflict_markers: bool) -> RunningOperation {
        let (sender, outcome) = async_channel::bounded(1);
        let (progress_sender, progress) = async_channel::unbounded();
        let cancellation = Arc::new(CommitCancellation::default());
        let can_cancel = can_be_cancelled(&operation);
        let is_cancellable = Arc::new(AtomicBool::new(true));
        let flag = Arc::clone(&is_cancellable);
        let asked = Arc::clone(&cancellation);
        let canceller = can_cancel.then(|| -> Box<dyn FnOnce() + Send> {
            Box::new(move || {
                if flag.load(Ordering::SeqCst) {
                    asked.cancel();
                }
            })
        });
        let mut run = OperationRun::new(self.clone(), top_folder.to_owned(), cancellation).with_progress(progress_sender, Arc::clone(&is_cancellable));
        if allows_conflict_markers {
            run = run.with_confirmed_conflict_markers();
        }
        let spawned = thread::Builder::new().name("git operation".to_owned()).spawn(move || {
            let _is_wanted: bool = sender.try_send(run.finish(&operation)).is_ok();
        });
        if let Err(error) = spawned {
            tracing::error!(%error, "nothing was changed in the repository because no thread could be started");
        }
        RunningOperation { outcome, canceller, progress, is_cancellable: can_cancel.then_some(is_cancellable) }
    }
}

/// Returns whether an operation of this kind may be stopped while it runs (GITBASE-032). An operation that writes files of the working folder stops being
/// cancellable once it does so.
fn can_be_cancelled(operation: &GitOperation) -> bool {
    matches!(
        operation,
        GitOperation::Commit { .. }
            | GitOperation::Amend { .. }
            | GitOperation::Fetch { .. }
            | GitOperation::Pull { .. }
            | GitOperation::Push { .. }
            | GitOperation::PushTags { .. }
            | GitOperation::ForcePush { .. }
            | GitOperation::Sync { .. }
            | GitOperation::CommitAndPush { .. }
            | GitOperation::CommitAndSync { .. }
            | GitOperation::DeleteRemoteBranch { .. }
    )
}

impl OperationRunner for GitProgram {
    fn start_operation(&self, top_folder: &Path, operation: GitOperation) -> RunningOperation {
        self.start_operation_with(top_folder, operation, false)
    }

    fn start_confirmed_operation(&self, top_folder: &Path, operation: GitOperation) -> RunningOperation {
        self.start_operation_with(top_folder, operation, true)
    }

    fn hooks_folder(&self, top_folder: &Path) -> Result<PathBuf, String> {
        read_hooks_folder(self, top_folder)
    }

    fn with_hooks_from(&self, folder: &Path) -> Arc<dyn OperationRunner> {
        Arc::new(Self { hooks_folder: Some(folder.to_path_buf()), ..self.clone() })
    }
}

impl RepositoryReader for GitProgram {
    fn start_read(&self, folder: &Path) -> RunningRead {
        let (sender, result) = async_channel::bounded(1);
        let running = Arc::new(RunningProgram::default());
        let read = RepositoryRead::new(self.clone(), folder.to_owned(), Arc::clone(&running));
        let spawned = thread::Builder::new().name("git read".to_owned()).spawn(move || {
            if let Some(reading) = read.finish() {
                let _is_wanted: bool = sender.try_send(reading).is_ok();
            }
        });
        if let Err(error) = spawned {
            tracing::error!(%error, "the repository cannot be read because no thread could be started");
        }
        RunningRead { result, guard: Some(Box::new(EndOnDrop::new(running))) }
    }

    fn start_branch_read(&self, top_folder: &Path) -> RunningBranchRead {
        let (sender, result) = async_channel::bounded(1);
        let running = Arc::new(RunningProgram::default());
        let program = self.clone();
        let folder = top_folder.to_owned();
        let ending = Arc::clone(&running);
        let spawned = thread::Builder::new().name("git branches".to_owned()).spawn(move || {
            let listing = read_branch_list(program, folder, ending);
            let _is_wanted: bool = sender.try_send(listing).is_ok();
        });
        if let Err(error) = spawned {
            tracing::error!(%error, "the branches cannot be read because no thread could be started");
        }
        RunningBranchRead { result, guard: Some(Box::new(EndOnDrop::new(running))) }
    }

    fn start_compared_read(&self, top_folder: &Path, names: ComparedNames) -> RunningComparedRead {
        let (sender, result) = async_channel::bounded(1);
        let running = Arc::new(RunningProgram::default());
        let (program, folder, ending) = (self.clone(), top_folder.to_owned(), Arc::clone(&running));
        let spawned = thread::Builder::new().name("git compare".to_owned()).spawn(move || {
            let compared = read_compared(program, folder, &names, ending);
            let _is_wanted: bool = sender.try_send(compared).is_ok();
        });
        if let Err(error) = spawned {
            tracing::error!(%error, "nothing can be compared because no thread could be started");
        }
        RunningComparedRead { result, guard: Some(Box::new(EndOnDrop::new(running))) }
    }

    fn read_stored_text(
        &self,
        top_folder: &Path,
        commit: &str,
        path: &RepositoryPath,
        detection: EncodingDetection,
        limit: usize,
    ) -> Result<StoredText, String> {
        committed_file::read_stored(self, top_folder, commit, (path, detection, limit))
    }

    fn start_annotation_read(&self, top_folder: &Path, request: AnnotationRequest) -> RunningAnnotationRead {
        let (sender, found) = async_channel::unbounded();
        let running = Arc::new(RunningProgram::default());
        let (program, folder, ending) = (self.clone(), top_folder.to_owned(), Arc::clone(&running));
        let spawned = thread::Builder::new().name("git annotate".to_owned()).spawn(move || read_annotations(program, folder, &request, ending, &sender));
        if let Err(error) = spawned {
            tracing::error!(%error, "nobody can be told who changed the lines because no thread could be started");
        }
        RunningAnnotationRead { found, guard: Some(Box::new(EndOnDrop::new(running))) }
    }

    fn read_committed_file(&self, top_folder: &Path, commit: &str, path: &RepositoryPath) -> Option<String> {
        self.read_committed_file_as(top_folder, commit, path, EncodingDetection::default())
    }

    fn read_committed_file_as(&self, top_folder: &Path, commit: &str, path: &RepositoryPath, detection: EncodingDetection) -> Option<String> {
        if ignores_letter_case() {
            let resolved = committed_file::resolve_path(self, top_folder, commit, path)?;
            committed_file::read(self, top_folder, commit, (&resolved, detection))
        } else {
            committed_file::read(self, top_folder, commit, (path, detection))
        }
    }

    fn read_committed_version(&self, top_folder: &Path, commit: &str, path: &RepositoryPath, detection: EncodingDetection, limit: usize) -> CommittedVersion {
        committed_file::read_version(self, top_folder, commit, (path, detection, limit))
    }

    fn is_same_as_committed(&self, top_folder: &Path, commit: &str, path: &RepositoryPath, file: &Path) -> Option<bool> {
        committed_file::is_same(self, top_folder, commit, (path, file))
    }

    fn are_same_versions(&self, top_folder: &Path, one: (&str, &RepositoryPath), other: (&str, &RepositoryPath)) -> Option<bool> {
        committed_file::are_same_versions(self, top_folder, one, other)
    }

    fn read_version_id(&self, top_folder: &Path, commit: &str, path: &RepositoryPath) -> Result<Option<String>, GitMessage> {
        committed_file::read_id(self, top_folder, commit, path)
    }

    fn find_commit(&self, top_folder: &Path, id: &str) -> Result<HistoryCommit, String> {
        find_commit(self.clone(), top_folder.to_owned(), id)
    }

    fn read_commit_files(&self, top_folder: &Path, commit: &str) -> Result<Vec<CommitFile>, GitMessage> {
        commit_files::read(self, top_folder, commit)
    }

    fn read_configuration(&self, top_folder: &Path) -> Result<GitConfiguration, String> {
        read_configuration(self, top_folder)
    }

    fn is_git_missing(&self) -> bool {
        let start = || self.reading_command(&["version"]).stdin(Stdio::null()).output();
        self.is_missing() || start().is_err_and(|error| error.kind() == io::ErrorKind::NotFound)
    }

    fn read_refs(&self, top_folder: &Path) -> Result<RefsReading, String> {
        history_read::read_refs(self, top_folder)
    }

    fn read_history(&self, top_folder: &Path, request: &HistoryRequest) -> Result<HistoryReading, String> {
        history_read::read_history(self, top_folder, request)
    }

    fn read_commit_sets(&self, top_folder: &Path, refs: &[String]) -> Result<CommitSets, String> {
        history_read::read_commit_sets(self, top_folder, refs)
    }

    fn count_commits_between(&self, top_folder: &Path, ancestor: &str, descendant: &str) -> Result<u64, String> {
        history_read::count_commits_between(self, top_folder, ancestor, descendant)
    }

    fn count_commits_on_no_branch(&self, top_folder: &Path) -> Result<u64, String> {
        history_read::count_commits_on_no_branch(self, top_folder)
    }

    fn read_files_changed_since(&self, top_folder: &Path, before: Option<&str>) -> Result<Vec<RepositoryPath>, String> {
        history_read::read_files_changed_since(self, top_folder, before)
    }
}
