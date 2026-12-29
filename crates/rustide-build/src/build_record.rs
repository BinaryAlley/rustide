//! The [`BuildRecord`] type.

use std::{
    mem,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use async_channel::Sender;
use parking_lot::Mutex;
use rustide_host_protocol::{BuildOutcome, BuildProject, BuildSeverity, BuildStartedNotification, BuildTask, ProjectBuildFinishedNotification, ProjectNumber};
use rustide_user_interface::{FileAccess, FileSentences, StatePart};
use serde_json::{Value, json};

use crate::{
    build_ending::BuildEnding,
    build_job::BuildJob,
    build_state::BuildState,
    build_task_words::task_word,
    ended_build::{EndedBuild, ProjectCounts},
    failed_project::FailedProject,
    project_record::{ProjectRecord, ProjectResult, project_name},
    shown_build::ShownBuild,
    work_kind::WorkKind,
};

/// What is known of one build, or of one restore of the packages, which the same kind of process does (BUILD-070, BUILD-071, RESTORE-040).
///
/// The thread that listens to the build writes it, and the user interface thread reads it whenever it likes. The lock is only held for a few steps: those that
/// go over all projects happen once, when the build ends.
#[derive(Debug)]
pub(crate) struct BuildRecord {
    /// Whether it is a build or a restore.
    kind: WorkKind,
    /// What the build does, and with which projects.
    job: BuildJob,
    /// The number of the build.
    number: u64,
    /// The solution that is built.
    solution_path: PathBuf,
    /// When its command was run.
    begun: Instant,
    /// Tells that something changed. It holds one signal, so further ones add nothing until that one is taken.
    changes: Sender<()>,
    /// Whether the solution was closed, so that nothing of the build may be shown any more.
    is_abandoned: AtomicBool,
    /// What changes while it runs.
    content: Mutex<RecordContent>,
}

/// What changes while a build runs.
#[derive(Debug)]
struct RecordContent {
    /// What has become of it.
    state: BuildState,
    /// Why it could not begin, if it could not.
    reason: Option<FileSentences>,
    /// What the host said when it started to build.
    started: Option<BuildStartedNotification>,
    /// How long it took, once it has ended.
    duration: Option<Duration>,
    /// The numbers of projects that have ended.
    counts: ProjectCounts,
    /// The number of errors so far.
    error_count: u32,
    /// The number of warnings so far.
    warning_count: u32,
    /// The number of the project that started last.
    last_started: Option<ProjectNumber>,
    /// The projects that were heard of, in the order of their numbers.
    projects: Vec<ProjectRecord>,
    /// The files of the projects that the build built again, once it has ended: those that it built with success (TESTEXP-025 of
    /// specs/test/test-explorer.md).
    rebuilt_project_paths: Arc<[PathBuf]>,
    /// The projects whose packages could not be restored, in the order in which that was said. Only a restore notes them.
    failed_projects: Vec<FailedProject>,
}

impl BuildRecord {
    /// Creates the record of the build `number` of the whole solution at `solution_path`, which begins now and tells `changes` when something changes.
    pub(crate) fn new(number: u64, solution_path: PathBuf, changes: Sender<()>) -> Self {
        let content = RecordContent {
            state: BuildState::Running,
            reason: None,
            started: None,
            duration: None,
            counts: ProjectCounts::default(),
            error_count: 0,
            warning_count: 0,
            last_started: None,
            projects: Vec::new(),
            rebuilt_project_paths: Arc::default(),
            failed_projects: Vec::new(),
        };
        Self {
            kind: WorkKind::Build,
            job: BuildJob::default(),
            number,
            solution_path,
            begun: Instant::now(),
            changes,
            is_abandoned: AtomicBool::new(false),
            content: Mutex::new(content),
        }
    }

    /// Makes the build wait for the changed files to be saved, until [`Self::begin`] is called.
    #[must_use]
    pub(crate) fn waiting(mut self) -> Self {
        self.content.get_mut().state = BuildState::Waiting;
        self
    }

    /// Makes it the record of a build that does `job`.
    #[must_use]
    pub(crate) fn doing(mut self, job: BuildJob) -> Self {
        self.job = job;
        self
    }

    /// Returns what the build does, and with which projects.
    pub(crate) const fn job(&self) -> &BuildJob {
        &self.job
    }

    /// Makes it the record of a restore of the packages.
    #[must_use]
    pub(crate) const fn restoring(mut self) -> Self {
        self.kind = WorkKind::Restore;
        self
    }

    /// Returns whether it is a build or a restore.
    pub(crate) const fn kind(&self) -> WorkKind {
        self.kind
    }

    /// Takes note that the packages of the project at `project` could not be restored because of `reason`.
    pub(crate) fn note_failure(&self, project: &Path, reason: &str) {
        self.change(|content| {
            let position = content.failed_projects.iter().position(|failed| failed.path == project).unwrap_or_else(|| {
                content.failed_projects.push(FailedProject { path: project.to_path_buf(), reasons: Vec::new() });
                content.failed_projects.len() - 1
            });
            // A project with several target frameworks fails for the same reason for each.
            if let Some(failed) = content.failed_projects.get_mut(position).filter(|failed| !failed.reasons.iter().any(|known| known == reason)) {
                failed.reasons.push(reason.to_owned());
            }
        });
    }

    /// Returns the projects whose packages could not be restored.
    pub(crate) fn failed_projects(&self) -> Vec<FailedProject> {
        self.content.lock().failed_projects.clone()
    }

    /// Returns the number of the build.
    pub(crate) const fn number(&self) -> u64 {
        self.number
    }

    /// Returns the solution that is built.
    pub(crate) fn solution_path(&self) -> &Path {
        &self.solution_path
    }

    /// Returns what has become of the build.
    pub(crate) fn state(&self) -> BuildState {
        self.content.lock().state
    }

    /// Returns whether nothing of the build may be shown any more.
    pub(crate) fn is_abandoned(&self) -> bool {
        self.is_abandoned.load(Ordering::Acquire)
    }

    /// Takes note that the solution was closed.
    pub(crate) fn abandon(&self) {
        self.is_abandoned.store(true, Ordering::Release);
    }

    /// Takes note that the build is being cancelled, and returns whether that was possible.
    pub(crate) fn start_cancelling(&self) -> bool {
        let mut content = self.content.lock();
        let is_cancelled_now = content.state.can_be_cancelled();
        if is_cancelled_now {
            content.state = BuildState::Cancelling;
        }
        drop(content);
        self.signal();
        is_cancelled_now
    }

    /// Takes note that the changed files are saved, so that the build runs from now on, and returns whether it was still waiting for that.
    pub(crate) fn begin(&self) -> bool {
        self.change(|content| {
            let was_waiting = content.state == BuildState::Waiting;
            if was_waiting {
                content.state = BuildState::Running;
            }
            was_waiting
        })
    }

    /// Returns why the build could not begin, if it could not.
    pub(crate) fn reason(&self) -> Option<FileSentences> {
        self.content.lock().reason.clone()
    }

    /// Takes note that the build cannot begin, because of `reason`.
    pub(crate) fn refuse(&self, reason: FileSentences) {
        {
            let mut content = self.content.lock();
            content.state = BuildState::NotStarted;
            content.reason = Some(reason);
            content.duration = Some(self.begun.elapsed());
        }
        self.signal();
    }

    /// Takes note that the host started to build, as `started` says, and returns whether it said so for the first time.
    pub(crate) fn start(&self, started: &BuildStartedNotification) -> bool {
        self.change(|content| {
            let is_first = content.started.is_none();
            if is_first {
                content.started = Some(started.clone());
            }
            is_first
        })
    }

    /// Takes note that `project` started, and returns whether it was not known before.
    pub(crate) fn start_project(&self, project: &BuildProject) -> bool {
        self.change(|content| {
            let Err(position) = content.position_of(project.number) else { return false };
            content.projects.insert(position, ProjectRecord::new(project.clone()));
            content.last_started = Some(project.number);
            true
        })
    }

    /// Takes note of how a project ended, and returns whether it had not ended before. A project that was skipped did not start.
    pub(crate) fn finish_project(&self, finished: &ProjectBuildFinishedNotification) -> bool {
        self.change(|content| {
            let position = content.position_of(finished.project.number).unwrap_or_else(|position| {
                content.projects.insert(position, ProjectRecord::new(finished.project.clone()));
                position
            });
            let Some(project) = content.projects.get_mut(position).filter(|project| project.result == ProjectResult::Running) else { return false };
            project.result = ProjectResult::from(&finished.outcome);
            project.duration_milliseconds = Some(finished.duration_milliseconds);
            let count = match project.result {
                // A project that has ended is never running.
                ProjectResult::Running => return true,
                ProjectResult::Succeeded => &mut content.counts.succeeded,
                ProjectResult::Failed => &mut content.counts.failed,
                ProjectResult::UpToDate => &mut content.counts.up_to_date,
                ProjectResult::Skipped => &mut content.counts.skipped,
            };
            *count = count.saturating_add(1);
            true
        })
    }

    /// Counts what was reported with `severities`.
    pub(crate) fn count(&self, severities: impl IntoIterator<Item = BuildSeverity>) {
        let (mut error_count, mut warning_count) = (0_u32, 0_u32);
        for severity in severities {
            match severity {
                BuildSeverity::Error => error_count = error_count.saturating_add(1),
                BuildSeverity::Warning => warning_count = warning_count.saturating_add(1),
                BuildSeverity::Message => {}
            }
        }
        if error_count > 0 || warning_count > 0 {
            self.change(|content| {
                content.error_count = content.error_count.saturating_add(error_count);
                content.warning_count = content.warning_count.saturating_add(warning_count);
            });
        }
    }

    /// Returns what the build comes to when it ends as `ending` says, for [`Self::finish`] once everything else about it can be read (BUILDBASE-052). What the
    /// host did not tell is worked out: projects that were being built have failed when its process ended unexpectedly, and all others were skipped
    /// (BUILD-042, BUILDBASE-057).
    pub(crate) fn outcome(&self, ending: &BuildEnding) -> EndedBuild {
        let content = self.content.lock();
        let (state, running_count) = match ending {
            BuildEnding::Reported(response) => {
                return EndedBuild {
                    state: match response.outcome {
                        BuildOutcome::Succeeded => BuildState::Succeeded,
                        BuildOutcome::Failed => BuildState::Failed,
                        BuildOutcome::Cancelled => BuildState::Cancelled,
                    },
                    duration: Duration::from_millis(response.duration_milliseconds),
                    projects: ProjectCounts {
                        succeeded: response.succeeded_count,
                        failed: response.failed_count,
                        up_to_date: response.up_to_date_count,
                        skipped: response.skipped_count,
                    },
                    error_count: response.error_count,
                    warning_count: response.warning_count,
                };
            }
            BuildEnding::Cancelled => (BuildState::Cancelled, 0),
            BuildEnding::Broken(_) => (BuildState::Failed, content.projects.iter().filter(|project| project.result == ProjectResult::Running).count()),
        };
        let mut projects = content.counts;
        projects.failed = projects.failed.saturating_add(u32::try_from(running_count).unwrap_or(u32::MAX));
        projects.skipped = projects.skipped.saturating_add(projects.missing_from(content.project_count()));
        EndedBuild { state, duration: self.begun.elapsed(), projects, error_count: content.error_count, warning_count: content.warning_count }
    }

    /// Ends the build as `ended` says. From now on it counts as ended, so everything else about it has to be readable already. The projects that it built
    /// again are listed here, once and by the thread that listens to the build, so that telling the other features of them is no work for the user
    /// interface thread. Cleaning builds none (BUILD-076).
    pub(crate) fn finish(&self, ended: &EndedBuild) {
        self.change(|content| {
            let unfinished = if ended.state == BuildState::Cancelled { ProjectResult::Skipped } else { ProjectResult::Failed };
            content.projects.iter_mut().for_each(|project| project.end(unfinished));
            let is_building = self.job.task() != BuildTask::Clean;
            let rebuilt = content.projects.iter().filter(|project| is_building && project.result == ProjectResult::Succeeded);
            content.rebuilt_project_paths = rebuilt.map(|project| PathBuf::from(&project.project.path)).collect();
            content.state = ended.state;
            content.duration = Some(ended.duration);
            content.counts = ended.projects;
            content.error_count = ended.error_count;
            content.warning_count = ended.warning_count;
        });
    }

    /// Returns the files of the projects that the build built again: those that it built with success, also when it failed on another one or was
    /// cancelled later. It is empty until the build has ended.
    pub(crate) fn rebuilt_project_paths(&self) -> Arc<[PathBuf]> {
        Arc::clone(&self.content.lock().rebuilt_project_paths)
    }

    /// Forgets the projects, which nobody can read any more once there is a later build, and returns them. When they may be many, drop them off the user
    /// interface thread.
    pub(crate) fn forget_projects(&self) -> Vec<ProjectRecord> {
        mem::take(&mut self.content.lock().projects)
    }

    /// Returns what the status bar shows of the build.
    pub(crate) fn shown_build(&self) -> ShownBuild {
        let content = self.content.lock();
        ShownBuild {
            task: self.job.task(),
            state: content.state,
            duration: content.duration.unwrap_or_else(|| self.begun.elapsed()),
            project_count: content.project_count(),
            projects: content.counts,
            last_started_project: content.last_started_project().map(|project| project_name(&project.project.path)),
            error_count: content.error_count,
            warning_count: content.warning_count,
        }
    }

    /// Returns the build as the state `build.status` shows the running or last one to somebody with `access`.
    pub(crate) fn to_status_json(&self, access: &FileAccess) -> Value {
        let content = self.content.lock();
        let started = content.started.as_ref();
        json!({
            "number": self.number,
            "kind": task_word(self.job.task()),
            "scope": self.job.project_paths().map_or_else(|| json!("solution"), |paths| paths.iter().map(|path| path.to_string_lossy()).collect()),
            "configuration": started.map(|known| &known.configuration),
            "platform": started.map(|known| &known.platform),
            "state": content.state.name(),
            "reason": content.reason.as_ref().and_then(|reason| reason.message_for(access)),
            "startedAt": started.map(|known| &known.started_at),
            "durationMilliseconds": self.milliseconds(&content),
            "projectCount": content.project_count(),
            "succeededCount": content.counts.succeeded,
            "failedCount": content.counts.failed,
            "upToDateCount": content.counts.up_to_date,
            "skippedCount": content.counts.skipped,
            "errorCount": content.error_count,
            "warningCount": content.warning_count,
            "lastStartedProject": content.last_started_project().map(|project| project_name(&project.project.path)),
        })
    }

    /// Returns the build as the state `build.status` lists the last ones, or `None` while it runs.
    pub(crate) fn to_summary_json(&self) -> Option<Value> {
        let content = self.content.lock();
        let kind = task_word(self.job.task());
        let summary = json!({ "number": self.number, "kind": kind, "state": content.state.name(), "durationMilliseconds": self.milliseconds(&content) });
        (!content.state.is_running()).then_some(summary)
    }

    /// Returns the projects of `part` and how many there are. The work for it depends on the number of those projects only (LONGSTATE-030).
    pub(crate) fn projects_json(&self, part: StatePart) -> (Vec<Value>, usize) {
        let content = self.content.lock();
        (part.read_items(content.projects.iter().skip(part.start()).map(ProjectRecord::to_json)), content.projects.len())
    }

    /// Returns how many milliseconds the build took, or runs already.
    fn milliseconds(&self, content: &RecordContent) -> u64 {
        u64::try_from(content.duration.unwrap_or_else(|| self.begun.elapsed()).as_millis()).unwrap_or(u64::MAX)
    }

    /// Makes `change` and tells that there was one.
    fn change<T>(&self, change: impl FnOnce(&mut RecordContent) -> T) -> T {
        let result = change(&mut self.content.lock());
        self.signal();
        result
    }

    /// Tells that something changed.
    fn signal(&self) {
        // It fails because a signal is waiting already, or because nobody listens any more.
        let _is_unheard: bool = self.changes.try_send(()).is_err();
    }
}

impl RecordContent {
    /// Returns how many projects the build covers, as the host said.
    fn project_count(&self) -> u32 {
        self.started.as_ref().map_or(0, |started| started.project_count)
    }

    /// Returns the project that started last.
    fn last_started_project(&self) -> Option<&ProjectRecord> {
        let position = self.position_of(self.last_started?).ok()?;
        self.projects.get(position)
    }

    /// Returns where the project `number` is, or else where it would be.
    fn position_of(&self, number: ProjectNumber) -> Result<usize, usize> {
        self.projects.binary_search_by_key(&number, |project| project.project.number)
    }
}
