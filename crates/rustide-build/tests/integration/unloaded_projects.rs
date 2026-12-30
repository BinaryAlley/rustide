//! Behavior tests for what builds, the configurations and the startup project make of projects that the user has unloaded
//! (specs/solution-explorer/context-menus.md, SECTX-048, SECTX-049 and SECTX-058).

use std::path::PathBuf;

use rustide_commands::{CommandArguments, CommandOutcome};
use serde_json::Value;

use crate::{
    build_shell::BuildShell,
    startup_item::{SOLUTION, path_text, projects},
};

/// The project files that can be started, in the order of the solution.
const STARTED: [&str; 2] = ["Zeta/Zeta.csproj", "Alpha/Alpha.csproj"];

/// Returns the shell with the solution open.
///
/// # Errors
///
/// Returns why it could not be set up.
fn shell_with_projects() -> Result<BuildShell, String> {
    BuildShell::with_programs(SOLUTION, &projects(), |options| options)
}

/// Unloads the project files `relative` of the solution.
fn unload(shell: &BuildShell, relative: &[&str]) {
    let paths: Vec<PathBuf> = relative.iter().map(|path| shell.path_of(path)).collect();
    shell.context.update(|app| shell.solution.update(app, |service, context| service.unload_projects(&paths, context)));
    shell.context.run_until_parked();
}

/// Returns the startup project of `shell` as its state names it.
fn startup_project(shell: &BuildShell) -> Value {
    shell.state("debug.startup-items").get("startupProject").cloned().unwrap_or_default()
}

/// Covers SECTX-048: a build of the solution names the unloaded projects, so that the engine leaves them out.
#[test]
fn build_solution_when_a_project_is_unloaded_should_tell_the_engine_which_one() {
    // Arrange
    let shell = shell_with_projects().expect("the shell can be set up");
    unload(&shell, &["Lib/Lib.csproj"]);

    // Act
    let outcome = shell.run("build.build-solution");
    let build = shell.take_started_build().expect("the build starts");

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    let unloaded: Vec<PathBuf> = build.request.unloaded_project_paths.iter().map(PathBuf::from).collect();
    assert_eq!(unloaded, [shell.path_of("Lib/Lib.csproj")]);
}

/// Covers SECTX-058: an unloaded project that is named is refused with the reason, and nothing starts.
#[test]
fn build_project_when_the_named_project_is_unloaded_should_say_so_and_start_nothing() {
    // Arrange
    let shell = shell_with_projects().expect("the shell can be set up");
    unload(&shell, &["Lib/Lib.csproj"]);

    for command in ["build.build-project", "build.rebuild-project", "build.clean-project", "build.pack"] {
        // Act
        let outcome = shell.run_with(command, &CommandArguments::default().with("projects", "Lib"));

        // Assert
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains("Lib is unloaded")), "case: {command}: {outcome:?}");
        assert!(shell.host.try_next_start().is_none(), "case: {command}: a process was started");
    }
}

/// Covers SECTX-049: the first project that is still loaded becomes the startup project, and an unloaded one cannot be chosen.
#[test]
fn unload_projects_when_the_startup_project_is_among_them_should_make_another_one_it() {
    // Arrange
    let shell = shell_with_projects().expect("the shell can be set up");
    let before = startup_project(&shell);
    let [first, second] = STARTED;

    // Act
    unload(&shell, &[first]);
    let after = startup_project(&shell);
    let first_path = shell.path_of(first).to_string_lossy().into_owned();
    let refused = shell.run_with("debug.select-startup-item", &CommandArguments::default().with("project", &first_path));

    // Assert
    assert_eq!(before, path_text(&shell, first));
    assert_eq!(after, path_text(&shell, second));
    assert!(matches!(&refused, CommandOutcome::Failed { message } if message.contains("is unloaded")), "{refused:?}");
    assert_eq!(startup_project(&shell), after);
}

/// Covers SECTX-049 and SECTX-058: with no project left there is nothing to start and no configuration to choose.
#[test]
fn unload_projects_when_none_is_left_should_leave_nothing_to_start_or_to_choose() {
    // Arrange
    let shell = shell_with_projects().expect("the shell can be set up");
    let choices = ["build.set-configuration", "build.set-platform"];
    let before = choices.map(|id| shell.is_enabled(id));

    // Act
    unload(&shell, &["Zeta/Zeta.csproj", "Alpha/Alpha.csproj", "Lib/Lib.csproj"]);

    // Assert
    assert_eq!(before, [true, true]);
    assert_eq!(choices.map(|id| shell.is_enabled(id)), [false, false]);
    assert!(!shell.is_enabled("debug.start-without-debugging"));
}
