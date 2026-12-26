//! Integration tests for a solution or project file that Rustide itself changes while it is open in a tab (FILEOP-094, OUTSIDE-011, OUTSIDE-013): adding a
//! project (specs/shell/new-project.md), adding a reference (specs/solution-explorer/references.md) and saving configurations (BUILDCONFIG-057).

use std::fs;

use crate::saving_shell::{SavingShell, Way};

/// The solution file.
const SOLUTION: &str = "work/Harbor.slnx";

/// The project that the solution has from the start.
const PROJECT: &str = "work/Zeta.csproj";

/// The project that is added.
const ADDED: &str = "work/Added/Added.csproj";

/// Changes a file through Rustide, and returns the end of what the file names afterwards.
type Change = fn(&SavingShell) -> &'static str;

/// Adds the project [`ADDED`], whose file is made first, to the solution, and returns the end of what it is to be named by afterwards.
fn add_project(shell: &SavingShell) -> &'static str {
    let path = shell.path(ADDED);
    let written = path.parent().map(fs::create_dir_all).transpose().and_then(|_| fs::write(&path, "<Project Sdk=\"Microsoft.NET.Sdk\" />"));
    assert!(written.is_ok(), "the project cannot be written: {written:?}");
    shell.run("file.add-existing-project", &[("path", &path.to_string_lossy())]);
    "Added.csproj"
}

/// Adds a reference to the project [`ADDED`], which is in the solution, to [`PROJECT`], and returns the end of what it is to be named by afterwards.
fn add_reference(shell: &SavingShell) -> &'static str {
    let (node, added) = (format!("project|{}", shell.path(PROJECT).to_string_lossy()), shell.path(ADDED).to_string_lossy().into_owned());
    shell.run("solution-explorer.add-project-reference", &[("node", &node), ("projects", &added)]);
    "Added.csproj"
}

/// Gives the solution and its project the configuration `Staging`, saves both files, and returns the name.
fn save_configuration(shell: &SavingShell) -> &'static str {
    shell.run("build.create-configuration", &[("name", "Staging"), ("createInProjects", "true")]);
    shell.run("file.save-all", &[]);
    "Staging"
}

/// Covers FILEOP-094, BUILDCONFIG-057, OUTSIDE-011 and OUTSIDE-013: the tab without unsaved edits shows what was written, still without any, and Undo there
/// brings the text from before back as an unsaved change. Otherwise the user goes on writing in a text that is not the one of the file.
#[test]
fn seen_when_rustide_changed_an_open_solution_or_project_file_should_follow_the_file() {
    let changes: [(&str, Change); 4] = [(SOLUTION, add_project), (PROJECT, add_reference), (SOLUTION, save_configuration), (PROJECT, save_configuration)];
    let mut wrong = Vec::new();
    for (name, change) in changes {
        // Arrange
        let shell = SavingShell::new(Way::Build).expect("the workbench opens");
        if name == PROJECT {
            add_project(&shell);
        }
        shell.open_file(name);
        let before = shell.seen(name);

        // Act
        let named = change(&shell);
        let after = shell.seen(name);
        shell.run("edit.undo", &[]);
        let undone = shell.seen(name);

        let on_disk = after.on_disk.clone().and_then(|content| String::from_utf8(content).ok()).unwrap_or_default();
        assert!(on_disk.contains(named), "case: {name}, the file was not changed: {after:?}, {}", shell.status());
        if (after.text.as_deref(), after.is_unsaved) != (Some(on_disk.as_str()), Some(false)) {
            wrong.push(format!("{name}: the tab shows another text than the file: {after:?}"));
        }
        if (undone.text.as_deref(), undone.is_unsaved) != (before.text.as_deref(), Some(true)) {
            wrong.push(format!("{name}: Undo does not bring the text from before back as an unsaved change: {undone:?}"));
        }
    }

    // Assert
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
