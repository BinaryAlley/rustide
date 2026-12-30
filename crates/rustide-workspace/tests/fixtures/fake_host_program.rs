//! The [`FakeHostProgram`] type.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use rustide_host_protocol::{
    BuildOutcome, BuildSolutionResponse, EvaluateProjectsRequest, EvaluateProjectsResponse, EvaluatedProject, EvaluationCompletion, HostReadyNotification,
    ItemPattern, MessageFromHost, MessageToHost, PROTOCOL_VERSION, ProjectEvaluatedNotification, ProjectEvaluationOutcome, ProjectItem, RequestId, StartTarget,
    encode_message_line,
};
use tempfile::TempDir;

use crate::HostLaunchOptions;

/// The file that holds the host's ready notification.
const READY_FILE: &str = "ready.jsonl";

/// The file that holds everything the host answers to its evaluation request.
const ANSWER_FILE: &str = "answer.jsonl";

/// The file into which the program writes the request it got, after the name [`REQUEST_NAME`].
const REQUEST_FILE: &str = "request.txt";

/// What stands before the request in [`REQUEST_FILE`]: the name of the variable that holds it, as the shell of Windows writes it.
const REQUEST_NAME: &str = "request=";

/// The program on Windows: a batch file. It waits for the request before it answers, and for the client to hang up before
/// it exits, so that the client never writes to a program that is gone. It keeps the request, before it answers.
const BATCH_PROGRAM: &str =
    "@echo off\r\ntype \"%~dp0ready.jsonl\"\r\nset /p request=\r\nset request > \"%~dp0request.txt\"\r\ntype \"%~dp0answer.jsonl\"\r\nset /p hangup=\r\n";

/// The same program for the shell of the other platforms.
const SHELL_PROGRAM: &str = "folder=$(dirname \"$0\")\ncat \"$folder/ready.jsonl\"\nread -r request\nprintf 'request=%s\\n' \"$request\" > \"$folder/request.txt\"\ncat \"$folder/answer.jsonl\"\nread -r hangup\n";

/// The file that holds what the host answers to the request of a build.
const BUILD_ANSWER_FILE: &str = "build.jsonl";

/// The program on Windows that answers the request of a build as well, when it is started for builds: the word after its own name says so.
const BUILDING_BATCH_PROGRAM: &str = "@echo off\r\ntype \"%~dp0ready.jsonl\"\r\nset /p request=\r\nif \"%2\"==\"build\" (type \"%~dp0build.jsonl\") else (type \"%~dp0answer.jsonl\")\r\nset /p hangup=\r\n";

/// The same program for the shell of the other platforms.
const BUILDING_SHELL_PROGRAM: &str = "folder=$(dirname \"$0\")\ncat \"$folder/ready.jsonl\"\nread -r request\nif [ \"$1\" = build ]; then cat \"$folder/build.jsonl\"; else cat \"$folder/answer.jsonl\"; fi\nread -r hangup\n";

/// A language host program that reports projects the test chose, so that a test can load a solution whose projects hold files
/// without .NET. It answers one evaluation request, the one [`crate::SolutionLoad`] sends; a test plays every other
/// conversation with a host through [`crate::fixtures::FakeLanguageHost`]. The program lives as long as this value.
#[derive(Debug)]
pub struct FakeHostProgram {
    /// The folder that holds the program and what it prints.
    folder: TempDir,
}

impl FakeHostProgram {
    /// Writes a program that reports each of `projects`, a project file with the files that belong to the project, as
    /// evaluated. A file outside its project's folder is shown at the top of the project, as a linked file is.
    ///
    /// # Errors
    ///
    /// Returns the error of the write when the program cannot be written.
    pub fn reporting(projects: &[(&Path, Vec<&Path>)]) -> io::Result<Self> {
        let described: Vec<(&Path, EvaluatedProject)> = projects.iter().map(|(path, files)| (*path, project_of(files))).collect();
        Self::reporting_evaluated(&described)
    }

    /// Writes a program that reports each project at `projects` as evaluated and a web project, with no files.
    ///
    /// # Errors
    ///
    /// Returns the error of the write when the program cannot be written.
    pub fn reporting_web(projects: &[&Path]) -> io::Result<Self> {
        let described: Vec<(&Path, EvaluatedProject)> =
            projects.iter().map(|path| (*path, EvaluatedProject { is_web_project: true, ..project_of(&[]) })).collect();
        Self::reporting_evaluated(&described)
    }

    /// Writes a program that reports each project at `projects` as evaluated, with no files and with the start target given for it: a program that Start can
    /// start, or with `None` a library.
    ///
    /// # Errors
    ///
    /// Returns the error of the write when the program cannot be written.
    pub fn reporting_programs(projects: &[(&Path, Option<StartTarget>)]) -> io::Result<Self> {
        let described: Vec<(&Path, EvaluatedProject)> =
            projects.iter().map(|(path, start_target)| (*path, EvaluatedProject { start_target: start_target.clone(), ..project_of(&[]) })).collect();
        Self::reporting_evaluated(&described)
    }

    /// Writes the program that reports each of `projects` as evaluated to what stands beside it.
    fn reporting_evaluated(projects: &[(&Path, EvaluatedProject)]) -> io::Result<Self> {
        let request_id = RequestId::new(1);
        let mut answer = String::new();
        for (project_path, evaluated) in projects {
            let notification = ProjectEvaluatedNotification {
                request_id,
                project_path: project_path.to_string_lossy().into_owned(),
                outcome: ProjectEvaluationOutcome::Evaluated { project: Box::new(evaluated.clone()) },
            };
            answer.push_str(&message_line(&MessageFromHost::ProjectEvaluatedNotification(notification))?);
        }
        let response = EvaluateProjectsResponse { request_id, completion: EvaluationCompletion::Completed };
        answer.push_str(&message_line(&MessageFromHost::EvaluateProjectsResponse(response))?);
        let ready = message_line(&MessageFromHost::HostReadyNotification(HostReadyNotification { protocol_version: PROTOCOL_VERSION }))?;
        let folder = tempfile::tempdir()?;
        fs::write(folder.path().join(READY_FILE), ready)?;
        fs::write(folder.path().join(ANSWER_FILE), answer)?;
        fs::write(folder.path().join("host.cmd"), BATCH_PROGRAM)?;
        fs::write(folder.path().join("host.sh"), SHELL_PROGRAM)?;
        Ok(Self { folder })
    }

    /// Returns the request to evaluate projects that the program got when it ran last. It is there as soon as the program has answered.
    ///
    /// # Errors
    ///
    /// Returns that the program got no request, or something else. The shell of Windows cuts off a request that is longer than 1,000 characters.
    pub fn received_request(&self) -> io::Result<EvaluateProjectsRequest> {
        let text = fs::read_to_string(self.folder.path().join(REQUEST_FILE))?;
        let line = text.trim_end().strip_prefix(REQUEST_NAME).unwrap_or_default();
        let message = serde_json::from_str(line).map_err(io::Error::other)?;
        if let MessageToHost::EvaluateProjectsRequest(request) = message { Ok(request) } else { Err(io::Error::other("the program got something else")) }
    }

    /// Makes the program answer the request of a build too, when it is started for one ([`HostLaunchOptions::for_builds`]): it builds nothing and says that
    /// the build succeeded, so that a test can go on with what comes after a build without .NET. Without this the program answers a build as it answers the
    /// solution, which no build understands.
    ///
    /// # Errors
    ///
    /// Returns the error of the write when the program cannot be written.
    pub fn succeeding_at_builds(self) -> io::Result<Self> {
        let response = BuildSolutionResponse {
            request_id: RequestId::new(1),
            outcome: BuildOutcome::Succeeded,
            succeeded_count: 0,
            failed_count: 0,
            up_to_date_count: 0,
            skipped_count: 0,
            error_count: 0,
            warning_count: 0,
            duration_milliseconds: 0,
        };
        fs::write(self.folder.path().join(BUILD_ANSWER_FILE), message_line(&MessageFromHost::BuildSolutionResponse(response))?)?;
        fs::write(self.folder.path().join("host.cmd"), BUILDING_BATCH_PROGRAM)?;
        fs::write(self.folder.path().join("host.sh"), BUILDING_SHELL_PROGRAM)?;
        Ok(self)
    }

    /// Returns the options that start the program.
    pub fn launch_options(&self) -> HostLaunchOptions {
        if cfg!(windows) {
            HostLaunchOptions::new(self.folder.path().join("host.cmd"), PathBuf::from("host"))
        } else {
            HostLaunchOptions::new(PathBuf::from("sh"), self.folder.path().join("host.sh"))
        }
    }
}

/// Returns an SDK-style C# project, with a Dependencies node, that holds `files` and includes its files by pattern, as one whose file says nothing else does.
pub(crate) fn project_of(files: &[&Path]) -> EvaluatedProject {
    let items =
        files.iter().map(|file| ProjectItem { item_type: "None".to_owned(), path: file.to_string_lossy().into_owned(), link: None, dependent_upon: None });
    EvaluatedProject {
        is_web_project: false,
        is_test_project: false,
        is_sdk_style: true,
        properties_folder: None,
        target_frameworks: vec!["net10.0".to_owned()],
        root_namespace: Some("Sample".to_owned()),
        language_version: Some("14.0".to_owned()),
        items: items.collect(),
        item_patterns: usual_patterns(),
        package_references: Vec::new(),
        project_references: Vec::new(),
        framework_references: Vec::new(),
        analyzers: Vec::new(),
        start_target: None,
        restore: None,
        input_files: Some(Vec::new()),
        assembly_name: None,
    }
}

/// Returns the patterns by which an SDK-style C# project includes its files when it changes nothing about them, as MSBuild gives them: with the doubled
/// separators and the mix of `/` and `\` that its properties lead to.
fn usual_patterns() -> Vec<ItemPattern> {
    let left_out = ["bin\\/**", "obj\\/**", "**/*.user", "**/*.*proj", "**/*.sln", "**/*.slnx", "**/.DS_Store", "**/.*/**"];
    let pattern = |item_type: &str, include: &str, also_left_out: &[&str]| ItemPattern {
        item_type: item_type.to_owned(),
        includes: vec![include.to_owned()],
        excludes: left_out.iter().chain(also_left_out).map(|&text| text.to_owned()).collect(),
    };
    vec![pattern("Compile", "**/*.cs", &[]), pattern("EmbeddedResource", "**/*.resx", &[]), pattern("None", "**/*", &["**/*.cs", "**/*.resx"])]
}

/// Returns `message` as the line a host writes.
fn message_line(message: &MessageFromHost) -> io::Result<String> {
    encode_message_line(message).map_err(io::Error::other)
}
