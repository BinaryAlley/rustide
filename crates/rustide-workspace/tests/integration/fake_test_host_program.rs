//! Integration tests for [`FakeTestHostProgram`], which other crates' tests of finding and running tests rely on.

use std::{
    fs,
    io::{self, BufRead, BufReader, Write as _},
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    sync::mpsc::{self, TryRecvError},
    thread,
    time::{Duration, Instant},
};

use rustide_host_protocol::{BuildOutcome, MessageFromHost, decode_message_from_host};
use rustide_platform::ProcessTree;
use rustide_workspace::{
    ProjectState, SolutionFile, SolutionLoad, SolutionLoadEvent, SolutionSession,
    fixtures::{FakeTestHostProgram, persons_clearance},
};

/// How long a host gets to end. It only guards against a test hanging.
const WAIT_LIMIT: Duration = Duration::from_secs(20);

/// The line that asks a test host to find tests, with the number `request`.
fn discover_line(request: u64) -> String {
    format!(r#"{{"type":"discoverTestsRequest","body":{{"requestId":{request},"solutionPath":"C:\\Shop & Co (1)\\Shop.slnx","configuration":null}}}}"#)
}

/// The line that asks a test host to run tests, with the number `request`.
fn run_line(request: u64) -> String {
    format!(r#"{{"type":"runTestsRequest","body":{{"requestId":{request},"solutionPath":"C:\\Shop & Co (1)\\Shop.slnx","projects":null}}}}"#)
}

/// A host of a [`FakeTestHostProgram`], started as the real host is: the program, the assembly, and the kind of host if it is not the language services.
struct StartedHost {
    /// The host's process.
    process: Child,
    /// Where lines to the host go, until its input is closed.
    input: Option<ChildStdin>,
    /// The host's lines.
    output: BufReader<ChildStdout>,
}

impl StartedHost {
    /// Starts a host of `program` as `kind`, and reads its ready notification.
    fn start(program: &FakeTestHostProgram, kind: Option<&str>) -> io::Result<Self> {
        let options = program.launch_options();
        let mut command = Command::new(options.dotnet_path());
        command.arg(options.host_assembly_path()).args(kind).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        let mut process = command.spawn()?;
        let (Some(input), Some(output)) = (process.stdin.take(), process.stdout.take()) else { return Err(io::Error::other("the host has no streams")) };
        let mut host = Self { process, input: Some(input), output: BufReader::new(output) };
        let ready = host.read_line()?;
        if matches!(decode_message_from_host(&ready), Ok(MessageFromHost::HostReadyNotification(_))) { Ok(host) } else { Err(io::Error::other(ready)) }
    }

    /// Returns the next line of the host, without its line break.
    fn read_line(&mut self) -> io::Result<String> {
        let mut line = String::new();
        self.output.read_line(&mut line)?;
        Ok(line.trim_end().to_owned())
    }

    /// Sends `line` to the host, with its line break and in one piece, as a client writes a message.
    fn send(&mut self, line: &str) -> io::Result<()> {
        let input = self.input.as_mut().ok_or_else(|| io::Error::other("the host's input is closed"))?;
        input.write_all(format!("{line}\n").as_bytes())?;
        input.flush()
    }

    /// Returns whether the host has ended, giving it time to.
    fn has_ended(&mut self) -> io::Result<bool> {
        let deadline = Instant::now() + WAIT_LIMIT;
        while Instant::now() < deadline {
            if self.process.try_wait()?.is_some() {
                return Ok(true);
            }
            thread::park_timeout(Duration::from_millis(5));
        }
        Ok(false)
    }

    /// Closes the host's input, and returns the lines that it wrote and nobody read, and whether it has ended.
    fn hang_up(mut self) -> io::Result<(Vec<String>, bool)> {
        drop(self.input.take());
        let lines = (&mut self.output).lines().collect::<io::Result<Vec<String>>>()?;
        Ok((lines, self.has_ended()?))
    }
}

/// Writes a program with no project, whose test hosts answer with `discovery` and `run`.
fn program_answering(discovery: &[&str], run: &[&str]) -> io::Result<FakeTestHostProgram> {
    let to_lines = |lines: &[&str]| lines.iter().map(|&line| line.to_owned()).collect::<Vec<String>>();
    FakeTestHostProgram::answering(&[], &to_lines(discovery), &to_lines(run))
}

#[test]
fn answering_when_a_solution_is_loaded_should_report_each_project_as_a_test_project_with_its_files() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Shop.slnx");
    fs::write(&path, "<Solution><Project Path=\"Shop.Tests/Shop.Tests.csproj\" /></Solution>").expect("the solution file can be written");
    let solution = SolutionFile::read(&path).expect("the solution file is valid");
    let project_paths = solution.project_paths();
    let file = folder.path().join("Shop.Tests").join("CartTests.cs");
    let mut session = SolutionSession::new(solution);

    // Act
    let program = FakeTestHostProgram::answering(&[(project_paths[0].as_path(), vec![file.as_path()])], &[], &[]).expect("the program can be written");

    // Assert
    let load = SolutionLoad::start(path, program.launch_options(), persons_clearance());
    let mut last = None;
    while let Ok(event) = load.events().recv_blocking() {
        match event {
            SolutionLoadEvent::ProjectEvaluated { project_path, outcome } => {
                session.apply_project_outcome(&project_path, outcome);
            }
            SolutionLoadEvent::ProjectsUnloaded(_) | SolutionLoadEvent::SolutionRead(_) | SolutionLoadEvent::SaveRecovered { .. } => {}
            SolutionLoadEvent::Finished | SolutionLoadEvent::Failed(_) => {
                last = Some(event);
                break;
            }
        }
    }
    assert!(matches!(last, Some(SolutionLoadEvent::Finished)), "the load ended with: {last:?}");
    let project = match session.project_state(&project_paths[0]) {
        Some(ProjectState::Loaded(project)) => Some((project.is_test_project, project.items.len(), project.can_be_started())),
        Some(ProjectState::Loading | ProjectState::Failed { .. } | ProjectState::Outdated { .. } | ProjectState::Unloaded) | None => None,
    };
    assert_eq!(project, Some((true, 1, true)));
    assert_eq!(program.notes().expect("the notes can be read"), ["services"]);
}

#[test]
fn launch_options_when_a_build_host_is_started_should_answer_its_request_with_a_build_that_succeeded() {
    // Arrange
    let program = program_answering(&[], &[]).expect("the program can be written");
    let mut host = StartedHost::start(&program, Some("build")).expect("the host starts and says that it is ready");

    // Act
    host.send(r#"{"type":"buildSolutionRequest","body":{"requestId":1}}"#).expect("the host reads its request");
    let answers = [host.read_line(), host.read_line()].map(|line| line.map(|text| decode_message_from_host(&text)));
    let (unread, has_ended) = host.hang_up().expect("the host ends when its input is closed");

    // Assert
    let [Ok(Ok(MessageFromHost::BuildStartedNotification(started))), Ok(Ok(MessageFromHost::BuildSolutionResponse(response)))] = &answers else {
        panic!("unexpected answers: {answers:?}");
    };
    assert_eq!(response.request_id, started.request_id);
    assert_eq!(response.outcome, BuildOutcome::Succeeded);
    assert_eq!((unread, has_ended), (Vec::new(), true));
    assert_eq!(program.notes().expect("the notes can be read"), ["build"]);
}

#[test]
fn answering_when_a_test_host_gets_a_request_should_answer_with_the_lines_for_it_and_its_number() {
    // Arrange
    let program = program_answering(
        &[r#"{"found":{request},"text":"a & b | c > d < e ^ f % g ! h"}"#, r#"{"foundLast":{request}}"#],
        &[r#"{"ran":{request},"text":"é𝄞"}"#],
    )
    .expect("the program can be written");
    let found = |request: u64| vec![format!(r#"{{"found":{request},"text":"a & b | c > d < e ^ f % g ! h"}}"#), format!(r#"{{"foundLast":{request}}}"#)];
    let cases = [
        ("the first request", discover_line(1), found(1)),
        ("the last request", discover_line(FakeTestHostProgram::LAST_REQUEST), found(FakeTestHostProgram::LAST_REQUEST)),
        ("a run", run_line(7), vec![r#"{"ran":7,"text":"é𝄞"}"#.to_owned()]),
    ];

    for (case, request, expected) in cases {
        let mut host = StartedHost::start(&program, Some("test")).expect("the host starts and says that it is ready");

        // Act
        host.send(&request).expect("the host reads its request");
        let answers: Vec<String> = expected.iter().map(|_| host.read_line().expect("the host answers")).collect();
        let (unread, has_ended) = host.hang_up().expect("the host ends when its input is closed");

        // Assert
        assert_eq!(answers, expected, "case: {case}");
        assert_eq!((unread, has_ended), (Vec::new(), true), "case: {case}");
    }
    assert_eq!(program.notes().expect("the notes can be read"), ["test", "test", "test", "test discover", "test discover", "test run"]);
}

#[test]
fn answering_when_a_test_host_gets_what_it_has_no_lines_for_should_answer_nothing() {
    // Arrange
    let program = program_answering(&[r#"{"found":{request}}"#], &[r#"{"ran":{request}}"#]).expect("the program can be written");
    let cases = [
        ("a request of another kind", r#"{"type":"evaluateProjectsRequest","body":{"requestId":1,"projectPaths":[]}}"#.to_owned()),
        ("a number past the last", run_line(FakeTestHostProgram::LAST_REQUEST + 1)),
    ];

    for (case, request) in cases {
        let mut host = StartedHost::start(&program, Some("test")).expect("the host starts and says that it is ready");

        // Act
        host.send(&request).expect("the host reads its request");
        let (unread, has_ended) = host.hang_up().expect("the host ends when its input is closed");

        // Assert
        assert_eq!((unread, has_ended), (Vec::new(), true), "case: {case}");
    }
    assert_eq!(program.notes().expect("the notes can be read"), ["test", "test", "test other", "test run"]);
}

#[test]
fn launch_options_when_a_host_is_told_more_after_its_answer_should_end_without_another_line() {
    // Arrange
    let program = program_answering(&[], &[r#"{"ran":{request}}"#]).expect("the program can be written");
    let mut host = StartedHost::start(&program, Some("test")).expect("the host starts and says that it is ready");
    host.send(&run_line(1)).expect("the host reads its request");
    let answer = host.read_line().expect("the host answers");

    // Act
    host.send(r#"{"type":"cancelRequestNotification","body":{"requestId":1}}"#).expect("the host reads on");
    let has_ended = host.has_ended().expect("the host can be asked");

    // Assert
    assert_eq!(answer, r#"{"ran":1}"#);
    assert!(has_ended, "the host waits although it was told more");
    assert_eq!(host.hang_up().expect("the host has ended").0, Vec::<String>::new());
}

#[test]
fn end_after_a_run_when_a_test_host_has_answered_a_run_should_end_while_its_input_is_open() {
    // Arrange
    let program = program_answering(&[r#"{"found":{request}}"#], &[r#"{"ran":{request}}"#]).expect("the program can be written");
    program.end_after_a_run().expect("this can be noted");
    let mut finding = StartedHost::start(&program, Some("test")).expect("the host starts and says that it is ready");
    let mut running = StartedHost::start(&program, Some("test")).expect("the host starts and says that it is ready");

    // Act
    running.send(&run_line(2)).expect("the host reads its request");
    finding.send(&discover_line(2)).expect("the host reads its request");
    let answers = [running.read_line().expect("the host answers"), finding.read_line().expect("the host answers")];
    let has_ended = running.has_ended().expect("the host can be asked");

    // Assert
    assert_eq!(answers, [r#"{"ran":2}"#, r#"{"found":2}"#]);
    assert!(has_ended, "the host that ran tests waits for its input to be closed");
    assert_eq!(finding.process.try_wait().expect("the host can be asked").map(|_| ()), None, "the host that found tests ended by itself");
    assert_eq!(finding.hang_up().expect("the host ends when its input is closed"), (Vec::new(), true));
}

#[test]
fn read_on_when_a_host_is_told_more_after_its_answer_should_stay_until_its_input_is_closed() {
    // Arrange
    let program = program_answering(&[], &[r#"{"ran":{request}}"#]).expect("the program can be written");
    program.read_on().expect("this can be noted");
    let mut host = StartedHost::start(&program, Some("test")).expect("the host starts and says that it is ready");
    host.send(&run_line(1)).expect("the host reads its request");
    let answer = host.read_line().expect("the host answers");

    // Act
    for _ in 0..3 {
        host.send(r#"{"type":"cancelRequestNotification","body":{"requestId":1}}"#).expect("the host reads on");
    }
    thread::park_timeout(Duration::from_millis(300));
    let ended_early = host.process.try_wait().expect("the host can be asked").map(|_| ());
    let (unread, has_ended) = host.hang_up().expect("the host ends when its input is closed");

    // Assert
    assert_eq!(answer, r#"{"ran":1}"#);
    assert_eq!(ended_early, None, "the host ended although it reads on");
    assert_eq!((unread, has_ended), (Vec::new(), true));
}

#[test]
fn fail_builds_when_a_build_host_is_started_should_answer_its_request_with_a_build_that_failed() {
    // Arrange
    let program = program_answering(&[], &[]).expect("the program can be written");
    program.fail_builds().expect("this can be noted");
    let mut host = StartedHost::start(&program, Some("build")).expect("the host starts and says that it is ready");

    // Act
    host.send(r#"{"type":"buildSolutionRequest","body":{"requestId":1}}"#).expect("the host reads its request");
    let (lines, has_ended) = host.hang_up().expect("the host ends when its input is closed");

    // Assert
    let last = lines.last().map(|line| decode_message_from_host(line));
    assert!(matches!(&last, Some(Ok(MessageFromHost::BuildSolutionResponse(response))) if response.outcome == BuildOutcome::Failed), "{last:?}");
    assert!(has_ended);
}

#[test]
fn stay_on_when_the_input_of_a_host_is_closed_should_go_on_until_it_is_ended_by_force() {
    // Arrange
    let program = program_answering(&[], &[]).expect("the program can be written");
    program.stay_on().expect("this can be noted");
    let options = program.launch_options();
    let mut command = Command::new(options.dotnet_path());
    command.arg(options.host_assembly_path()).arg("test").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    let (process, streams) = ProcessTree::spawn(&mut command).expect("the host starts");
    let mut output = BufReader::new(streams.stdout.expect("the output is piped"));
    let mut ready = String::new();
    output.read_line(&mut ready).expect("the host says that it is ready");
    let (ending, ended) = mpsc::channel();
    let reading = thread::spawn(move || {
        let is_read = output.lines().all(|line| line.is_ok());
        ending.send(is_read)
    });

    // Act
    drop(streams.stdin);
    thread::park_timeout(Duration::from_millis(300));
    let while_nobody_ends_it = ended.try_recv();
    process.end_by_force().expect("the host can be ended");
    let after_that = ended.recv_timeout(WAIT_LIMIT);

    // Assert
    assert_eq!(while_nobody_ends_it, Err(TryRecvError::Empty), "the host ended when its input was closed");
    assert_eq!(after_that, Ok(true), "the host and what it started are still there");
    assert!(matches!(reading.join(), Ok(Ok(()))));
}
