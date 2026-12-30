//! An end-to-end test with the real language host and the .NET SDK. It needs no network. Run `dotnet build host` first.

use std::{
    env, fs,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use rustide_commands::CommandOutcome;
use rustide_new_project::{ProjectCreationOptions, register_project_creation};
use rustide_user_interface::fixtures::expect_other_threads;
use rustide_workspace::{HostLaunchOptions, ProjectState};

use crate::{
    creation_shell::{CREATIONS, NEW, last_of, started},
    dialog_shell::{CHOOSE_OPTIONS, CREATE, DIALOG, NEXT, SELECT_KIND, SET_FRAMEWORK, SET_PROJECT_NAME},
    new_project_shell::{ADD_EXISTING, NewProjectShell, succeeded},
};

/// How long the host may take to read the projects. It is started for the test, on a computer that may be busy.
const WAIT_LIMIT: Duration = Duration::from_secs(150);

/// A project that needs no package from anywhere.
const PROJECT: &str = "<Project Sdk=\"Microsoft.NET.Sdk\"><PropertyGroup><TargetFramework>net11.0</TargetFramework></PropertyGroup></Project>";

/// Returns how to start the real host: the one `RUSTIDE_HOST_PATH` names, or else the one `dotnet build host` makes.
///
/// # Errors
///
/// Returns what to do when there is none.
fn real_host() -> Result<HostLaunchOptions, String> {
    let built = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../host/Rustide.Host/bin/Debug/net11.0/Rustide.Host.dll");
    let assembly = env::var_os("RUSTIDE_HOST_PATH").map_or(built, PathBuf::from);
    if !assembly.exists() {
        return Err(format!("{} does not exist; run `dotnet build host` first", assembly.display()));
    }
    let dotnet = env::var_os("RUSTIDE_DOTNET").map_or_else(|| PathBuf::from("dotnet"), PathBuf::from);
    Ok(HostLaunchOptions::new(dotnet, assembly))
}

/// Waits until the host has read the project `name`, and returns whether the project has its file then: not when it could not be read, or not in time.
fn has_its_file(shell: &NewProjectShell, name: &str) -> bool {
    let path = shell.files.path(&format!("Shop/{name}/{name}.csproj"));
    let deadline = Instant::now() + WAIT_LIMIT;
    while Instant::now() < deadline {
        shell.context.run_until_parked();
        let session = shell.context.read(|app| shell.solution.read(app).session().cloned());
        match session.as_ref().and_then(|opened| opened.project_state(&path)) {
            Some(ProjectState::Loaded(_)) => {
                let tree = session.map(|opened| opened.build_tree());
                return tree.is_some_and(|built| built.project_of(&path).is_some_and(|node| built.files_below(node).any(|file| file.ends_with("Code.cs"))));
            }
            Some(ProjectState::Failed { .. } | ProjectState::Outdated { .. } | ProjectState::Unloaded) => return false,
            Some(ProjectState::Loading) | None => thread::park_timeout(Duration::from_millis(20)),
        }
    }
    false
}

/// Waits until `is_met` holds, and returns whether it does in time.
fn wait_until(shell: &NewProjectShell, is_met: impl Fn() -> bool) -> bool {
    let deadline = Instant::now() + WAIT_LIMIT;
    while Instant::now() < deadline {
        shell.context.run_until_parked();
        if is_met() {
            return true;
        }
        thread::park_timeout(Duration::from_millis(20));
    }
    false
}

/// Covers NEWPROJ-050: the real language host reads the solution file that Rustide wrote and the project that was added, with its files.
#[test]
fn add_existing_project_when_the_real_language_host_runs_should_load_the_project() {
    // Arrange
    let host = real_host().expect("the host was built");
    let shell = NewProjectShell::with_host(host).expect("the shell can be set up");
    expect_other_threads(&shell.context);
    for name in ["App", "Library"] {
        shell.files.write(&format!("Shop/{name}/{name}.csproj"), PROJECT);
        shell.files.write(&format!("Shop/{name}/Code.cs"), "public class Code;");
    }
    let path = shell.files.solution_path();
    fs::write(&path, "<Solution>\n  <Project Path=\"App/App.csproj\" />\n</Solution>\n").expect("the folder is writable");
    shell.context.update(|app| shell.solution.update(app, |service, context| service.open(path, context)));
    let first = has_its_file(&shell, "App");

    // Act
    shell.run(ADD_EXISTING, &[("path", "Library/Library.csproj")]);
    let added = has_its_file(&shell, "Library");

    // Assert
    assert!(first, "the first project is read: {}", shell.status());
    assert_eq!(shell.last_addition("result"), succeeded(), "{}", shell.status());
    assert!(added, "the added project is read: {}", shell.status());
}

/// Covers NEWPROJ-042, NEWPROJ-080 and NEWPROJ-089: the real language host creates a library with a new solution, which Rustide opens and reads.
#[test]
fn new_project_when_the_real_language_host_runs_should_create_and_load_it() {
    // Arrange
    let host = real_host().expect("the host was built");
    let shell = NewProjectShell::with_host(host.clone()).expect("the shell can be set up");
    expect_other_threads(&shell.context);
    let options = ProjectCreationOptions::new(host, shell.files.path("Cache"), None);
    shell.context.update(|app| register_project_creation(app, &shell.solution, &options)).expect("nothing is registered twice");
    let location = shell.files.path("Shop").to_string_lossy().into_owned();
    let pairs = [("kind", "classlib"), ("name", "Core"), ("solutionName", "River"), ("location", location.as_str())];

    // Act
    let outcome = shell.run("file.new-project", &pairs);

    // Assert
    started(&outcome).expect("the creation starts");
    let deadline = Instant::now() + WAIT_LIMIT;
    while Instant::now() < deadline && last_of(&shell.state(CREATIONS))["result"] == "running" {
        shell.context.run_until_parked();
        thread::park_timeout(Duration::from_millis(20));
    }
    assert_eq!(last_of(&shell.state(CREATIONS))["result"], succeeded(), "{}", shell.status());
    assert!(shell.files.path("Shop/River/Core/Class1.cs").exists());
    assert_eq!(shell.projects(), ["Core"]);
    assert!(!shell.files.everything_below("Cache").is_empty(), "what is remembered goes to the folder that was handed in");
}

/// Covers NEWPROJ-001, NEWPROJ-035, NEWPROJ-036, NEWPROJ-040 and NEWPROJ-042: a person goes from the first page of the dialog to a solution that is open and
/// read, with the kinds of the real .NET SDK and the project that the real language host creates.
#[test]
fn dialog_when_the_real_language_host_runs_should_lead_to_an_open_solution() {
    // Arrange
    let host = real_host().expect("the host was built");
    let shell = NewProjectShell::with_host(host.clone()).expect("the shell can be set up");
    expect_other_threads(&shell.context);
    let options = ProjectCreationOptions::new(host, shell.files.path("Cache"), None).with_projects_folder(shell.files.path("Projects"));
    shell.context.update(|app| register_project_creation(app, &shell.solution, &options)).expect("nothing is registered twice");
    let act = |id, pairs: &[(&str, &str)]| assert_eq!(shell.run(id, pairs), CommandOutcome::Completed, "{id}: {}", shell.state(DIALOG));
    let can_go_on = || wait_until(&shell, || shell.state(DIALOG)["canGoOn"] == true);

    // Act
    act(NEW, &[]);
    let is_listed = wait_until(&shell, || shell.state(DIALOG)["isListing"] == false);
    act(SELECT_KIND, &[("kind", "console"), ("language", "C#")]);
    act(NEXT, &[]);
    act(SET_PROJECT_NAME, &[("text", "River")]);
    let is_place_right = can_go_on();
    act(CHOOSE_OPTIONS, &[]);
    act(SET_FRAMEWORK, &[("framework", "net11.0")]);
    let is_all_right = can_go_on();
    let begun = shell.run(CREATE, &[]);
    let has_closed = wait_until(&shell, || shell.state(DIALOG).is_null() || shell.state(DIALOG)["failure"].is_string());

    // Assert
    assert_eq!((is_listed, is_place_right, is_all_right, has_closed), (true, true, true, true), "{}", shell.state(DIALOG));
    assert!(matches!(begun, CommandOutcome::Completed), "{begun:?}");
    assert!(shell.state(DIALOG).is_null(), "the dialog closes: {}", shell.state(DIALOG)["failure"]);
    assert_eq!(last_of(&shell.state(CREATIONS))["result"], succeeded(), "{}", shell.status());
    assert_eq!(shell.projects(), ["River"]);
    let program = shell.files.path("Projects/River/River/Program.cs");
    assert!(program.exists());
    let project = shell.files.path("Projects/River/River/River.csproj");
    let is_read = wait_until(&shell, || {
        let session = shell.context.read(|app| shell.solution.read(app).session().cloned());
        session.is_some_and(|opened| matches!(opened.project_state(&project), Some(ProjectState::Loaded(_))))
    });
    assert!(is_read, "the created project is read: {}", shell.status());
}
