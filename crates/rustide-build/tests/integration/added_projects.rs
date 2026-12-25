//! Behavior tests for what the configurations and the startup item make of a project that is added to the open solution (NEWPROJ-050, NEWPROJ-067).

use std::{
    fs,
    path::{Path, PathBuf},
};

use gpui::{App, Entity};
use rustide_commands::CommandArguments;
use rustide_user_interface::SolutionService;
use rustide_workspace::SolutionFile;
use serde_json::{Value, json};

use crate::{
    build_shell::BuildShell,
    config_shell::{ConfigShell, PROJECT, SOLUTION},
    startup_item::{SOLUTION as STARTUP_SOLUTION, path_text, projects},
};

/// A project file with a configuration and a platform that the others do not have.
const ADDED_PROJECT: &str = "<Project Sdk=\"Microsoft.NET.Sdk\">\n  <PropertyGroup>\n    <Configurations>Debug;Special</Configurations>\n    <Platforms>AnyCPU;ARM64</Platforms>\n  </PropertyGroup>\n</Project>\n";

/// Takes the solution file at `path` with the text `text` into `solution`, as the feature that adds projects does.
fn take_solution(app: &mut App, solution: &Entity<SolutionService>, path: &Path, text: &str) {
    if let Ok(changed) = SolutionFile::parse(path, text) {
        solution.update(app, |service, context| service.take_changed_solution(changed, context));
    }
}

/// Returns the row of the project `name` in the Configuration Manager's state.
fn row(shell: &ConfigShell, name: &str) -> Value {
    let state = shell.state("build.configuration-manager");
    let rows = state.get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
    rows.into_iter().find(|row| row.get("name") == Some(&json!(name))).unwrap_or_default()
}

/// Covers NEWPROJ-067: a project that is added has its row with its own configurations, and what was changed for another one and is not saved stays so.
#[test]
fn follow_solution_when_a_project_was_added_should_have_its_configurations_and_keep_unsaved_changes() {
    // Arrange
    let shell = ConfigShell::new(SOLUTION, &[("App/App.csproj", PROJECT), ("Lib/Lib.csproj", PROJECT)], None);
    let app_path = shell.path_of("App/App.csproj").to_string_lossy().into_owned();
    let arguments = [("project", app_path.as_str()), ("configuration", "Release"), ("platform", "x64"), ("build", "false")];
    shell.run_with("build.set-project-context", &arguments.iter().fold(CommandArguments::default(), |all, (name, value)| all.with(*name, *value)));
    let changed_row = row(&shell, "App");
    let added = shell.path_of("Added/Added.csproj");
    fs::create_dir_all(added.parent().unwrap_or(&added)).expect("the folder can be made");
    fs::write(&added, ADDED_PROJECT).expect("the project file can be written");
    let text = SOLUTION.replace("</Solution>", "  <Project Path=\"Added/Added.csproj\" />\n</Solution>");
    let path = shell.path_of("Shop.slnx");

    // Act
    shell.context.update(|app| take_solution(app, &shell.solution, &path, &text));
    let is_there = shell.wait_until(|waiting| row(waiting, "Added") != Value::Null);

    // Assert
    assert!(is_there, "{}", shell.state("build.configuration-manager"));
    let added_row = row(&shell, "Added");
    assert_eq!((&added_row["configurations"], &added_row["platforms"]), (&json!(["Debug", "Special"]), &json!(["AnyCPU", "ARM64"])));
    assert_eq!((&changed_row["configuration"], &changed_row["isBuilt"]), (&json!("Release"), &json!(false)));
    assert_eq!(row(&shell, "App"), changed_row);
    assert_eq!(shell.state("build.configuration-manager")["rowCount"], json!(3));
}

/// Covers NEWPROJ-050: the startup project stays, also when it was never chosen and another one comes before it in the solution file now.
#[test]
fn follow_solution_when_a_project_was_added_should_keep_the_startup_project() {
    // Arrange
    let shell = BuildShell::with_programs(STARTUP_SOLUTION, &projects(), |options| options).expect("the shell can be set up");
    let before = shell.state("debug.startup-items").get("startupProject").cloned();
    let text = "<Solution>\n  <Project Path=\"Alpha/Alpha.csproj\" />\n  <Project Path=\"Zeta/Zeta.csproj\" />\n  <Project Path=\"Lib/Lib.csproj\" />\n  <Project Path=\"Added/Added.csproj\" />\n</Solution>\n";
    let path: PathBuf = shell.path_of("Shop.slnx");

    // Act
    shell.context.update(|app| take_solution(app, &shell.solution, &path, text));
    shell.context.run_until_parked();

    // Assert
    assert_eq!(before, Some(path_text(&shell, "Zeta/Zeta.csproj")));
    assert_eq!(shell.state("debug.startup-items").get("startupProject").cloned(), before);
}
