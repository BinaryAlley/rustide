//! Behavior tests for the words in which each reader is told that files could not be saved before a build (specs/shell/file-commands.md, FILECMD-053;
//! specs/build/building.md, BUILD-024; specs/options/mcp-page.md, MCPOPTIONS-054).

use std::path::PathBuf;

use gpui::App;
use rustide_commands::{AgentConnectionId, CommandArguments, CommandId, CommandOrigin};
use rustide_user_interface::{
    ClosedFolder, ClosedFolders, CommandDispatcher, RUN_PROGRAMS, StateRegistry,
    fixtures::{switch_agent_permissions_on, switch_mcp},
};
use serde_json::{Value, json};

use crate::build_shell::{BUILD_SOLUTION, BuildShell};

/// The agent that builds.
const AGENT: CommandOrigin = CommandOrigin::Agent(Some(AgentConnectionId::new(1)));

/// An agent of another connection.
const OTHER_AGENT: CommandOrigin = CommandOrigin::Agent(Some(AgentConnectionId::new(2)));

/// Returns why the last build did not start, as `origin` reads it.
fn reason_for(shell: &BuildShell, origin: CommandOrigin) -> String {
    let builds: Value =
        shell.context.update(|app| CommandDispatcher::run_for(app, origin, |reader: &mut App| StateRegistry::read(reader, "build.status")).unwrap_or_default());
    builds.pointer("/current/reason").and_then(Value::as_str).unwrap_or_default().to_owned()
}

/// Covers FILECMD-053: an agent reads the names and the reasons of the files in its folders, and then whether one more or several could not be saved.
#[test]
fn build_solution_when_files_inside_and_outside_cannot_be_saved_should_say_to_an_agent_that_there_are_others() {
    for (outside_names, expected_end) in
        [(vec!["Zanzibar.cs"], "Another file could not be saved."), (vec!["Zanzibar.cs", "Quay.cs"], "Other files could not be saved.")]
    {
        // Arrange
        let shell = BuildShell::new().expect("the shell can be set up");
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        shell.context.update(|app| switch_mcp(app, true));
        let outside = outside_names.iter().map(|name| folder.path().join(name));
        let paths: Vec<PathBuf> = outside.chain([shell.path_of("Customer.cs")]).collect();
        let saves: Vec<_> = paths.iter().map(|path| shell.open_changed_document(&path.to_string_lossy()).1).collect();

        // Act
        shell.run(BUILD_SOLUTION);
        for saved in &saves {
            saved.try_send(Err("the disk is full".to_owned())).expect("the document waits");
        }

        // Assert
        assert_eq!(shell.wait_for_end(), "notStarted");
        let told = reason_for(&shell, AGENT);
        assert!(told.contains("Customer.cs could not be saved: the disk is full"), "{told}");
        assert!(told.ends_with(expected_end), "{told}");
        let of_the_person = reason_for(&shell, CommandOrigin::User);
        assert!(outside_names.iter().all(|name| of_the_person.contains(name)) && !of_the_person.contains(expected_end), "{of_the_person}");
    }
}

/// Covers BUILD-024 and FILECMD-053: the build of an agent does not start because of a file outside its folders. Neither that agent nor another one reads its
/// name, and the person does.
#[test]
fn build_solution_when_an_agent_builds_and_a_file_outside_is_unsaved_should_name_it_to_the_person_only() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    shell.context.update(|app| {
        switch_mcp(app, true);
        switch_agent_permissions_on(app, &[RUN_PROGRAMS.name]);
    });
    let (_path, _saved) = shell.open_changed_document(&folder.path().join("Zanzibar.cs").to_string_lossy());

    // Act
    let build = |app: &mut App| CommandDispatcher::run(CommandId::new(BUILD_SOLUTION), &CommandArguments::default(), app);
    let outcome = shell.context.update(|app| CommandDispatcher::run_for(app, AGENT, build));

    // Assert
    assert_eq!(shell.wait_for_end(), "notStarted", "{outcome:?}");
    assert!(reason_for(&shell, CommandOrigin::User).contains("Zanzibar.cs"), "{}", reason_for(&shell, CommandOrigin::User));
    assert_eq!([AGENT, OTHER_AGENT].map(|origin| reason_for(&shell, origin)), ["A file could not be saved."; 2].map(str::to_owned));
}

/// Covers FILECMD-053 with MCPOPTIONS-054: a file in a folder that is closed to agents counts as outside, also in the solution's folder, and also when the
/// folder was closed after the build.
#[test]
fn build_solution_when_the_file_is_in_a_closed_folder_should_not_name_it_to_an_agent() {
    for is_closed_before in [true, false] {
        // Arrange
        let shell = BuildShell::new().expect("the shell can be set up");
        shell.context.update(|app| switch_mcp(app, true));
        let closed = shell.path_of("Keys");
        let close = || shell.context.update(|app| ClosedFolders::close(app, ClosedFolder::new(closed.clone(), "This did not run. The keys are closed.")));
        if is_closed_before {
            close();
        }
        let (_path, saved) = shell.open_changed_document(&closed.join("Zanzibar.cs").to_string_lossy());

        // Act
        shell.run(BUILD_SOLUTION);
        saved.try_send(Err("the disk is full".to_owned())).expect("the document waits");
        let ending = shell.wait_for_end();
        if !is_closed_before {
            close();
        }

        // Assert
        assert_eq!(json!(ending), json!("notStarted"), "closed before: {is_closed_before}");
        assert!(reason_for(&shell, CommandOrigin::User).contains("Zanzibar.cs"), "closed before: {is_closed_before}");
        assert_eq!(reason_for(&shell, AGENT), "A file could not be saved.", "closed before: {is_closed_before}");
    }
}
