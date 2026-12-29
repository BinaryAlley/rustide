//! The [`BuildRun`] and [`EndOnDrop`] types.

use std::{
    io::{self, Write},
    num::NonZeroU32,
    sync::Arc,
    thread,
};

use async_channel::{Receiver, Sender};
use parking_lot::Mutex;
use rustide_host_protocol::{
    BuildOutputTakenNotification, BuildSolutionRequest, BuildSolutionResponse, CancelRequestNotification, MessageFromHost, MessageToHost,
};
use rustide_platform::ProcessTree;
use rustide_user_interface::Evaluations;
use rustide_workspace::{EvaluationClearance, HostConnection, HostMessageError, WorkspaceError, read_host_message, read_host_ready, write_host_message};

use crate::{
    build_ending::BuildEnding, build_options::BuildConnector, build_record::BuildRecord, build_reporter::BuildReporter, build_state::BuildState,
    work_kind::WorkKind,
};

/// One build, or one restore of the packages, from the start of its process to its end, on threads of its own: one listens to the process and one writes to it.
/// Nothing here waits for the user interface, and the user interface waits for nothing here.
#[derive(Debug)]
pub(crate) struct BuildRun {
    /// What is known of the build.
    record: Arc<BuildRecord>,
    /// Where it writes to. The thread that listens takes over one message at a time, so others wait no longer than for that.
    reporter: Arc<Mutex<BuildReporter>>,
    /// What the process is asked to do.
    request: BuildSolutionRequest,
    /// What allows the build, asked once more right before the process is asked (MCPOPTIONS-066).
    clearance: EvaluationClearance,
    /// The way to the process. The lock is only held for a few steps.
    link: Mutex<HostLink>,
}

/// The way to the process of a build.
#[derive(Debug, Default)]
struct HostLink {
    /// The process, once it was started.
    process: Option<Arc<ProcessTree>>,
    /// Takes messages for the process. Without it, the process finds the end of its input.
    outgoing: Option<Sender<MessageToHost>>,
    /// Whether the process was asked to build.
    is_asked: bool,
    /// Whether the process was ended, or must not be used any more when it starts.
    is_ended: bool,
}

impl BuildRun {
    /// Starts the build of `record` in a process that `connect` starts and that is asked for `request` as `clearance` allows, and writes what it says to
    /// `reporter`.
    pub(crate) fn start(
        record: Arc<BuildRecord>,
        reporter: Arc<Mutex<BuildReporter>>,
        request: BuildSolutionRequest,
        clearance: EvaluationClearance,
        connect: BuildConnector,
    ) -> Arc<Self> {
        let run = Arc::new(Self { record, reporter, request, clearance, link: Mutex::default() });
        let listening_run = Arc::clone(&run);
        run.spawn_or_fail("build", move || listening_run.build(&connect));
        run
    }

    /// Asks the process to stop building, if it was asked to build. Otherwise it never will be.
    pub(crate) fn cancel(&self) {
        let link = self.link.lock();
        if link.is_asked {
            link.send(MessageToHost::CancelRequestNotification(CancelRequestNotification { request_id: self.request.request_id }));
        }
    }

    /// Ends the process and everything it started by force, waits for that in the background, and then ends the build as cancelled (BUILD-041).
    pub(crate) fn end_by_force(self: &Arc<Self>) {
        let ending_run = Arc::clone(self);
        self.spawn_or_fail("build end", move || ending_run.finish(BuildEnding::Cancelled));
    }

    /// Runs the build until it has ended in one way or another.
    fn build(&self, connect: &BuildConnector) {
        self.reporter.lock().begin(&self.record);
        let ending = self.follow(connect);
        self.finish(ending);
    }

    /// Starts the process, asks it to build, and follows what it says until it says no more about the build.
    fn follow(&self, connect: &BuildConnector) -> BuildEnding {
        let HostConnection { mut reader, writer, process } = match connect() {
            Ok(connection) => connection,
            Err(WorkspaceError::HostStartFailed { reason }) => return self.could_not_start(&reason),
            Err(error) => return self.could_not_start(&error.to_string()),
        };
        match self.link_to(writer, process) {
            Ok(true) => {}
            Ok(false) => return BuildEnding::Cancelled,
            Err(error) => return self.could_not_start(&error.to_string()),
        }
        if let Err(error) = read_host_ready(&mut *reader) {
            return stopped(self.record.kind(), &error);
        }
        if let Err(refusal) = self.clearance.still_holds() {
            return BuildEnding::Broken(Evaluations::refusal_text(refusal));
        }
        if !self.ask() {
            return BuildEnding::Cancelled;
        }
        loop {
            match read_host_message(&mut *reader) {
                Ok(message) => {
                    if let Some(response) = self.take(message) {
                        return BuildEnding::Reported(response);
                    }
                }
                Err(error) => return stopped(self.record.kind(), &error),
            }
        }
    }

    /// Keeps the way to the started process, and returns whether it may be used: the build can have been ended meanwhile.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when there can be no thread to write to the process.
    fn link_to(&self, writer: Box<dyn Write + Send>, process: Option<ProcessTree>) -> io::Result<bool> {
        let (outgoing, messages) = async_channel::unbounded();
        let is_usable = {
            let mut link = self.link.lock();
            link.process = process.map(Arc::new);
            if !link.is_ended {
                link.outgoing = Some(outgoing);
            }
            !link.is_ended
        };
        if is_usable {
            thread::Builder::new().name("build input".to_owned()).spawn(move || write_messages(writer, &messages))?;
        }
        Ok(is_usable)
    }

    /// Asks the process to build, unless the build was cancelled meanwhile, and returns whether it did.
    fn ask(&self) -> bool {
        let mut link = self.link.lock();
        // Whoever cancels changes the record first and then looks here, so one of the two always sees the other.
        if self.record.state() != BuildState::Running {
            return false;
        }
        link.send(MessageToHost::BuildSolutionRequest(self.request.clone()));
        link.is_asked = true;
        true
    }

    /// Takes over `message` of the process, and returns it when it is the last one.
    fn take(&self, message: MessageFromHost) -> Option<BuildSolutionResponse> {
        let request_id = self.request.request_id;
        match message {
            MessageFromHost::BuildStartedNotification(started) if started.request_id == request_id => self.reporter.lock().start(&self.record, &started),
            MessageFromHost::ProjectBuildStartedNotification(started) if started.request_id == request_id => {
                self.reporter.lock().start_project(&self.record, &started.project);
            }
            MessageFromHost::ProjectBuildFinishedNotification(finished) if finished.request_id == request_id => {
                self.reporter.lock().finish_project(&self.record, &finished);
            }
            MessageFromHost::BuildOutputNotification(batch) if batch.request_id == request_id => {
                self.reporter.lock().add_outputs(&self.record, batch);
                // This is said also when nobody sees the output any more, because the process could not go on to its end otherwise.
                let taken = BuildOutputTakenNotification { request_id, batch_count: NonZeroU32::MIN };
                self.link.lock().send(MessageToHost::BuildOutputTakenNotification(taken));
            }
            MessageFromHost::BuildSolutionResponse(response) if response.request_id == request_id => return Some(response),
            other @ (MessageFromHost::BuildStartedNotification(_)
            | MessageFromHost::ProjectBuildStartedNotification(_)
            | MessageFromHost::ProjectBuildFinishedNotification(_)
            | MessageFromHost::BuildOutputNotification(_)
            | MessageFromHost::BuildSolutionResponse(_)
            | MessageFromHost::HostReadyNotification(_)
            | MessageFromHost::ProjectEvaluatedNotification(_)
            | MessageFromHost::EvaluateProjectsResponse(_)
            | MessageFromHost::ProjectPropertiesResponse(_)
            | MessageFromHost::OpenWorkspaceResponse(_)
            | MessageFromHost::LanguageKnowledgeChangedNotification(_)
            | MessageFromHost::ClassifyResponse(_)
            | MessageFromHost::CompletionResponse(_)
            | MessageFromHost::CompletionDescriptionResponse(_)
            | MessageFromHost::CompletionCommitResponse(_)
            | MessageFromHost::CountReferencesResponse(_)
            | MessageFromHost::HighlightSymbolResponse(_)
            | MessageFromHost::DescribeSymbolResponse(_)
            | MessageFromHost::ParameterInfoResponse(_)
            | MessageFromHost::InheritanceMarginResponse(_)
            | MessageFromHost::SymbolLocationResponse(_)
            | MessageFromHost::ReferencesFoundNotification(_)
            | MessageFromHost::FindReferencesResponse(_)
            | MessageFromHost::DeclarationsFoundNotification(_)
            | MessageFromHost::ListDeclarationsResponse(_)
            | MessageFromHost::UnnecessaryCodeResponse(_)
            | MessageFromHost::DiagnosticsResponse(_)
            | MessageFromHost::QuickActionsResponse(_)
            | MessageFromHost::QuickActionChangesResponse(_)
            | MessageFromHost::RenamePlacesResponse(_)
            | MessageFromHost::RenameResponse(_)
            | MessageFromHost::ReadExpressionResponse(_)
            | MessageFromHost::FormatResponse(_)
            | MessageFromHost::TestsDiscoveredNotification(_)
            | MessageFromHost::TestRunStartedNotification(_)
            | MessageFromHost::TestResultsNotification(_)
            | MessageFromHost::TestOutputNotification(_)
            | MessageFromHost::DiscoverTestsResponse(_)
            | MessageFromHost::RunTestsResponse(_)
            | MessageFromHost::ListProjectKindsResponse(_)
            | MessageFromHost::ProjectCreationPlannedNotification(_)
            | MessageFromHost::CreateProjectResponse(_)) => tracing::warn!(?other, "ignored a message that is not about the build"),
        }
        None
    }

    /// Ends the process, if it still runs, waits until it is gone, and then ends the build as `ending` says, so that nothing uses the solution's files any more
    /// when the build counts as ended (BUILDBASE-026).
    fn finish(&self, ending: BuildEnding) {
        if let Some(Err(error)) = self.end_process().map(|process| process.wait()) {
            tracing::warn!(%error, "it is not known whether the build process has ended");
        }
        self.reporter.lock().finish(&self.record, ending);
    }

    /// Ends the process with everything it started, or keeps it from being used when it has not started yet. Returns it when it can be waited for.
    fn end_process(&self) -> Option<Arc<ProcessTree>> {
        let process = {
            let mut link = self.link.lock();
            link.is_ended = true;
            link.outgoing = None;
            link.process.clone()
        }?;
        if let Err(error) = process.end_by_force() {
            tracing::warn!(%error, "the build process could not be ended and may run on");
            return None;
        }
        Some(process)
    }

    /// Returns the ending of a build whose process could not be started because of `reason`.
    fn could_not_start(&self, reason: &str) -> BuildEnding {
        BuildEnding::Broken(format!("The {} process could not be started: {reason}", self.record.kind().name()))
    }

    /// Runs `work` on a thread called `name`, or ends the build when there can be none.
    fn spawn_or_fail(&self, name: &str, work: impl FnOnce() + Send + 'static) {
        if let Err(error) = thread::Builder::new().name(name.to_owned()).spawn(work) {
            tracing::error!(%error, "there is no thread for the build");
            // Without a thread nobody can wait until the process is gone.
            self.end_process();
            self.reporter.lock().finish(&self.record, self.could_not_start(&error.to_string()));
        }
    }
}

impl HostLink {
    /// Gives `message` to the thread that writes to the process, if there is one. It never waits.
    fn send(&self, message: MessageToHost) {
        if self.outgoing.as_ref().is_none_or(|outgoing| outgoing.try_send(message).is_err()) {
            tracing::debug!("a message to the build process was dropped because the process is ending");
        }
    }
}

/// Ends the process of a [`BuildRun`] when it is dropped, without waiting until it is gone.
#[derive(Debug)]
pub(crate) struct EndOnDrop(Arc<BuildRun>);

impl EndOnDrop {
    /// Creates what ends the process of `run`.
    pub(crate) const fn new(run: Arc<BuildRun>) -> Self {
        Self(run)
    }

    /// Returns the run.
    pub(crate) const fn run(&self) -> &Arc<BuildRun> {
        &self.0
    }
}

impl Drop for EndOnDrop {
    fn drop(&mut self) {
        self.0.end_process();
    }
}

/// Returns the ending of a build or restore, as `kind` says, whose process cannot be talked to any more because of `error`.
fn stopped(kind: WorkKind, error: &HostMessageError) -> BuildEnding {
    let name = kind.name();
    BuildEnding::Broken(match error {
        HostMessageError::Exited => format!("The {name} process stopped unexpectedly, before the {name} had ended."),
        HostMessageError::Unreadable { .. }
        | HostMessageError::Unwritable { .. }
        | HostMessageError::NotReady
        | HostMessageError::OtherVersion { .. }
        | HostMessageError::Invalid(_) => format!("The {name} process was stopped, because it could not be understood: {error}"),
    })
}

/// Writes each of `messages` to `writer`, until there can be no more or the process no longer reads.
fn write_messages(mut writer: Box<dyn Write + Send>, messages: &Receiver<MessageToHost>) {
    while let Ok(message) = messages.recv_blocking() {
        if let Err(error) = write_host_message(&mut *writer, &message) {
            tracing::debug!(%error, "the build process no longer reads");
            return;
        }
    }
}
