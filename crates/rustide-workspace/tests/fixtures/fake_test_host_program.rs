//! The [`FakeTestHostProgram`] type.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use rustide_host_protocol::{
    BuildOutcome, BuildSolutionResponse, BuildStartedNotification, EvaluateProjectsResponse, EvaluatedProject, EvaluationCompletion, HostReadyNotification,
    MessageFromHost, PROTOCOL_VERSION, ProjectEvaluatedNotification, ProjectEvaluationOutcome, RequestId, encode_message_line,
};
use tempfile::TempDir;

use crate::{HostLaunchOptions, fixtures::fake_host_program::project_of};

/// The file that holds the host's ready notification.
const READY_FILE: &str = "ready.jsonl";

/// The file that holds everything a host of the language services answers to its evaluation request.
const EVALUATION_FILE: &str = "answer.jsonl";

/// The file that holds everything a build host answers to its request.
const BUILD_FILE: &str = "build.jsonl";

/// The file whose presence makes a test host end as soon as it has answered a request to run tests.
const ENDS_AFTER_RUN_FILE: &str = "ends-after-run";

/// The file whose presence makes a host read on, whatever it is told, until its input is closed.
const READS_ON_FILE: &str = "reads-on";

/// The file whose presence makes a host go on after its input was closed.
const STAYS_ON_FILE: &str = "stays-on";

/// The kinds of host, as the notes name them: the argument after the assembly, or `services` without one.
const HOST_KINDS: [&str; 3] = ["services", "build", "test"];

/// The program on Windows: a batch file. It notes how it was started, waits for the request before it answers, and for the client to hang up before it exits,
/// so that the client never writes to a program that is gone. A test host notes which request it got, and answers with the file made for that request and its
/// number. The request is only ever read with delayed expansion, so that no character of it is taken for a part of the program. A note is tried again until
/// it is written, because two hosts that write theirs at the same moment keep each other from the file.
const BATCH_PROGRAM: &str = concat!(
    "@echo off\r\n",
    "setlocal EnableDelayedExpansion\r\n",
    "set \"kind=%~2\"\r\n",
    "if \"%kind%\"==\"\" set \"kind=services\"\r\n",
    ":note_start\r\n",
    "2>nul (>>\"%~dp0started-%kind%.log\" echo %kind%) || goto note_start\r\n",
    "type \"%~dp0ready.jsonl\"\r\n",
    "set /p request=\r\n",
    "if \"%kind%\"==\"build\" type \"%~dp0build.jsonl\"\r\n",
    "if \"%kind%\"==\"services\" type \"%~dp0answer.jsonl\"\r\n",
    "if not \"%kind%\"==\"test\" goto wait\r\n",
    "set \"answer=other\"\r\n",
    "if not \"!request:discoverTestsRequest=!\"==\"!request!\" set \"answer=discover\"\r\n",
    "if not \"!request:runTestsRequest=!\"==\"!request!\" set \"answer=run\"\r\n",
    ":note_request\r\n",
    "2>nul (>>\"%~dp0started-test.log\" echo test !answer!) || goto note_request\r\n",
    "set \"rest=!request:*\"requestId\":=!\"\r\n",
    "for /f \"delims=,}\" %%i in (\"!rest!\") do set \"id=%%i\"\r\n",
    "if exist \"%~dp0!answer!.!id!.jsonl\" type \"%~dp0!answer!.!id!.jsonl\"\r\n",
    "if exist \"%~dp0ends-after-!answer!\" exit /b 0\r\n",
    ":wait\r\n",
    "set \"hangup=\"\r\n",
    "set /p hangup=\r\n",
    "if defined hangup if exist \"%~dp0reads-on\" goto wait\r\n",
    "if not exist \"%~dp0stays-on\" exit /b 0\r\n",
    "ping -n 300 127.0.0.1 >nul\r\n",
);

/// The same program for the shell of the other platforms.
const SHELL_PROGRAM: &str = concat!(
    "folder=$(dirname \"$0\")\n",
    "kind=${1:-services}\n",
    "echo \"$kind\" >> \"$folder/started-$kind.log\"\n",
    "cat \"$folder/ready.jsonl\"\n",
    "read -r request\n",
    "if [ \"$kind\" = build ]; then cat \"$folder/build.jsonl\"; fi\n",
    "if [ \"$kind\" = services ]; then cat \"$folder/answer.jsonl\"; fi\n",
    "if [ \"$kind\" = test ]; then\n",
    "  answer=other\n",
    "  case \"$request\" in *discoverTestsRequest*) answer=discover ;; *runTestsRequest*) answer=run ;; esac\n",
    "  echo \"test $answer\" >> \"$folder/started-test.log\"\n",
    "  id=$(printf '%s' \"$request\" | sed 's/.*\"requestId\":\\([0-9]*\\).*/\\1/')\n",
    "  if [ -f \"$folder/$answer.$id.jsonl\" ]; then cat \"$folder/$answer.$id.jsonl\"; fi\n",
    "  if [ -f \"$folder/ends-after-$answer\" ]; then exit 0; fi\n",
    "fi\n",
    "while read -r hangup; do\n",
    "  if [ ! -f \"$folder/reads-on\" ]; then break; fi\n",
    "done\n",
    "if [ -f \"$folder/stays-on\" ]; then sleep 300; fi\n",
);

/// A language host program that plays every kind of host a solution with tests needs, so that a test can open such a solution, find its tests and run them
/// without .NET. Which host it plays depends on the argument after the assembly, as for the real host:
///
/// - without one it is a host of the language services, which reports each project the test chose as an evaluated test project, as
///   [`crate::fixtures::FakeHostProgram`] reports its projects;
/// - with `build` it is a build host, whose one build succeeds at once, or fails at once when the test says so;
/// - with `test` it is a test host: it answers a request to find tests with the lines the test chose for that, and a request to run tests with the lines chosen
///   for that.
///
/// The lines of a test host are written by the test as they go over the wire, so that a test can also send what no well-behaved host sends. After its answer
/// a host waits for one more line, or for its input to be closed, and then ends. The program on Windows takes a request of more than 1,023 characters for a
/// request and a further line, and so ends as soon as it has answered such a request. The program lives as long as this value.
#[derive(Debug)]
pub struct FakeTestHostProgram {
    /// The folder that holds the program, what it prints and what it notes.
    folder: TempDir,
}

impl FakeTestHostProgram {
    /// The highest number of a request that a test host answers. A request with a higher number gets no answer.
    pub const LAST_REQUEST: u64 = 16;
    /// The text that stands in a line of a test host for the number of the request that the line answers.
    pub const REQUEST: &'static str = "{request}";

    /// Writes a program that reports each of `projects`, a project file with the files that belong to the project, as an evaluated test project, and whose
    /// test hosts answer a request to find tests with the lines `discovery` and a request to run tests with the lines `run`. Each line is one message as
    /// it goes over the wire, without its line break, in which [`FakeTestHostProgram::REQUEST`] stands for the number of the request.
    ///
    /// # Errors
    ///
    /// Returns the error of the write when the program cannot be written.
    pub fn answering(projects: &[(&Path, Vec<&Path>)], discovery: &[String], run: &[String]) -> io::Result<Self> {
        let request_id = RequestId::new(1);
        let mut evaluation = String::new();
        for (project_path, files) in projects {
            let notification = ProjectEvaluatedNotification {
                request_id,
                project_path: project_path.to_string_lossy().into_owned(),
                outcome: ProjectEvaluationOutcome::Evaluated { project: Box::new(EvaluatedProject { is_test_project: true, ..project_of(files) }) },
            };
            evaluation.push_str(&message_line(&MessageFromHost::ProjectEvaluatedNotification(notification))?);
        }
        let evaluated = EvaluateProjectsResponse { request_id, completion: EvaluationCompletion::Completed };
        evaluation.push_str(&message_line(&MessageFromHost::EvaluateProjectsResponse(evaluated))?);
        let ready = message_line(&MessageFromHost::HostReadyNotification(HostReadyNotification { protocol_version: PROTOCOL_VERSION }))?;
        let folder = tempfile::tempdir()?;
        fs::write(folder.path().join(READY_FILE), ready)?;
        fs::write(folder.path().join(EVALUATION_FILE), evaluation)?;
        fs::write(folder.path().join(BUILD_FILE), build_answer(request_id, BuildOutcome::Succeeded)?)?;
        for request in 1..=Self::LAST_REQUEST {
            for (name, lines) in [("discover", discovery), ("run", run)] {
                let mut answer = String::new();
                for line in lines {
                    answer.push_str(&line.replace(Self::REQUEST, &request.to_string()));
                    answer.push('\n');
                }
                fs::write(folder.path().join(format!("{name}.{request}.jsonl")), answer)?;
            }
        }
        fs::write(folder.path().join("host.cmd"), BATCH_PROGRAM)?;
        fs::write(folder.path().join("host.sh"), SHELL_PROGRAM)?;
        Ok(Self { folder })
    }

    /// Makes every build that is started from now on fail, with one error and without having built a project.
    ///
    /// # Errors
    ///
    /// Returns the error of the write when this cannot be noted for the program.
    pub fn fail_builds(&self) -> io::Result<()> {
        fs::write(self.folder.path().join(BUILD_FILE), build_answer(RequestId::new(1), BuildOutcome::Failed)?)
    }

    /// Makes every test host that is started from now on end as soon as it has written its lines for a request to run tests, without waiting for anything:
    /// a host that ends by itself.
    ///
    /// # Errors
    ///
    /// Returns the error of the write when this cannot be noted for the program.
    pub fn end_after_a_run(&self) -> io::Result<()> {
        fs::write(self.folder.path().join(ENDS_AFTER_RUN_FILE), "")
    }

    /// Makes every host that is started from now on read on after its answer, whatever it is told, until its input is closed: a host that does not answer
    /// when it is asked to stop.
    ///
    /// # Errors
    ///
    /// Returns the error of the write when this cannot be noted for the program.
    pub fn read_on(&self) -> io::Result<()> {
        fs::write(self.folder.path().join(READS_ON_FILE), "")
    }

    /// Makes every host that is started from now on go on after its input was closed, with another program that it starts for that: a host that only force
    /// ends. It ends by itself after five minutes, so that a test that fails leaves nothing behind for good.
    ///
    /// # Errors
    ///
    /// Returns the error of the write when this cannot be noted for the program.
    pub fn stay_on(&self) -> io::Result<()> {
        fs::write(self.folder.path().join(STAYS_ON_FILE), "")
    }

    /// Returns the options that start the program.
    pub fn launch_options(&self) -> HostLaunchOptions {
        if cfg!(windows) {
            HostLaunchOptions::new(self.folder.path().join("host.cmd"), PathBuf::from("host"))
        } else {
            HostLaunchOptions::new(PathBuf::from("sh"), self.folder.path().join("host.sh"))
        }
    }

    /// Returns what the hosts noted so far, sorted: `services`, `build` or `test` for each host that was started, and for each request that a test host got
    /// `test discover`, `test run` or, for any other request, `test other`.
    ///
    /// # Errors
    ///
    /// Returns the error of the read when the notes cannot be read.
    pub fn notes(&self) -> io::Result<Vec<String>> {
        let mut notes = Vec::new();
        for kind in HOST_KINDS {
            match fs::read_to_string(self.folder.path().join(format!("started-{kind}.log"))) {
                Ok(text) => notes.extend(text.lines().map(|line| line.trim().to_owned())),
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(error),
            }
        }
        notes.sort();
        Ok(notes)
    }
}

/// Returns what a build host answers to the request `request_id`: a build of no project that ended as `outcome`, with one error when it failed.
fn build_answer(request_id: RequestId, outcome: BuildOutcome) -> io::Result<String> {
    let started = BuildStartedNotification {
        request_id,
        configuration: "Debug".to_owned(),
        platform: "Any CPU".to_owned(),
        project_count: 0,
        started_at: "2026-12-22T15:25:26+02:00".to_owned(),
    };
    let response = BuildSolutionResponse {
        request_id,
        outcome,
        succeeded_count: 0,
        failed_count: 0,
        up_to_date_count: 0,
        skipped_count: 0,
        error_count: u32::from(outcome == BuildOutcome::Failed),
        warning_count: 0,
        duration_milliseconds: 100,
    };
    Ok(message_line(&MessageFromHost::BuildStartedNotification(started))? + &message_line(&MessageFromHost::BuildSolutionResponse(response))?)
}

/// Returns `message` as the line a host writes.
fn message_line(message: &MessageFromHost) -> io::Result<String> {
    encode_message_line(message).map_err(io::Error::other)
}
