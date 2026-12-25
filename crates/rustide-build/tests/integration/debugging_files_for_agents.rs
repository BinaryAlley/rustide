//! Behavior tests for the requirement in specs/debugger/running-and-stepping.md about which files a paused program opens when an agent is behind the pause
//! (DEBUGRUN-081), with what specs/options/mcp-page.md says of the files of agents (MCPOPTIONS-054, MCPOPTIONS-055, MCPOPTIONS-059).

use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

use gpui::App;
use rustide_commands::{AgentConnectionId, CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_debug_adapter::fixtures::FakeDebuggedProgram;
use rustide_editor_view::register_text_editor;
use rustide_user_interface::{AgentFolders, CommandDispatcher, FolderPlace, RUN_PROGRAMS, SettingsRegistry};
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::debugging_shell::{CONTINUE, DebuggingShell, START, STEP_INTO, STEP_OVER};

/// The name of the file that is closed to the agent, or that only this test lets it use.
const SECRET_FILE: &str = "Vault.cs";

/// The name of a file in the folder of the solution, which every agent may use.
const ORDINARY_FILE: &str = "Cart.cs";

/// The text of both files.
const SOURCE: &str = "class Shelf\n{\n}\n";

/// The agent of these tests that no folder was given to: it may use the folder of the solution.
const AGENT: CommandOrigin = CommandOrigin::Agent(None);

/// Where the file is that is closed to an agent.
#[derive(Clone, Copy, Debug)]
enum ClosedPlace {
    /// In a folder that is not the agent's.
    Outside,
    /// In the folder `.rt` beside the solution.
    BesideTheSolution,
    /// In the folder of the settings, which lies in the solution's folder here, so that only its being closed is in the way.
    Settings,
}

impl ClosedPlace {
    /// Every place.
    const ALL: [Self; 3] = [Self::Outside, Self::BesideTheSolution, Self::Settings];
}

/// The debugging shell with the text editor, a file that every agent may use and one that is closed to them.
struct FileShell {
    /// The shell.
    debugging: DebuggingShell,
    /// The file in the folder of the solution.
    ordinary: PathBuf,
    /// The file that is closed.
    closed: PathBuf,
    /// The folder outside that of the solution; removed when the shell is dropped.
    _elsewhere: TempDir,
}

impl FileShell {
    /// Sets up the shell with the closed file at `place`.
    ///
    /// # Errors
    ///
    /// Returns what could not be set up.
    fn new(place: ClosedPlace) -> Result<Self, String> {
        let debugging = DebuggingShell::new()?;
        let elsewhere = tempfile::tempdir().map_err(|error| error.to_string())?;
        let settings_folder = debugging.shell.path_of("Settings");
        let folder = match place {
            ClosedPlace::Outside => elsewhere.path().to_path_buf(),
            ClosedPlace::BesideTheSolution => debugging.shell.path_of(".rt"),
            ClosedPlace::Settings => settings_folder.clone(),
        };
        fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
        debugging.shell.context.update(register_text_editor).map_err(|error| error.to_string())?;
        debugging.shell.context.update(|app| SettingsRegistry::start(app, Some(settings_folder)));
        let (ordinary, closed) = (debugging.shell.path_of(ORDINARY_FILE), folder.join(SECRET_FILE));
        for file in [&ordinary, &closed] {
            fs::write(file, SOURCE).map_err(|error| error.to_string())?;
        }
        Ok(Self { debugging, ordinary, closed, _elsewhere: elsewhere })
    }

    /// Lets the debugger tell a frame in `path` at every pause from now on.
    fn lead_to(&self, path: &Path) {
        let source = json!({"name": "a name of the debugger", "path": path.to_string_lossy()});
        let frame = json!({"id": 10, "name": "Shelf.Fill()", "line": 1, "column": 1, "endLine": 1, "endColumn": 12, "moduleId": "m", "source": source});
        self.debugging.fake_adapter.set_frames(vec![frame]);
    }

    /// Runs the command `id` for `origin`; an agent has the permission Run Programs and no other.
    fn run_for(&self, origin: CommandOrigin, id: &'static str) -> CommandOutcome {
        let run = |app: &mut App| CommandDispatcher::run(CommandId::new(id), &CommandArguments::default(), app);
        let names_on = BTreeSet::from([RUN_PROGRAMS.name]);
        let outcome = self.debugging.shell.context.update(|app| CommandDispatcher::run_with_permissions(app, origin, names_on, run));
        self.debugging.shell.context.run_until_parked();
        outcome
    }

    /// Starts the program for `origin` and pauses it at a breakpoint.
    ///
    /// # Errors
    ///
    /// Returns what did not happen.
    fn start_for(&self, origin: CommandOrigin) -> Result<FakeDebuggedProgram, String> {
        let program = self.debugging.finish_start(&self.run_for(origin, START))?;
        if !self.debugging.wait_for_session("running") {
            return Err(format!("the program does not run: {}", self.debugging.session()));
        }
        program.pause("breakpoint");
        self.wait_for_pause(1)?;
        Ok(program)
    }

    /// Lets `program` go on for `origin` with `command`, a step or Continue, until its pause number 2.
    ///
    /// # Errors
    ///
    /// Returns that it did not pause.
    fn go_on_for(&self, origin: CommandOrigin, command: &'static str, program: &FakeDebuggedProgram) -> Result<(), String> {
        self.run_for(origin, command);
        if command == CONTINUE {
            if !self.debugging.wait_for_session("running") {
                return Err(format!("the program does not run on: {}", self.debugging.session()));
            }
            program.pause("breakpoint");
        }
        self.wait_for_pause(2)
    }

    /// Waits for the pause number `pause_count` and lets what follows it settle.
    ///
    /// # Errors
    ///
    /// Returns that the program did not pause.
    fn wait_for_pause(&self, pause_count: u64) -> Result<(), String> {
        let has_paused = self.debugging.wait_for_pause(pause_count);
        self.debugging.shell.settle();
        if has_paused { Ok(()) } else { Err(format!("the program does not pause: {}", self.debugging.session())) }
    }

    /// Returns whether a document of a file called `name` is open.
    fn is_open(&self, name: &str) -> bool {
        let documents = self.debugging.shell.state("shell.documents");
        let listed = documents.get("documents").and_then(Value::as_array).cloned().unwrap_or_default();
        listed.iter().any(|document| document.get("path").and_then(Value::as_str).is_some_and(|path| path.ends_with(name)))
    }

    /// Waits until a document of a file called `name` is open, and returns whether it was in time.
    fn wait_until_open(&self, name: &str) -> bool {
        self.debugging.shell.wait_until_shown(|_| self.is_open(name))
    }

    /// Returns why, in which state and for which time the program is paused, as `debug.session` tells it.
    fn pause(&self) -> Value {
        let session = self.debugging.session();
        json!([session.get("state"), session.get("pauseReason"), session.get("pauseCount")])
    }
}

/// Covers DEBUGRUN-081 with MCPOPTIONS-054, MCPOPTIONS-055 and MCPOPTIONS-059: an agent started the program, and it pauses in a file outside the folders of
/// the agent, in `.rt` or in the folder of the settings. The file is not opened. The pause itself is as every other one.
///
/// What is wrong: the file is opened on behalf of Rustide, which may use every file.
#[test]
fn pause_when_an_agent_started_the_program_should_not_open_a_file_that_is_closed_to_the_agent() {
    let mut opened = Vec::new();
    for place in ClosedPlace::ALL {
        // Arrange
        let files = FileShell::new(place).expect("the shell can be set up");
        files.debugging.let_agents_run_programs();
        files.lead_to(&files.closed);

        // Act
        files.start_for(AGENT).expect("the program pauses");

        // Assert
        assert_eq!(files.pause(), json!(["paused", "breakpoint", 1]), "{place:?}");
        if files.is_open(SECRET_FILE) {
            opened.push(place);
        }
    }
    assert!(opened.is_empty(), "closed files that were opened for the agent: {opened:?}");
}

/// Covers DEBUGRUN-081 with DEBUGRUN-021, MCPOPTIONS-054, MCPOPTIONS-055 and MCPOPTIONS-059: a session that Step Into or Step Over started belongs to whoever
/// ran the command, as one that Start started. When the first statement is in a file that is closed to agents, the file is not opened for an agent and is
/// opened for a person, and the pause is the same for both.
#[test]
fn pause_when_a_step_without_a_session_started_the_program_should_open_a_closed_file_only_for_a_person() {
    for place in ClosedPlace::ALL {
        for command in [STEP_INTO, STEP_OVER] {
            for (origin, is_for_a_person) in [(AGENT, false), (CommandOrigin::User, true)] {
                // Arrange
                let files = FileShell::new(place).expect("the shell can be set up");
                files.debugging.let_agents_run_programs();
                files.lead_to(&files.closed);

                // Act
                let outcome = files.run_for(origin, command);
                files.debugging.finish_start(&outcome).expect("the start goes on");
                files.wait_for_pause(1).expect("the program pauses");
                let is_open = if is_for_a_person { files.wait_until_open(SECRET_FILE) } else { files.is_open(SECRET_FILE) };

                // Assert
                assert_eq!(files.pause(), json!(["paused", "entry", 1]), "{place:?}, {command}, for a person: {is_for_a_person}");
                assert_eq!(is_open, is_for_a_person, "{place:?}, {command}: whether the file opened, for a person: {is_for_a_person}");
            }
        }
    }
}

/// Covers DEBUGRUN-081 with MCPOPTIONS-055: in the session of an agent, the agent stepped or continued to a pause in a file that is closed to it, after one in
/// a file that it may use. The first file is opened and the second is not, and the second pause is as every other one.
///
/// What is wrong: the file is opened on behalf of Rustide, which may use every file.
#[test]
fn pause_when_an_agent_let_its_program_go_on_should_not_open_a_file_that_is_closed_to_the_agent() {
    let mut opened = Vec::new();
    for place in ClosedPlace::ALL {
        for (command, pause_reason) in [(STEP_OVER, "step"), (CONTINUE, "breakpoint")] {
            // Arrange
            let files = FileShell::new(place).expect("the shell can be set up");
            files.debugging.let_agents_run_programs();
            files.lead_to(&files.ordinary);
            let program = files.start_for(AGENT).expect("the program pauses");
            let is_ordinary_open = files.wait_until_open(ORDINARY_FILE);
            files.lead_to(&files.closed);

            // Act
            files.go_on_for(AGENT, command, &program).expect("the program pauses again");

            // Assert
            assert!(is_ordinary_open, "{place:?}, {command}: the file that the agent may use did not open");
            assert_eq!(files.pause(), json!(["paused", pause_reason, 2]), "{place:?}, {command}");
            if files.is_open(SECRET_FILE) {
                opened.push((place, command));
            }
        }
    }
    assert!(opened.is_empty(), "closed files that were opened for the agent: {opened:?}");
}

/// Covers DEBUGRUN-081 with MCPOPTIONS-059: the folders of an agent belong to its connection. A file outside the folder of the solution, in a folder that was
/// given to the connection which started the program, is opened; the same file is not for a connection that was given another folder.
///
/// What is wrong: the file is opened whatever folders the connection has.
#[test]
fn pause_when_a_connection_started_the_program_should_open_a_file_only_in_the_folders_of_the_connection() {
    for has_folder in [true, false] {
        // Arrange
        let files = FileShell::new(ClosedPlace::Outside).expect("the shell can be set up");
        files.debugging.let_agents_run_programs();
        let connection = AgentConnectionId::new(7);
        let given = if has_folder { files.closed.parent().map(PathBuf::from) } else { Some(files.debugging.shell.path_of("Zeta")) };
        let folder = FolderPlace::new(given.expect("the file is in a folder")).follow();
        files.debugging.shell.context.update(|app| AgentFolders::give(app, connection, vec![folder]));
        files.lead_to(&files.closed);

        // Act
        files.start_for(CommandOrigin::Agent(Some(connection))).expect("the program pauses");
        let is_open = if has_folder { files.wait_until_open(SECRET_FILE) } else { files.is_open(SECRET_FILE) };

        // Assert
        assert_eq!(is_open, has_folder, "whether the file opened for a connection that has its folder: {has_folder}");
    }
}

/// Covers DEBUGRUN-081: in a session that a person started, the file is opened for the person, wherever it is, also when an agent stepped or continued to the
/// pause.
#[test]
fn pause_when_an_agent_let_the_program_of_a_person_go_on_should_open_the_file_for_the_person() {
    for place in ClosedPlace::ALL {
        for command in [STEP_OVER, CONTINUE] {
            // Arrange
            let files = FileShell::new(place).expect("the shell can be set up");
            files.lead_to(&files.ordinary);
            let program = files.start_for(CommandOrigin::User).expect("the program pauses");
            files.lead_to(&files.closed);

            // Act
            files.go_on_for(AGENT, command, &program).expect("the program pauses again");
            let is_open = files.wait_until_open(SECRET_FILE);

            // Assert
            assert!(is_open, "{place:?}, {command}: the file did not open for the person: {}", files.debugging.shell.state("debug.next-statement"));
        }
    }
}
