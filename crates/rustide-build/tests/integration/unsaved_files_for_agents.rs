//! Behavior tests for what an agent reads when a person builds or starts and a file outside the agent's folders cannot be saved first
//! (specs/shell/file-commands.md, FILECMD-053; specs/build/building.md, BUILD-021 and BUILD-070; specs/options/mcp-page.md, MCPOPTIONS-059).

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use gpui::App;
use rustide_commands::{AgentConnectionId, CommandArguments, CommandId, CommandOrigin};
use rustide_testkit::link_folder;
use rustide_user_interface::{AgentFolders, CommandDispatcher, FolderPlace, StateRegistry, fixtures::switch_mcp};
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::{
    build_shell::{BUILD_SOLUTION, BuildShell},
    config_shell::{ConfigShell, PROJECT},
    debugging_shell::{DebuggingShell, START},
};

/// The state of the builds.
const BUILDS: &str = "build.status";

/// The state of the starts.
const STARTS: &str = "debug.starts";

/// The state of the status bar.
const STATUS_BAR: &str = "shell.status-bar";

/// What an agent reads in place of the name of a file outside its folders and of why it could not be saved.
const NOT_SAVED: &str = "A file could not be saved.";

/// Why the file outside could not be saved. It is as telling as the name.
const REASON: &str = "Quagga holds it";

/// A word in the name of every file outside. No sentence of Rustide has it.
const SECRET: &str = "Zanzibar";

/// An agent that was given folders.
const AGENT: AgentConnectionId = AgentConnectionId::new(1);

/// An agent of another connection, which was given none.
const OTHER_AGENT: AgentConnectionId = AgentConnectionId::new(2);

/// Returns the state `state` as `origin` reads it.
fn read_by(shell: &BuildShell, origin: CommandOrigin, state: &str) -> Value {
    shell.context.update(|app| read(app, origin, state))
}

/// Returns the state `state` of `app` as `origin` reads it.
fn read(app: &mut App, origin: CommandOrigin, state: &str) -> Value {
    CommandDispatcher::run_for(app, origin, |reader| StateRegistry::read(reader, state)).unwrap_or_default()
}

/// Returns the states in which an agent that was given no folder reads the secret name. Before anything has failed these are the ones that tell of the document
/// that a person has open, which is no secret (MCPOPTIONS-059).
fn states_naming(shell: &BuildShell) -> Vec<&'static str> {
    let states = shell.context.read(StateRegistry::states);
    states.into_iter().map(|(id, _)| id).filter(|id| read_by(shell, CommandOrigin::Agent(None), id).to_string().contains(SECRET)).collect()
}

/// Returns the states in which the agent of `connection` reads the reason, or the secret name when they are none of `named_before`.
fn states_telling(shell: &BuildShell, connection: Option<AgentConnectionId>, named_before: &[&str]) -> Vec<&'static str> {
    let states = shell.context.read(StateRegistry::states);
    let is_telling = |id: &&str| {
        let value = read_by(shell, CommandOrigin::Agent(connection), id).to_string();
        value.contains(REASON) || (value.contains(SECRET) && !named_before.contains(id))
    };
    states.into_iter().map(|(id, _)| id).filter(is_telling).collect()
}

/// Switches MCP on and gives `folder` to the agent of [`AGENT`].
fn give(shell: &BuildShell, folder: &Path) {
    let given = FolderPlace::new(folder).follow();
    shell.context.update(|app| {
        switch_mcp(app, true);
        AgentFolders::give(app, AGENT, vec![given]);
    });
}

/// Opens the changed file `path`, runs `command` as a person does, and lets saving the file fail, so that what was asked for is given up. Returns what
/// [`states_naming`] gave before the command.
///
/// # Errors
///
/// Returns that it was not given up, with the state `state`.
fn give_up(shell: &BuildShell, path: &Path, command: &'static str, state: &str) -> Result<Vec<&'static str>, String> {
    let (_path, saved) = shell.open_changed_document(&path.to_string_lossy());
    let named_before = states_naming(shell);
    shell.run(command);
    saved.try_send(Err(REASON.to_owned())).map_err(|error| error.to_string())?;
    let is_given_up = shell.wait_until(|waiting| waiting.state(state).to_string().contains("notStarted"));
    if is_given_up { Ok(named_before) } else { Err(format!("it goes on: {}", shell.state(state))) }
}

/// Returns a folder outside every solution, and the path of the secret file in it.
///
/// # Errors
///
/// Returns why the folder could not be created.
fn outside() -> io::Result<(TempDir, PathBuf)> {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("Zanzibar.cs");
    Ok((folder, path))
}

/// Covers FILECMD-053 with BUILD-021 and BUILD-070: a person builds, and a file outside the agent's folders cannot be saved. The person reads which and why,
/// the agent only that one could not be saved: in the status bar, in the newest build and in the list of builds.
#[test]
fn build_solution_when_a_file_outside_cannot_be_saved_for_a_person_should_not_name_it_to_an_agent() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");
    let (_folder, path) = outside().expect("a temporary folder can be created");
    shell.context.update(|app| switch_mcp(app, true));

    // Act
    let named_before = give_up(&shell, &path, BUILD_SOLUTION, BUILDS).expect("the build does not start");

    // Assert
    let reason = shell.current()["reason"].as_str().unwrap_or_default().to_owned();
    for told in [&reason, &shell.status_bar()] {
        assert!(told.contains(SECRET) && told.contains(REASON), "the person reads which file and why: {told}");
    }
    let builds = read_by(&shell, CommandOrigin::Agent(None), BUILDS);
    assert_eq!(states_telling(&shell, None, &named_before), Vec::<&str>::new(), "{builds}");
    assert_eq!((&builds["current"]["state"], &builds["current"]["number"]), (&json!("notStarted"), &json!(1)), "{builds}");
    for build in [&builds["current"], &builds["recent"][0]] {
        assert!(build["reason"].as_str().is_none_or(|told| told.contains(NOT_SAVED)), "{build}");
    }
    assert!(builds["current"]["reason"].is_string(), "{builds}");
    let status = read_by(&shell, CommandOrigin::Agent(None), STATUS_BAR);
    assert!(status.to_string().contains(NOT_SAVED), "{status}");
}

/// Covers FILECMD-053: of a file in the agent's folders it reads what the person reads, also in a folder that was given to its connection alone. An agent of
/// another connection reads no name of that one.
#[test]
fn build_solution_when_the_file_is_in_the_folder_of_one_connection_should_name_it_to_that_one_only() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");
    let (folder, path) = outside().expect("a temporary folder can be created");
    give(&shell, folder.path());

    // Act
    let named_before = give_up(&shell, &path, BUILD_SOLUTION, BUILDS).expect("the build does not start");

    // Assert
    for state in [BUILDS, STATUS_BAR] {
        let of_the_person = read_by(&shell, CommandOrigin::User, state);
        assert!(of_the_person.to_string().contains(SECRET), "{state}: {of_the_person}");
        assert_eq!(read_by(&shell, CommandOrigin::Agent(Some(AGENT)), state), of_the_person, "{state}");
    }
    for other in [Some(OTHER_AGENT), None] {
        assert_eq!(states_telling(&shell, other, &named_before), Vec::<&str>::new(), "{other:?}");
    }
}

/// Covers FILECMD-053: a file in the solution's folder is named to every agent as to the person.
#[test]
fn build_solution_when_a_file_inside_cannot_be_saved_for_a_person_should_name_it_to_an_agent() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");
    shell.context.update(|app| switch_mcp(app, true));

    // Act
    give_up(&shell, &shell.path_of("Zanzibar.cs"), BUILD_SOLUTION, BUILDS).expect("the build does not start");

    // Assert
    for state in [BUILDS, STATUS_BAR] {
        let of_the_person = read_by(&shell, CommandOrigin::User, state);
        assert!(of_the_person.to_string().contains(SECRET), "{state}: {of_the_person}");
        assert_eq!(read_by(&shell, CommandOrigin::Agent(None), state), of_the_person, "{state}");
    }
}

/// Covers FILECMD-053 with MCPOPTIONS-059: a file behind a link in the solution's folder that leads outside is a file outside.
#[test]
fn build_solution_when_the_file_is_behind_a_link_that_leads_outside_should_not_name_it_to_an_agent() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");
    let (folder, path) = outside().expect("a temporary folder can be created");
    fs::write(&path, "theirs").expect("the folder is writable");
    link_folder(folder.path(), &shell.path_of("Linked")).expect("the link can be made");
    shell.context.update(|app| switch_mcp(app, true));

    // Act
    let linked = shell.path_of("Linked").join("Zanzibar.cs");
    let named_before = give_up(&shell, &linked, BUILD_SOLUTION, BUILDS).expect("the build does not start");

    // Assert
    assert!(shell.status_bar().contains(SECRET), "the person reads which file: {}", shell.status_bar());
    assert_eq!(states_telling(&shell, None, &named_before), Vec::<&str>::new());
}

/// Covers FILECMD-053: when several files cannot be saved, an agent reads the names of those in its folders and no other, whichever comes first.
#[test]
fn build_solution_when_files_inside_and_outside_cannot_be_saved_should_name_only_those_inside_to_an_agent() {
    let mut problems = Vec::new();
    for is_outside_first in [true, false] {
        // Arrange
        let shell = BuildShell::new().expect("the shell can be set up");
        let (_folder, path) = outside().expect("a temporary folder can be created");
        shell.context.update(|app| switch_mcp(app, true));
        let mut paths = vec![shell.path_of("Customer.cs"), path];
        if is_outside_first {
            paths.reverse();
        }
        let saves: Vec<_> = paths.iter().map(|opened| shell.open_changed_document(&opened.to_string_lossy()).1).collect();
        let named_before = states_naming(&shell);

        // Act
        shell.run(BUILD_SOLUTION);
        for (saved, failing) in saves.iter().zip(&paths) {
            let reason = if failing.ends_with("Customer.cs") { "the disk is full" } else { REASON };
            saved.try_send(Err(reason.to_owned())).expect("the document waits");
        }

        // Assert
        assert_eq!(shell.wait_for_end(), "notStarted", "outside first: {is_outside_first}");
        let of_the_person = shell.status_bar();
        assert!(["Customer.cs", SECRET].iter().all(|name| of_the_person.contains(name)), "the person reads both: {of_the_person}");
        for state in [BUILDS, STATUS_BAR] {
            let told = read_by(&shell, CommandOrigin::Agent(None), state).to_string();
            assert!(told.contains("Customer.cs"), "outside first: {is_outside_first}: {state}: {told}");
        }
        let telling = states_telling(&shell, None, &named_before);
        if !telling.is_empty() {
            problems.push(format!("outside first: {is_outside_first}: told in {telling:?}"));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// Covers FILECMD-053: once the open solution, in whose folder the file is, was closed, its folder is none of an agent's any more, and what was said about the
/// build is read without the name.
#[test]
fn build_solution_when_the_solution_is_closed_afterwards_should_not_go_on_naming_its_file_to_an_agent() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");
    shell.context.update(|app| switch_mcp(app, true));
    let named_before = give_up(&shell, &shell.path_of("Zanzibar.cs"), BUILD_SOLUTION, BUILDS).expect("the build does not start");

    // Act
    shell.close_solution();

    // Assert
    assert_eq!(states_telling(&shell, None, &named_before), Vec::<&str>::new());
}

/// Covers FILECMD-053 with DEBUGRUN-124 and BUILD-021: a person starts the project, with the debugger or without, or starts it again. The state of the starts
/// and the status bar go on saying which project was not started, and name no file outside to an agent.
#[test]
fn start_when_a_file_outside_cannot_be_saved_for_a_person_should_not_name_it_to_an_agent() {
    let mut problems = Vec::new();
    for (command, is_running) in [(START, false), ("debug.start-without-debugging", false), ("debug.restart", true)] {
        // Arrange
        let (debugging, _program) = if is_running {
            DebuggingShell::in_state("running").expect("the program runs")
        } else {
            (DebuggingShell::new().expect("the shell can be set up"), None)
        };
        let (_folder, path) = outside().expect("a temporary folder can be created");
        debugging.shell.context.update(|app| switch_mcp(app, true));

        // Act
        let named_before = give_up(&debugging.shell, &path, command, STARTS).expect("the program is not started");

        // Assert
        let of_the_person = debugging.newest_start()["reason"].clone();
        assert!(debugging.shell.status_bar().contains(SECRET), "{command}: the person reads which file: {}", debugging.shell.status_bar());
        let starts = read_by(&debugging.shell, CommandOrigin::Agent(None), STARTS);
        let status = read_by(&debugging.shell, CommandOrigin::Agent(None), STATUS_BAR).to_string();
        let telling = states_telling(&debugging.shell, None, &named_before);
        if !telling.is_empty() {
            problems.push(format!("{command}: told in {telling:?}, the person reads: {of_the_person}"));
        }
        let start = &starts["starts"][0];
        assert_eq!((&start["state"], &start["name"]), (&json!("notStarted"), &json!("Zeta")), "{command}");
        assert!(start["reason"].is_string(), "{command}: {start}");
        if !(status.contains(NOT_SAVED) && status.contains("Zeta")) {
            problems.push(format!("{command}: the status bar says: {status}"));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// Covers FILECMD-053 with BUILDCONFIG-056: a project file outside with changes of its configurations is a file that is saved before a build too.
#[test]
fn build_solution_when_a_project_file_outside_cannot_be_saved_for_a_person_should_not_name_it_to_an_agent() {
    // Arrange
    let files = SolutionOnDisk::new();
    let zanzibar = files.path("Outside/Zanzibar/Zanzibar.csproj");
    let project = zanzibar.to_string_lossy().into_owned();
    let solution = "<Solution>\n  <Project Path=\"App/App.csproj\" />\n  <Project Path=\"../Outside/Zanzibar/Zanzibar.csproj\" />\n</Solution>\n";
    let shell = ConfigShell::with_folder(&files.solution_folder(), solution, &[("App/App.csproj", PROJECT), (project.as_str(), PROJECT)], None);
    shell.context.update(|app| switch_mcp(app, true));
    let arguments = CommandArguments::default().with("name", "Staging").with("project", project.as_str()).with("createInProjects", "false");
    shell.context.update(|app| CommandDispatcher::run(CommandId::new("build.create-configuration"), &arguments, app));
    fs::write(&zanzibar, PROJECT.replacen("</PropertyGroup>", "", 1)).expect("the file can be written");

    // Act
    shell.run(BUILD_SOLUTION);

    // Assert
    let is_given_up = shell.wait_until(|waiting| waiting.state(BUILDS)["current"]["state"] == json!("notStarted"));
    let builds = shell.state(BUILDS);
    assert!(is_given_up, "the build goes on: {builds}");
    assert!(builds["current"]["reason"].to_string().contains("Zanzibar.csproj could not be saved"), "the person reads which file: {builds}");
    for state in [BUILDS, STATUS_BAR] {
        let told = shell.context.update(|app| read(app, CommandOrigin::Agent(None), state)).to_string();
        assert!(!told.contains("Zanzibar.csproj") && !told.contains("no valid"), "{state}: {told}");
        assert!(told.contains(NOT_SAVED), "{state}: {told}");
    }
}
