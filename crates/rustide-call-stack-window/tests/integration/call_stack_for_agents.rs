//! Integration tests for what an agent gets of the Call Stack (DEBUGRUN-117, DEBUGRUN-118).

use std::{fs, path::Path};

use rustide_commands::{AgentConnectionId, CommandOrigin, CommandOutcome};
use rustide_debug_adapter::fixtures::FakeDebuggedProgram;
use rustide_user_interface::{AgentFolders, FolderPlace, READ_PROGRAM_OUTPUT};
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::call_stack_shell::{CallStackShell, FRAMES, WINDOW, external, failure, frame, list};

/// The shell with a program that is paused in a file outside the folder of an agent.
struct AgentShell {
    /// The shell.
    shell: CallStackShell,
    /// The agent.
    agent: CommandOrigin,
    /// The program.
    _program: FakeDebuggedProgram,
    /// The folder with the folder of the agent and one that is not the agent's; removed when the shell is dropped.
    _root: TempDir,
}

impl AgentShell {
    /// Pauses a program with the frames: 1 outside the agent's folder, 2 of external code, 3 inside the folder, 4 with a path that is that of no ordinary
    /// file, and more below that are not listed.
    ///
    /// # Errors
    ///
    /// Returns what could not be set up or did not happen.
    fn new() -> Result<Self, String> {
        let root = tempfile::tempdir().map_err(|error| error.to_string())?;
        let (work, elsewhere) = (root.path().join("work"), root.path().join("elsewhere"));
        for folder in [&work, &elsewhere] {
            fs::create_dir_all(folder).map_err(|error| error.to_string())?;
            fs::write(folder.join("Pier.cs"), "class Pier;").map_err(|error| error.to_string())?;
        }
        let path = |folder: &Path| folder.join("Pier.cs").to_string_lossy().into_owned();
        let mut frames = vec![frame("Walrus()", &path(&elsewhere), 5), external("Start()"), frame("Open()", &path(&work), 6), frame("Walrus()", "Pier.cs", 7)];
        frames.extend((0..1_000).map(|_| frame("Again()", &path(&work), 8)));
        let (shell, program) = CallStackShell::paused_with(frames)?;
        let connection = AgentConnectionId::new(7);
        let agent = CommandOrigin::Agent(Some(connection));
        shell.context.update(|app| AgentFolders::give(app, connection, vec![FolderPlace::new(work).follow()]));
        // Where the paths lead is found out on another thread.
        if !shell.wait_until(|waiting| list(&waiting.state_for(agent, FRAMES), "frames").len() > 1) {
            return Err(format!("the agent gets no frame: {}", shell.state_for(agent, FRAMES)));
        }
        Ok(Self { shell, agent, _program: program, _root: root })
    }
}

/// Covers DEBUGRUN-117: a frame outside the folders of the agent, and one whose path is that of no ordinary file, are left out of both states with everything
/// that would tell of them. The frames of external code and those inside keep their numbers. A person gets all of them.
#[test]
fn states_when_an_agent_reads_them_should_leave_out_the_frames_outside_its_folders() {
    // Arrange
    let mut of_agent = AgentShell::new().expect("the program pauses");
    let _window = of_agent.shell.open_window();
    let shell = &of_agent.shell;

    // Act
    let [frames, window] = [FRAMES, WINDOW].map(|state| shell.state_for(of_agent.agent, state));
    let [all_frames, whole_window] = [FRAMES, WINDOW].map(|state| shell.state(state));

    // Assert
    let numbers =
        |state: &Value, field: &str| -> Vec<Value> { list(state, field).iter().take(4).map(|frame| frame.get("frame").cloned().unwrap_or_default()).collect() };
    assert_eq!(
        (numbers(&frames, "frames"), numbers(&window, "rows")),
        (vec![json!(2), json!(3), json!(5), json!(6)], vec![json!(2), json!(3), json!(5), json!(6)])
    );
    for state in [&frames, &window] {
        assert!(!state.to_string().contains("Walrus") && !state.to_string().contains("elsewhere"), "{state}");
    }
    assert_eq!((frames.get("notListedCount"), all_frames.get("notListedCount")), (None, Some(&json!(4))));
    assert_eq!(
        (numbers(&all_frames, "frames"), numbers(&whole_window, "rows")),
        (vec![json!(1), json!(2), json!(3), json!(4)], vec![json!(1), json!(2), json!(3), json!(4)])
    );
}

/// Covers DEBUGRUN-117: the commands refuse a frame that is left out in the words for one that is not there, and change nothing. A frame inside can be chosen
/// without any permission.
#[test]
fn frame_commands_when_an_agent_names_a_frame_outside_its_folders_should_refuse_it_as_one_that_is_not_there() {
    // Arrange
    let of_agent = AgentShell::new().expect("the program pauses");
    let shell = &of_agent.shell;
    shell.run("debug.set-current-frame", &[("frame", "3")]);
    let before = (shell.state(FRAMES), shell.state(WINDOW));

    for command in ["debug.set-current-frame", "call-stack.select-row"] {
        // Act
        let absent = shell.run_for(of_agent.agent, command, &[("frame", "2000")]);
        let outside = ["1", "4"].map(|number| (number, shell.run_for(of_agent.agent, command, &[("frame", number)])));

        // Assert
        assert!(failure(&absent).contains("2000"), "{absent:?}");
        for (number, outcome) in outside {
            assert_eq!(failure(&outcome), failure(&absent).replace("2000", number), "{command}");
        }
        assert_eq!((shell.state(FRAMES), shell.state(WINDOW)), before, "{command}");
    }
    let allowed = shell.run_for(of_agent.agent, "debug.set-current-frame", &[("frame", "5")]);
    assert_eq!((allowed, shell.current()), (CommandOutcome::Completed, Some(5)));
}

/// Covers DEBUGRUN-118: Copy needs the permission to read what a program holds. With it, it is refused in the same words when nothing is selected and when one
/// of the selected rows is one that the agent is not told of, whoever selected that, and the clipboard stays.
#[test]
fn copy_when_an_agent_runs_it_should_tell_nothing_of_the_frames_outside_its_folders() {
    // Arrange
    let of_agent = AgentShell::new().expect("the program pauses");
    let shell = &of_agent.shell;
    let copy = || shell.run_permitted(of_agent.agent, READ_PROGRAM_OUTPUT.name, "call-stack.copy");

    // Act
    let nothing_selected = copy();
    shell.run("call-stack.select-row", &[("frame", "1")]);
    let outside = copy();
    shell.run("call-stack.select-row", &[("frame", "3"), ("selection", "toggle")]);
    let one_of_two = copy();
    let everything = (shell.run_for(of_agent.agent, "call-stack.select-all", &[]), copy());
    let untouched = shell.clipboard();
    shell.run_for(of_agent.agent, "call-stack.select-row", &[("frame", "3")]);
    let without_permission = shell.run_for(of_agent.agent, "call-stack.copy", &[]);
    let still_untouched = shell.clipboard();
    let inside = copy();

    // Assert
    assert!(!failure(&nothing_selected).is_empty(), "{nothing_selected:?}");
    assert_eq!([&outside, &one_of_two, &everything.1], [&nothing_selected; 3]);
    assert_eq!((everything.0, untouched), (CommandOutcome::Completed, String::new()));
    assert!(!failure(&without_permission).is_empty() && without_permission != nothing_selected, "{without_permission:?}");
    assert_eq!((still_untouched, inside, shell.clipboard()), (String::new(), CommandOutcome::Completed, "Open() Line 6\tC#".to_owned()));
}

/// Covers DEBUGRUN-118: Switch To Frame refuses a row that the agent is not told of as it does when nothing is selected, and the menu in the state looks the
/// same then. A frame inside needs no permission.
#[test]
fn switch_to_frame_when_the_selected_row_is_outside_the_folders_of_an_agent_should_be_refused_as_without_one() {
    // Arrange
    let of_agent = AgentShell::new().expect("the program pauses");
    let shell = &of_agent.shell;
    let seen = || {
        let menu = shell.state_for(of_agent.agent, WINDOW).get("contextMenu").cloned();
        (shell.run_for(of_agent.agent, "call-stack.switch-to-frame", &[]), menu)
    };

    // Act
    let nothing_selected = seen();
    shell.run("call-stack.select-row", &[("frame", "1")]);
    let outside = seen();
    let current = shell.current();
    shell.run_for(of_agent.agent, "call-stack.select-row", &[("frame", "3")]);
    let inside = seen();

    // Assert
    assert!(!failure(&nothing_selected.0).is_empty() && nothing_selected.1.is_some(), "{nothing_selected:?}");
    assert_eq!((outside, current), (nothing_selected, Some(1)));
    assert_eq!((inside.0, shell.current()), (CommandOutcome::Completed, Some(3)));
}
