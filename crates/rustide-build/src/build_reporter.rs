//! The [`BuildReporter`] type.

use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::Arc,
    time::Duration,
};

use async_channel::{Receiver, Sender};
use gpui::{App, BackgroundExecutor};
use parking_lot::Mutex;
use rustide_host_protocol::{
    BuildDiagnostic, BuildOutput, BuildOutputNotification, BuildProject, BuildSeverity, BuildStartedNotification, BuildTask, ProjectBuildFinishedNotification,
    ProjectBuildOutcome, ProjectNumber,
};
use rustide_platform::plain_path_on_disk;
use rustide_user_interface::{ErrorListService, ErrorListSource, OutputService, RegistrationError, severity_name};
use rustide_workspace::{
    EarlierEntries, EntryPlace, EntryProject, ErrorListEntry, FilePlace, OutputEntry, OutputLineKind, OutputMessage, OutputText, Severity, SourcePosition,
};

use crate::{
    build_ending::BuildEnding,
    build_lines::{build_ended, build_started, lines_left_out, project_finished, project_started},
    build_record::BuildRecord,
    build_state::BuildState,
    project_record::project_name,
    restore_lines::{restore_ended, restore_started},
    work_kind::WorkKind,
};

/// How long new entries are collected before the Error List shows them (ERRORLIST-032).
const PUBLISH_INTERVAL: Duration = Duration::from_millis(250);

/// What builds, or restores of the packages, write to.
#[derive(Debug)]
pub(crate) struct BuildWriters {
    /// The output.
    pub(crate) output: OutputText,
    /// What writes to the output and to the Error List.
    pub(crate) reporter: BuildReporter,
    /// Receives a signal when there are entries to publish.
    pub(crate) unpublished: Receiver<()>,
}

impl BuildWriters {
    /// Registers an output and a source of entries called `name` in `app`.
    ///
    /// # Errors
    ///
    /// Returns a [`RegistrationError`] when there is one with that name already.
    pub(crate) fn register(app: &mut App, name: &'static str) -> Result<Self, RegistrationError> {
        let output = OutputService::register(app, name).map_err(|taken| RegistrationError::DuplicateOutput { name: taken })?;
        let source = ErrorListService::source(app, name).map_err(|taken| RegistrationError::DuplicateErrorListSource { name: taken })?;
        let (reporter, unpublished) = BuildReporter::new(output.clone(), source);
        Ok(Self { output, reporter, unpublished })
    }
}

/// Publishes the entries that `reporter` got whenever `unpublished` says that there are some, but not too often.
pub(crate) async fn publish_entries(reporter: Arc<Mutex<BuildReporter>>, unpublished: Receiver<()>, executor: BackgroundExecutor) {
    while unpublished.recv().await.is_ok() {
        reporter.lock().publish();
        executor.timer(PUBLISH_INTERVAL).await;
    }
}

/// What all builds write to, one after the other: their output, their entries in the Error List and their record. The restores of the packages have one of
/// their own.
///
/// A build has its turn from [`Self::begin`] on, until the next one begins or its solution is closed. What it says outside its turn is dropped. Everything here
/// can take as long as there is output, so it never runs on the user interface thread.
#[derive(Debug)]
pub(crate) struct BuildReporter {
    /// The output.
    output: OutputText,
    /// The entries in the Error List.
    entries: ErrorListSource,
    /// The build whose turn it is.
    record: Option<Arc<BuildRecord>>,
    /// Its projects.
    projects: HashMap<ProjectNumber, EntryProject>,
    /// The projects about which restores have added entries. A restore has no numbers for projects and says of none that it ended.
    restored_projects: HashSet<PathBuf>,
    /// Tells that there are entries to publish. It holds one signal, so further ones add nothing until that one is taken.
    unpublished: Sender<()>,
}

impl BuildReporter {
    /// Creates the reporter that writes to `output` and `entries`, and what receives a signal when there are entries to publish.
    pub(crate) fn new(output: OutputText, entries: ErrorListSource) -> (Self, Receiver<()>) {
        let (unpublished, signals) = async_channel::bounded(1);
        (Self { output, entries, record: None, projects: HashMap::new(), restored_projects: HashSet::new(), unpublished }, signals)
    }

    /// Gives the turn to the build of `record`. The output was emptied already.
    pub(crate) fn begin(&mut self, record: &Arc<BuildRecord>) {
        if let Some(earlier) = self.record.take().filter(|earlier| earlier.is_abandoned()) {
            self.remove_everything(&earlier);
        }
        self.projects.clear();
        self.record = Some(Arc::clone(record));
        if self.has_turn(record) {
            self.begin_entries(record);
            self.entries.publish();
        }
    }

    /// Takes away the entries of the last restore, because a build is about to say itself what is missing.
    pub(crate) fn forget_restore(&mut self) {
        self.begin_restore_entries();
        self.entries.publish();
    }

    /// Takes away the entries that the last restore added for `projects`, because a build of these is about to say itself what they lack. The others stay
    /// (BUILD-015).
    pub(crate) fn forget_restore_of(&mut self, projects: &[PathBuf]) {
        self.entries.begin_run_without_number();
        for project in projects {
            if self.restored_projects.remove(project) {
                self.entries.finish_project(project, EarlierEntries::Remove);
            }
        }
        self.entries.publish();
    }

    /// Takes away what the build of `record` still wrote after its solution was closed, and ends its turn.
    pub(crate) fn withdraw(&mut self, record: &BuildRecord) {
        if let Some(withdrawn) = self.record.take_if(|current| current.number() == record.number()) {
            self.remove_everything(&withdrawn);
        }
    }

    /// Reports that the build started.
    pub(crate) fn start(&self, record: &BuildRecord, started: &BuildStartedNotification) {
        if self.has_turn(record) && record.start(started) {
            let solution = project_name(&record.solution_path().to_string_lossy());
            let line = match record.kind() {
                WorkKind::Build => build_started(record.job(), &solution, started),
                WorkKind::Restore => restore_started(&solution),
            };
            self.write(line, None, OutputLineKind::BuildMessage);
        }
    }

    /// Reports that `project` started.
    pub(crate) fn start_project(&mut self, record: &BuildRecord, project: &BuildProject) {
        if self.has_turn(record) && record.start_project(project) {
            self.note_project(project);
            self.write(project_started(record.job(), project), Some(project.number), OutputLineKind::BuildMessage);
        }
    }

    /// Reports how a project ended, and replaces its earlier entries in the Error List unless it was skipped (ERRORLIST-031).
    pub(crate) fn finish_project(&mut self, record: &BuildRecord, finished: &ProjectBuildFinishedNotification) {
        if !self.has_turn(record) || !record.finish_project(finished) {
            return;
        }
        self.note_project(&finished.project);
        if let Some(line) = project_finished(&finished.project, &finished.outcome) {
            self.write(line, Some(finished.project.number), OutputLineKind::BuildMessage);
        }
        if !matches!(finished.outcome, ProjectBuildOutcome::Skipped { .. }) {
            // What was found in files that are gone does not hold any more.
            let is_looked_at_again = finished.is_compiled || record.job().task() == BuildTask::Clean;
            let earlier = if is_looked_at_again { EarlierEntries::Remove } else { EarlierEntries::KeepWarnings };
            self.entries.finish_project(&PathBuf::from(&finished.project.path), earlier);
            self.publish_soon();
        }
    }

    /// Reports what the tools say.
    pub(crate) fn add_outputs(&mut self, record: &BuildRecord, batch: BuildOutputNotification) {
        if !self.has_turn(record) {
            return;
        }
        if batch.omitted_output_count > 0 {
            self.write(lines_left_out(batch.omitted_output_count), None, OutputLineKind::Warning);
        }
        record.count(batch.outputs.iter().filter_map(|output| output.diagnostic.as_ref()).map(|diagnostic| diagnostic.severity));
        let mut has_entries = false;
        let Self { output, entries, projects, restored_projects, .. } = self;
        output.append_with_summaries(batch.outputs.into_iter().map(|BuildOutput { project_number, text, diagnostic }| {
            let (message, summary) = diagnostic.as_ref().map(|reported| (output_message(reported), summary_of(reported))).unzip();
            if let Some(reported) = diagnostic {
                has_entries = true;
                let project = match record.kind() {
                    WorkKind::Build => project_number.and_then(|number| projects.get(&number)).cloned(),
                    WorkKind::Restore => restored_project(&reported),
                };
                if let Some(restored) = project.as_ref().filter(|_| record.kind() == WorkKind::Restore) {
                    restored_projects.insert(restored.path.clone());
                    if reported.severity == BuildSeverity::Error {
                        record.note_failure(&restored.path, &reported.text);
                    }
                }
                entries.add(error_list_entry(reported, project));
            }
            (OutputEntry { text, project_number: project_number.map(ProjectNumber::get), message }, summary)
        }));
        if has_entries {
            self.publish_soon();
        }
    }

    /// Reports that the build is over, as `ending` says. When its record says so, all its output and entries can be read (BUILDBASE-052). Nothing happens when
    /// it has ended before.
    pub(crate) fn finish(&self, record: &BuildRecord, ending: BuildEnding) {
        let state = record.state();
        if !state.is_running() {
            return;
        }
        // The process of a cancelled build may end in any way.
        let is_cancelled = state == BuildState::Cancelling && matches!(ending, BuildEnding::Broken(_));
        let actual_ending = if is_cancelled { BuildEnding::Cancelled } else { ending };
        if let BuildEnding::Broken(reason) = &actual_ending {
            record.count([BuildSeverity::Error]);
            if self.has_turn(record) {
                self.add_own_error(reason);
            }
        }
        let ended = record.outcome(&actual_ending);
        if self.has_turn(record) {
            let line = match record.kind() {
                WorkKind::Build => build_ended(record.job().task(), &ended),
                WorkKind::Restore => restore_ended(&ended),
            };
            self.write(line, None, kind_of_end(ended.state));
            self.entries.finish_run();
            self.entries.publish();
        }
        record.finish(&ended);
    }

    /// Reports that the build of `record` was refused with the words `refusal` when its turn came, so that no process was started for it.
    pub(crate) fn refuse(&mut self, record: &Arc<BuildRecord>, refusal: String) {
        self.begin(record);
        self.finish(record, BuildEnding::Broken(refusal));
    }

    /// Makes the entries so far readable while the build runs.
    pub(crate) fn publish(&self) {
        if self.record.as_ref().is_some_and(|record| !record.is_abandoned()) {
            self.entries.publish();
        }
    }

    /// Returns whether what the build of `record` says is shown.
    fn has_turn(&self, record: &BuildRecord) -> bool {
        !record.is_abandoned() && self.record.as_ref().is_some_and(|current| current.number() == record.number())
    }

    /// Takes everything away that the build of `record` wrote.
    fn remove_everything(&mut self, record: &BuildRecord) {
        drop(self.output.clear());
        // Entries of an earlier run go project by project, so this begins another one.
        self.begin_entries(record);
        for (_, project) in self.projects.drain() {
            self.entries.finish_project(&project.path, EarlierEntries::Remove);
        }
        self.entries.publish();
    }

    /// Begins the run of `record` in the Error List.
    fn begin_entries(&mut self, record: &BuildRecord) {
        match record.kind() {
            WorkKind::Build => self.entries.begin_run(record.number()),
            WorkKind::Restore => self.begin_restore_entries(),
        }
    }

    /// Begins the run of a restore in the Error List. It covers all projects, so nothing of the last one stays.
    fn begin_restore_entries(&mut self) {
        self.entries.begin_run_without_number();
        for project in self.restored_projects.drain() {
            self.entries.finish_project(&project, EarlierEntries::Remove);
        }
    }

    /// Remembers `project` for the entries that name its number.
    fn note_project(&mut self, project: &BuildProject) {
        let entry_project = || EntryProject { path: PathBuf::from(&project.path), name: project_name(&project.path) };
        self.projects.entry(project.number).or_insert_with(entry_project);
    }

    /// Reports `text`, which Rustide says itself, as an error of the whole build.
    fn add_own_error(&self, text: &str) {
        let message = Some(OutputMessage { severity: Severity::Error, place: None });
        self.output.append([OutputEntry { text: text.to_owned(), project_number: None, message }]);
        self.entries.add(ErrorListEntry {
            severity: Severity::Error,
            code: None,
            description: text.to_owned(),
            project: None,
            place: None,
            tool: None,
            help_address: None,
            explanation: None,
        });
    }

    /// Writes `text`, which Rustide says itself, to the output as lines of the kind `kind` (OUTCOLOR-003).
    fn write(&self, text: String, project_number: Option<ProjectNumber>, kind: OutputLineKind) {
        self.output.append_as(kind, [OutputEntry { text, project_number: project_number.map(ProjectNumber::get), message: None }]);
    }

    /// Tells that there are entries to publish.
    fn publish_soon(&self) {
        // It fails because a signal is waiting already, or because nobody listens any more.
        let _is_unheard: bool = self.unpublished.try_send(()).is_err();
    }
}

/// Returns the project whose packages `diagnostic` is about: NuGet names its file as the place, and says so of no other file but its own settings.
fn restored_project(diagnostic: &BuildDiagnostic) -> Option<EntryProject> {
    let path = file_of(diagnostic)?;
    let is_project = path.extension().is_some_and(|extension| extension.to_string_lossy().to_lowercase().ends_with("proj"));
    is_project.then(|| EntryProject { name: project_name(&path.to_string_lossy()), path })
}

/// Returns what the output knows of a text that is `diagnostic`.
fn output_message(diagnostic: &BuildDiagnostic) -> OutputMessage {
    let start = position(diagnostic.line, diagnostic.column);
    let place = file_of(diagnostic).zip(start).map(|(path, known)| FilePlace { path, line: known.line, column: known.column });
    OutputMessage { severity: severity(diagnostic.severity), place }
}

/// Returns what the status bar shows of `diagnostic`: the severity, the code if it has one, and what it says, but not where (OUTPUT-050).
fn summary_of(diagnostic: &BuildDiagnostic) -> String {
    let code = diagnostic.code.as_ref().map_or_default(|code| format!(" {code}"));
    format!("{}{code}: {}", severity_name(severity(diagnostic.severity)), diagnostic.text)
}

/// Returns the kind of the last line of a build that ended in `state` (OUTCOLOR-003).
const fn kind_of_end(state: BuildState) -> OutputLineKind {
    match state {
        BuildState::Failed | BuildState::NotStarted => OutputLineKind::Error,
        BuildState::Cancelled => OutputLineKind::Warning,
        BuildState::Waiting | BuildState::Running | BuildState::Cancelling | BuildState::Succeeded => OutputLineKind::BuildMessage,
    }
}

/// Returns the entry of `diagnostic`, which belongs to `project`.
fn error_list_entry(diagnostic: BuildDiagnostic, project: Option<EntryProject>) -> ErrorListEntry {
    let place = file_of(&diagnostic).map(|path| EntryPlace {
        path,
        start: position(diagnostic.line, diagnostic.column),
        end: position(diagnostic.end_line, diagnostic.end_column),
    });
    ErrorListEntry {
        severity: severity(diagnostic.severity),
        code: diagnostic.code,
        description: diagnostic.text,
        project,
        place,
        tool: diagnostic.tool,
        help_address: diagnostic.help_address,
        explanation: None,
    }
}

/// Returns the file that `diagnostic` names, if it names one, by the path its document has.
fn file_of(diagnostic: &BuildDiagnostic) -> Option<PathBuf> {
    let path = diagnostic.file.as_ref().filter(|file| !file.is_empty()).map(PathBuf::from)?;
    Some(plain_path_on_disk(&path).unwrap_or(path))
}

/// Returns the position in `line` and `column`, which are counted from 1. A tool that does not know one can say 0.
fn position(line: Option<u32>, column: Option<u32>) -> Option<SourcePosition> {
    line.filter(|known| *known > 0).map(|known_line| SourcePosition { line: known_line, column: column.filter(|known| *known > 0) })
}

/// Returns `severity` as the output and the Error List know it.
const fn severity(severity: BuildSeverity) -> Severity {
    match severity {
        BuildSeverity::Error => Severity::Error,
        BuildSeverity::Warning => Severity::Warning,
        BuildSeverity::Message => Severity::Message,
    }
}

#[cfg(test)]
#[path = "../tests/unit/build_reporter.rs"]
mod tests;
