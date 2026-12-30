//! Integration tests for Open Folder in File Explorer and Open in Terminal (specs/solution-explorer/context-menus.md, SECTX-047), with a stand-in for the
//! programs of the operating system.

use std::{
    io,
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::App;
use parking_lot::Mutex;
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, FolderOpener, FolderProgram, FolderPrograms, fixtures::switch_mcp};

use crate::file_shell::FileShell;

/// The command that shows a folder in the file manager.
const OPEN_FOLDER: &str = "solution-explorer.open-folder-in-file-explorer";

/// The command that opens a terminal in a folder.
const OPEN_IN_TERMINAL: &str = "solution-explorer.open-in-terminal";

/// An opener that writes down what it is told to open, or fails when it has a reason.
#[derive(Debug, Default)]
struct RecordedFolders {
    /// What it was told to open.
    opened: Mutex<Vec<(FolderProgram, PathBuf)>>,
    /// Why it fails, if it does.
    refusal: Option<String>,
}

impl FolderOpener for RecordedFolders {
    fn open(&self, program: FolderProgram, folder: &Path) -> io::Result<()> {
        self.opened.lock().push((program, folder.to_path_buf()));
        self.refusal.as_ref().map_or(Ok(()), |reason| Err(io::Error::other(reason.clone())))
    }
}

/// Returns the shell with a solution on disk and the stand-in for the programs, which fails for `refusal` when there is one.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn shell_with_programs(refusal: Option<&str>) -> Result<(FileShell, Arc<RecordedFolders>), String> {
    let files = FileShell::new()?;
    let recorded = Arc::new(RecordedFolders { opened: Mutex::default(), refusal: refusal.map(str::to_owned) });
    let used = Arc::<RecordedFolders>::clone(&recorded);
    files.shell.context.update(|app| FolderPrograms::use_opener(app, used));
    Ok((files, recorded))
}

/// Returns the last parts of the folders that `recorded` was told to open, with the program each time.
fn names(recorded: &RecordedFolders) -> Vec<(FolderProgram, String)> {
    let name_of = |folder: &Path| folder.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    recorded.opened.lock().iter().map(|(program, folder)| (*program, name_of(folder))).collect()
}

/// Covers SECTX-047: a folder is opened itself, and for a project the folder that its file is in, each with its program.
#[test]
fn open_folder_when_run_on_a_project_or_folder_should_open_its_folder() {
    // Arrange
    let (files, recorded) = shell_with_programs(None).expect("the shell can be set up");
    let programs = [(OPEN_FOLDER, FolderProgram::FileManager), (OPEN_IN_TERMINAL, FolderProgram::Terminal)];

    for (command, program) in programs {
        for (place, expected) in [("Sample.Library", "Sample.Library"), ("Sample.Library/Models", "Models")] {
            // Act
            let outcome = files.shell.run(command, &[("node", &files.key(place))]);

            // Assert
            assert_eq!(outcome, CommandOutcome::Completed, "case: {command} {place}");
            assert_eq!(names(&recorded), [(program, expected.to_owned())], "case: {command} {place}");
            recorded.opened.lock().clear();
        }
    }
}

/// Covers SECTX-047 and SECTX-043: every selected folder is opened in the file manager, and a terminal is for one folder.
#[test]
fn open_folder_when_several_nodes_are_selected_should_open_each_but_no_terminal() {
    // Arrange
    let (files, recorded) = shell_with_programs(None).expect("the shell can be set up");
    let keys = ["Sample.Library", "Sample.Library/Models"].map(|place| files.key(place)).join(";");
    files.shell.run("solution-explorer.select-nodes", &[("nodes", &keys)]);

    // Act
    let in_a_terminal = files.shell.run(OPEN_IN_TERMINAL, &[]);
    let in_the_file_manager = files.shell.run(OPEN_FOLDER, &[]);

    // Assert
    assert!(matches!(&in_a_terminal, CommandOutcome::Failed { message } if message.contains("several")), "{in_a_terminal:?}");
    assert_eq!(in_the_file_manager, CommandOutcome::Completed);
    let expected = ["Sample.Library", "Models"].map(|name| (FolderProgram::FileManager, name.to_owned()));
    assert_eq!(names(&recorded), expected);
}

/// Covers SECTX-047: a file has no folder of its own, so nothing is started for it.
#[test]
fn open_folder_when_run_on_a_file_should_be_refused() {
    // Arrange
    let (files, recorded) = shell_with_programs(None).expect("the shell can be set up");
    let key = files.key("Sample.Library/Models/Customer.cs");

    for command in [OPEN_FOLDER, OPEN_IN_TERMINAL] {
        // Act
        let outcome = files.shell.run(command, &[("node", &key)]);

        // Assert
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains("Customer.cs")), "{command}: {outcome:?}");
        assert_eq!(names(&recorded), Vec::new());
    }
}

/// Covers SECTX-047: when the program cannot be started, the status bar says why.
#[test]
fn open_in_terminal_when_no_program_can_be_started_should_say_why() {
    // Arrange
    let (files, _recorded) = shell_with_programs(Some("no terminal program was found")).expect("the shell can be set up");

    // Act
    files.shell.run(OPEN_IN_TERMINAL, &[("node", &files.key("Sample.Library"))]);

    // Assert
    let status = files.shell.status();
    assert!(status.contains("no terminal program was found"), "{status}");
}

/// Covers SECTX-047 and AGENTS.md rule 30: where nothing starts programs, as in Rustide without a window, the command says so.
#[test]
fn open_folder_when_nothing_starts_programs_should_fail() {
    // Arrange
    let files = FileShell::new().expect("the shell can be set up");

    // Act
    let outcome = files.shell.run(OPEN_FOLDER, &[("node", &files.key("Sample.Library"))]);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{outcome:?}");
}

/// Covers SECTX-047 and ADR 0006: an agent starts no program while Run Programs is off, which it is at first.
#[test]
fn run_for_when_an_agent_opens_a_folder_without_the_permission_should_be_refused() {
    // Arrange
    let (files, recorded) = shell_with_programs(None).expect("the shell can be set up");
    let arguments = CommandArguments::default().with("node", files.key("Sample.Library"));
    files.shell.context.update(|app| switch_mcp(app, true));

    for command in [OPEN_FOLDER, OPEN_IN_TERMINAL] {
        // Act
        let run = |app: &mut App| CommandDispatcher::run(CommandId::new(command), &arguments, app);
        let outcome = files.shell.context.update(|app| CommandDispatcher::run_for(app, CommandOrigin::Agent(None), run));
        files.shell.context.run_until_parked();

        // Assert
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{command}: {outcome:?}");
        assert_eq!(names(&recorded), Vec::new(), "{command}");
    }
}
