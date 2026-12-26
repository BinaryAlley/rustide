//! Hostile-input tests of two sessions of the command-line program, one after the other (specs/options/mcp-page.md, MCPOPTIONS-067): what the agent of the
//! first one has written is not evaluated for the second one. They run the real `rustide-cli`, because only a process that has ended has forgotten everything.

use std::{
    fs, io,
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

use serde_json::{Value, json};
use tempfile::TempDir;

use crate::{
    mcp_switch::{Program, write_settings},
    workbench_over_mcp::{tool_call, tool_result},
};

/// How the status bar begins while Rustide waits for a person (MCPOPTIONS-065).
const WAITING: &str = "Rustide has not read the projects again, because an AI agent changed files that they are built from.";

/// What Rustide answers about a document whose text is not there yet.
const LOADING: &str = "is still loading.";

/// The pause between two questions.
const PAUSE: Duration = Duration::from_millis(20);

/// How often is asked, which takes far longer than anything here does.
const LOOK_COUNT: u32 = 1_500;

/// A solution with a file that the build reads, and the private folders of the Rustides that work with it.
struct Sessions {
    /// The folder of the settings, and of what belongs to this computer.
    private: TempDir,
    /// The folder of the solution.
    work: TempDir,
}

impl Sessions {
    /// Creates the files.
    ///
    /// # Errors
    ///
    /// Returns why they could not be written.
    fn new() -> io::Result<Self> {
        let sessions = Self { private: tempfile::tempdir()?, work: tempfile::tempdir()? };
        fs::write(sessions.solution(), "<Solution />")?;
        fs::write(sessions.build_file(), "<Project />\n")?;
        Ok(sessions)
    }

    /// Returns the path of the solution.
    fn solution(&self) -> PathBuf {
        self.work.path().join("Shop.slnx")
    }

    /// Returns the path of the file that the build reads.
    fn build_file(&self) -> PathBuf {
        self.work.path().join("Directory.Build.props")
    }

    /// Starts the program with the solution, as an agent's configuration names it, while Open Solutions is on for agents if `is_allowed`, and says hello.
    ///
    /// # Errors
    ///
    /// Returns what did not work.
    fn start(&self, is_allowed: bool) -> io::Result<Program> {
        write_settings(self.private.path(), &json!({ "mcp.enabled": true, "mcp.allow-open-solutions": is_allowed }))?;
        let mut program = Program::start(self.private.path(), &["--solution", &self.solution().to_string_lossy()])?;
        program.initialize()?;
        Ok(program)
    }
}

/// Calls the tool `name` of `program` with `arguments`, and returns its result and whether it is an error.
fn call(program: &mut Program, name: &str, arguments: &Value) -> (Value, bool) {
    tool_result(program.request(&tool_call(1, name, arguments)).ok().as_ref())
}

/// Waits until `program` has its solution open or says that it waits for a person, and returns whether the solution is open. Nothing is returned when neither
/// happens.
fn has_opened(program: &mut Program) -> Option<bool> {
    for _ in 0..LOOK_COUNT {
        let (solution, is_error) = call(program, "state_workspace_solution", &json!({}));
        if !is_error && solution.is_object() {
            return Some(true);
        }
        let (bar, _) = call(program, "state_shell_status-bar", &json!({}));
        if bar.get("text").and_then(Value::as_str).is_some_and(|text| text.starts_with(WAITING)) {
            return Some(false);
        }
        thread::park_timeout(PAUSE);
    }
    None
}

/// Calls the tool `name` of `program` with `arguments`, again and again while Rustide answers that the document is still loading, and returns whether it has
/// run. A refusal of any other kind ends that at once.
fn has_run_once_loaded(program: &mut Program, name: &str, arguments: &Value) -> bool {
    for _ in 0..LOOK_COUNT {
        let Ok(response) = program.request(&tool_call(1, name, arguments)) else { return false };
        let (_, is_error) = tool_result(Some(&response));
        if !is_error {
            return true;
        }
        if !response.to_string().contains(LOADING) {
            return false;
        }
        thread::park_timeout(PAUSE);
    }
    false
}

/// Has the agent of `program` type into the file at `path` and save it, and returns whether the file has changed.
fn write_as_the_agent(program: &mut Program, path: &Path) -> bool {
    let before = fs::read(path).unwrap_or_default();
    let has_run = has_run_once_loaded(program, "command_file_open-file", &json!({ "path": path }))
        && has_run_once_loaded(program, "command_editor_insert-text", &json!({ "text": " " }))
        && has_run_once_loaded(program, "command_file_save", &json!({}));
    if !has_run {
        return false;
    }
    for _ in 0..LOOK_COUNT {
        if fs::read(path).is_ok_and(|after| after != before) {
            return true;
        }
        thread::park_timeout(PAUSE);
    }
    false
}

/// Covers MCPOPTIONS-067: the program that is started again after its agent has written a build file loads nothing by itself, however often it is started. With
/// Open Solutions on it opens the solution, as its agent could, and the notes stay.
#[test]
fn rustide_cli_when_the_agent_of_an_earlier_session_wrote_a_build_file_should_open_the_solution_only_with_open_solutions() {
    // Arrange
    let sessions = Sessions::new().expect("the files can be written");
    let mut first = sessions.start(false).expect("the program starts");
    let at_first = has_opened(&mut first);
    let is_written = write_as_the_agent(&mut first, &sessions.build_file());
    drop(first);

    // Act
    let later = [false, true, false].map(|is_allowed| {
        let mut program = sessions.start(is_allowed).expect("the program starts");
        has_opened(&mut program)
    });

    // Assert
    assert_eq!((at_first, is_written), (Some(true), true), "nothing is in the way at first");
    assert_eq!(later, [Some(false), Some(true), Some(false)], "without, with and again without Open Solutions");
}
