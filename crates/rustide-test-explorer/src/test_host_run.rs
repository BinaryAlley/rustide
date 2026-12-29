//! The [`TestHostRun`], [`TestHostRequest`], [`TestHostOutput`], [`TestHostEvent`], [`TestHostEnding`] and [`EndOnDrop`] types.

use std::{
    io::{self, Write},
    mem,
    sync::Arc,
    thread,
};

use async_channel::{Receiver, Sender};
use parking_lot::Mutex;
use rustide_host_protocol::{
    CancelRequestNotification, DiscoverTestsRequest, DiscoverTestsResponse, MessageFromHost, MessageToHost, RequestId, RunTestsRequest, RunTestsResponse,
    TestOutput, TestOutputSeverity, TestResultsNotification, TestsDiscoveredNotification,
};
use rustide_platform::ProcessTree;
use rustide_user_interface::Evaluations;
use rustide_workspace::{
    EvaluationClearance, HostConnection, HostMessageError, OutputEntry, OutputLineKind, OutputText, WorkspaceError, read_host_message, read_host_ready,
    write_host_message,
};

use crate::test_explorer_options::TestHostConnector;

/// How many things a host said can wait to be taken over before the thread that listens to it waits: a host that says much is slowed down by this, and
/// what waits stays small.
const MAXIMUM_PENDING_EVENT_COUNT: usize = 64;

/// How many things a host said are taken over together at most, so that a host that says something faster than it is taken over does not keep the user
/// interface thread.
const MAXIMUM_BATCH_LENGTH: usize = MAXIMUM_PENDING_EVENT_COUNT;

/// What a test host is asked for: it gets one request (TESTEXP-120).
#[derive(Debug, Clone)]
pub(crate) enum TestHostRequest {
    /// To find tests.
    Discover(DiscoverTestsRequest),
    /// To find tests again and run some.
    Run(RunTestsRequest),
}

impl TestHostRequest {
    /// Returns the number of the request.
    const fn request_id(&self) -> RequestId {
        match self {
            Self::Discover(request) => request.request_id,
            Self::Run(request) => request.request_id,
        }
    }
}

/// Where the texts of a test host go (TESTEXP-037). The thread that listens to the host writes them there itself, so that texts of any length never pass the
/// user interface thread.
#[derive(Debug)]
pub(crate) struct TestHostOutput {
    /// The output.
    pub(crate) text: OutputText,
    /// What the output says first, after it was emptied; `None` leaves what the output holds.
    pub(crate) heading: Option<String>,
    /// The work that wrote to the output before, was given up, and may still be writing its last text.
    pub(crate) predecessors: Vec<Arc<TestHostRun>>,
}

/// What a test host said about its request, in the order in which it said it. What it said about anything else is not among it (TESTEXP-130).
#[derive(Debug)]
pub(crate) enum TestHostEvent {
    /// It named tests.
    Discovered(TestsDiscoveredNotification),
    /// The tests were found and the run of so many tests begins.
    RunStarted(u32),
    /// Tests began or ended.
    Results(TestResultsNotification),
    /// It said things that are in the output by now, among them so many warnings and errors.
    Outputs {
        /// How many of the texts were warnings.
        warning_count: usize,
        /// How many of the texts were errors.
        error_count: usize,
    },
    /// Nothing follows, and the process is gone.
    Ended(TestHostEnding),
}

impl TestHostEvent {
    /// Waits for the next of `events`, and returns it with those that wait behind it: up to the one that says that the host has ended, and
    /// [`MAXIMUM_BATCH_LENGTH`] at most. Returns none when no more can come.
    pub(crate) async fn next_batch(events: &Receiver<Self>) -> Vec<Self> {
        let mut batch: Vec<Self> = events.recv().await.into_iter().collect();
        while batch.len() < MAXIMUM_BATCH_LENGTH && batch.last().is_some_and(|event| !matches!(event, Self::Ended(_))) {
            let Ok(next) = events.try_recv() else { break };
            batch.push(next);
        }
        batch
    }
}

/// How the work of a test host ended.
#[derive(Debug)]
pub(crate) enum TestHostEnding {
    /// It said how finding tests ended.
    Discovered(DiscoverTestsResponse),
    /// It said how the run ended.
    Ran(RunTestsResponse),
    /// It was ended by force, because it was asked to stop and did not say in time that it had, or it was never asked for anything.
    Cancelled,
    /// It could not be started at all. The text says why, in our own words.
    NotStarted(String),
    /// It ended without having said how its work ended, or said what is no message. The text says which, in our own words.
    Broken(String),
}

/// One request to a test host from the start of its process to its end, on threads of its own: one listens to the process and one writes to it (TESTEXP-038).
/// Nothing here waits for the user interface, and the user interface waits for nothing here.
#[derive(Debug)]
pub(crate) struct TestHostRun {
    /// What the process is asked for.
    request: TestHostRequest,
    /// What allows that, asked once more right before the process is asked (MCPOPTIONS-066).
    clearance: EvaluationClearance,
    /// Takes what the process said.
    events: Sender<TestHostEvent>,
    /// The way to the process. The lock is only held for a few steps.
    link: Mutex<HostLink>,
    /// The output for the texts of the process, until the work must not write there any more. Only background threads lock it, for as long as one text is
    /// written.
    output: Mutex<Option<OutputText>>,
}

/// How far the request to a process is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum RequestProgress {
    /// The process was not asked for it yet.
    #[default]
    NotAsked,
    /// The process was asked for it.
    Asked,
    /// It was cancelled: the process was asked to stop, or it never will be asked for the request.
    Cancelled,
}

/// The way to the process of a request.
#[derive(Debug, Default)]
struct HostLink {
    /// The process, once it was started.
    process: Option<Arc<ProcessTree>>,
    /// Takes messages for the process. Without it, the process finds the end of its input.
    outgoing: Option<Sender<MessageToHost>>,
    /// How far the request is.
    request: RequestProgress,
    /// Whether the process was ended, or must not be used any more when it starts.
    is_ended: bool,
    /// Whether it was decided how the work ended. The first ending counts.
    is_finished: bool,
}

impl TestHostRun {
    /// Starts a process with `connect`, asks it for `request` as `clearance` allows, and returns the run with what receives everything the process says about
    /// the request. The last thing received is [`TestHostEvent::Ended`]. The texts of the process go to `output`. `presence` is dropped when the process is
    /// gone, however the work ended.
    pub(crate) fn start(
        (request, clearance): (TestHostRequest, EvaluationClearance),
        connect: TestHostConnector,
        output: TestHostOutput,
        presence: Sender<()>,
    ) -> (Arc<Self>, Receiver<TestHostEvent>) {
        let (events, received) = async_channel::bounded(MAXIMUM_PENDING_EVENT_COUNT);
        let TestHostOutput { text, heading, predecessors } = output;
        let run = Arc::new(Self { request, clearance, events, link: Mutex::default(), output: Mutex::new(Some(text)) });
        let listening_run = Arc::clone(&run);
        run.spawn_or_fail("test host", move || {
            // What was given up writes nothing more, before this work empties the output and writes to it.
            for earlier in predecessors {
                earlier.withdraw();
            }
            listening_run.begin_output(heading);
            let ending = listening_run.follow(&connect);
            listening_run.finish(ending);
            drop(presence);
        });
        (run, received)
    }

    /// Keeps the work from writing to the output from now on. It waits for a text that is being written, so it belongs on a background thread.
    pub(crate) fn withdraw(&self) {
        *self.output.lock() = None;
    }

    /// Empties the output and writes `heading` there, if there is one.
    fn begin_output(&self, heading: Option<String>) {
        let Some(text) = heading else { return };
        if let Some(output) = &*self.output.lock() {
            drop(output.clear());
            output.append_as(OutputLineKind::BuildMessage, [OutputEntry { text, project_number: None, message: None }]);
        }
    }

    /// Writes `outputs` to the output, unless the work was withdrawn from it, and returns how many of them were warnings and how many errors.
    fn write(&self, outputs: Vec<TestOutput>) -> (usize, usize) {
        let guard = self.output.lock();
        let Some(output) = &*guard else { return (0, 0) };
        let (mut warning_count, mut error_count) = (0_usize, 0_usize);
        for TestOutput { severity, text } in outputs {
            let entry = [OutputEntry { text, project_number: None, message: None }];
            match severity {
                TestOutputSeverity::Information => output.append(entry),
                TestOutputSeverity::Warning => {
                    warning_count = warning_count.saturating_add(1);
                    output.append_as(OutputLineKind::Warning, entry);
                }
                TestOutputSeverity::Error => {
                    error_count = error_count.saturating_add(1);
                    output.append_as(OutputLineKind::Error, entry);
                }
            }
        }
        (warning_count, error_count)
    }

    /// Asks the process to stop, if it was asked for the request. Otherwise it never will be asked for it (TESTEXP-129).
    pub(crate) fn cancel(&self) {
        let mut link = self.link.lock();
        if link.request == RequestProgress::Asked {
            link.send(MessageToHost::CancelRequestNotification(CancelRequestNotification { request_id: self.request.request_id() }));
        }
        link.request = RequestProgress::Cancelled;
    }

    /// Ends the process and everything it started by force, waits for that in the background, and then ends the work as cancelled (TESTEXP-039).
    pub(crate) fn end_by_force(self: &Arc<Self>) {
        let ending_run = Arc::clone(self);
        self.spawn_or_fail("test host end", move || ending_run.finish(TestHostEnding::Cancelled));
    }

    /// Ends the process by force without waiting until it is gone, also one that is only being started and comes later. Nothing is told any more, so that
    /// the thread that listens to the process does not wait for somebody who takes over what it says.
    pub(crate) fn give_up(&self) {
        self.end_process();
        self.events.close();
    }

    /// Starts the process, asks it for the request, and follows what it says until it says how its work ended or can be understood no longer.
    fn follow(&self, connect: &TestHostConnector) -> TestHostEnding {
        let HostConnection { mut reader, writer, process } = match connect() {
            Ok(connection) => connection,
            Err(WorkspaceError::HostStartFailed { reason }) => return could_not_start(&reason),
            Err(error) => return could_not_start(&error.to_string()),
        };
        match self.link_to(writer, process) {
            Ok(true) => {}
            Ok(false) => return TestHostEnding::Cancelled,
            Err(error) => return could_not_start(&error.to_string()),
        }
        if let Err(error) = read_host_ready(&mut *reader) {
            return stopped(&error);
        }
        if let Err(refusal) = self.clearance.still_holds() {
            return TestHostEnding::NotStarted(Evaluations::refusal_text(refusal));
        }
        if !self.ask() {
            return TestHostEnding::Cancelled;
        }
        loop {
            match read_host_message(&mut *reader) {
                Ok(message) => {
                    if let Some(ending) = self.take(message) {
                        return ending;
                    }
                }
                Err(error) => return stopped(&error),
            }
        }
    }

    /// Keeps the way to the started process, and returns whether it may be used: the work can have been ended meanwhile.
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
            thread::Builder::new().name("test host input".to_owned()).spawn(move || write_messages(writer, &messages))?;
        }
        Ok(is_usable)
    }

    /// Asks the process for the request, unless that was cancelled meanwhile, and returns whether it did.
    fn ask(&self) -> bool {
        let mut link = self.link.lock();
        if link.request == RequestProgress::Cancelled {
            return false;
        }
        link.send(match &self.request {
            TestHostRequest::Discover(request) => MessageToHost::DiscoverTestsRequest(request.clone()),
            TestHostRequest::Run(request) => MessageToHost::RunTestsRequest(request.clone()),
        });
        link.request = RequestProgress::Asked;
        true
    }

    /// Takes over `message` of the process, and returns how the work ended when it is the last one. A message for another request, or one that does not
    /// belong to what was asked for, is left out (TESTEXP-130).
    fn take(&self, message: MessageFromHost) -> Option<TestHostEnding> {
        let request_id = self.request.request_id();
        let is_run = matches!(self.request, TestHostRequest::Run(_));
        let event = match message {
            MessageFromHost::TestsDiscoveredNotification(discovered) if discovered.request_id == request_id => TestHostEvent::Discovered(discovered),
            MessageFromHost::TestRunStartedNotification(started) if is_run && started.request_id == request_id => TestHostEvent::RunStarted(started.test_count),
            MessageFromHost::TestResultsNotification(results) if is_run && results.request_id == request_id => TestHostEvent::Results(results),
            MessageFromHost::TestOutputNotification(outputs) if outputs.request_id == request_id => {
                let (warning_count, error_count) = self.write(outputs.outputs);
                if warning_count == 0 && error_count == 0 {
                    return None;
                }
                TestHostEvent::Outputs { warning_count, error_count }
            }
            MessageFromHost::DiscoverTestsResponse(response) if !is_run && response.request_id == request_id => {
                return Some(TestHostEnding::Discovered(response));
            }
            MessageFromHost::RunTestsResponse(response) if is_run && response.request_id == request_id => return Some(TestHostEnding::Ran(response)),
            MessageFromHost::TestsDiscoveredNotification(_)
            | MessageFromHost::TestRunStartedNotification(_)
            | MessageFromHost::TestResultsNotification(_)
            | MessageFromHost::TestOutputNotification(_)
            | MessageFromHost::DiscoverTestsResponse(_)
            | MessageFromHost::RunTestsResponse(_)
            | MessageFromHost::ListProjectKindsResponse(_)
            | MessageFromHost::ProjectCreationPlannedNotification(_)
            | MessageFromHost::CreateProjectResponse(_)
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
            | MessageFromHost::BuildStartedNotification(_)
            | MessageFromHost::ProjectBuildStartedNotification(_)
            | MessageFromHost::ProjectBuildFinishedNotification(_)
            | MessageFromHost::BuildOutputNotification(_)
            | MessageFromHost::BuildSolutionResponse(_) => {
                tracing::warn!("left out a message of the test host that is not about what it was asked for");
                return None;
            }
        };
        // Whoever takes the events over may be gone; then nobody needs the process any more.
        self.events.send_blocking(event).is_err().then_some(TestHostEnding::Cancelled)
    }

    /// Ends the process, if it still runs, waits until it is gone, and tells how the work ended. Only the first ending is told. The process is ended also
    /// when that was told before: it can have been started only after the work was ended by force (TESTEXP-039).
    ///
    /// A run counts as ended when its process is gone, so that nothing uses the built files any more by then (TESTEXP-039). Finding tests is over as soon
    /// as the host has said so, and its process is ended afterwards: so the list is complete in the moment in which nothing is being found any more.
    fn finish(&self, ending: TestHostEnding) {
        let is_told = mem::replace(&mut self.link.lock().is_finished, true);
        if is_told {
            self.end_and_wait();
        } else if matches!(ending, TestHostEnding::Discovered(_)) {
            self.tell(ending);
            self.end_and_wait();
        } else {
            self.end_and_wait();
            self.tell(ending);
        }
    }

    /// Tells whoever follows the work how it ended.
    fn tell(&self, ending: TestHostEnding) {
        if self.events.send_blocking(TestHostEvent::Ended(ending)).is_err() {
            tracing::debug!("a test host ended after what followed it was gone");
        }
    }

    /// Ends the process, if it still runs, and waits until it is gone.
    fn end_and_wait(&self) {
        let Some(process) = self.end_process() else { return };
        match process.wait() {
            // Whoever asks again finds no process to end.
            Ok(_) => self.link.lock().process = None,
            Err(error) => tracing::warn!(%error, "it is not known whether the test host has ended"),
        }
    }

    /// Ends the process with everything it started, or keeps it from being used when it has not started yet. Returns it when it can be waited for. It stays
    /// known until somebody has waited for it, so that whoever waits does so also when another has ended it.
    fn end_process(&self) -> Option<Arc<ProcessTree>> {
        let process = {
            let mut link = self.link.lock();
            link.is_ended = true;
            link.outgoing = None;
            link.process.clone()
        }?;
        if let Err(error) = process.end_by_force() {
            tracing::warn!(%error, "the test host could not be ended and may run on");
            return None;
        }
        Some(process)
    }

    /// Runs `work` on a thread called `name`, or ends the work when there can be none.
    fn spawn_or_fail(&self, name: &str, work: impl FnOnce() + Send + 'static) {
        if let Err(error) = thread::Builder::new().name(name.to_owned()).spawn(work) {
            tracing::error!(%error, "there is no thread for the test host");
            // Without a thread nobody can wait until the process is gone.
            self.end_process();
            self.link.lock().is_finished = true;
            if self.events.try_send(TestHostEvent::Ended(could_not_start(&error.to_string()))).is_err() {
                tracing::debug!("nobody could be told that there is no thread for the test host");
            }
        }
    }
}

impl HostLink {
    /// Gives `message` to the thread that writes to the process, if there is one. It never waits.
    fn send(&self, message: MessageToHost) {
        if self.outgoing.as_ref().is_none_or(|outgoing| outgoing.try_send(message).is_err()) {
            tracing::debug!("a message to the test host was dropped because the process is ending");
        }
    }
}

/// Ends the process of a [`TestHostRun`] when it is dropped, without waiting until it is gone.
#[derive(Debug)]
pub(crate) struct EndOnDrop(Arc<TestHostRun>);

impl EndOnDrop {
    /// Creates what ends the process of `run`.
    pub(crate) const fn new(run: Arc<TestHostRun>) -> Self {
        Self(run)
    }

    /// Returns the run.
    pub(crate) const fn run(&self) -> &Arc<TestHostRun> {
        &self.0
    }
}

impl Drop for EndOnDrop {
    fn drop(&mut self) {
        self.0.give_up();
    }
}

/// Returns the ending of work whose process could not be started because of `reason`.
fn could_not_start(reason: &str) -> TestHostEnding {
    TestHostEnding::NotStarted(format!("The test process could not be started: {reason}"))
}

/// Returns the ending of work whose process cannot be talked to any more because of `error`.
fn stopped(error: &HostMessageError) -> TestHostEnding {
    TestHostEnding::Broken(match error {
        HostMessageError::Exited => "The test process stopped before it had said how its work ended.".to_owned(),
        HostMessageError::Unreadable { .. }
        | HostMessageError::Unwritable { .. }
        | HostMessageError::NotReady
        | HostMessageError::OtherVersion { .. }
        | HostMessageError::Invalid(_) => format!("The test process was stopped, because it could not be understood: {error}"),
    })
}

/// Writes each of `messages` to `writer`, until there can be no more or the process no longer reads.
fn write_messages(mut writer: Box<dyn Write + Send>, messages: &Receiver<MessageToHost>) {
    while let Ok(message) = messages.recv_blocking() {
        if let Err(error) = write_host_message(&mut *writer, &message) {
            tracing::debug!(%error, "the test host no longer reads");
            return;
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/test_host_run.rs"]
mod tests;
