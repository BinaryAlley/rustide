//! Integration tests for what an agent reads of the files and folders that a person adds outside of its folders (specs/solution-explorer/file-operations.md,
//! FILEOP-217).

use std::fs;

use rustide_user_interface::StateRegistry;
use rustide_workspace::fixtures::SampleSolutionFolder;
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::{
    file_shell::{ADD_NEW_FOLDER, ADD_NEW_ITEM},
    reference_shell::ReferenceShell,
};

/// The name of the project outside of the agent's folders. No sentence of Rustide has this word in it.
const SECRET: &str = "Zanzibar";

/// The name of what is added. No sentence of Rustide has this word in it either.
const ITEM: &str = "Quagga";

/// The project in the folder of the solution.
const LIBRARY: &str = "Sample.Library";

/// What an agent reads when such an item could not be added.
const NOT_ADDED: &str = "The item could not be added.";

/// The state with the operations.
const OPERATIONS: &str = "solution-explorer.file-operations";

/// The state of the status bar.
const STATUS_BAR: &str = "shell.status-bar";

/// Covers FILEOP-217: a person adds a file or a folder to a project, which works, or fails because something has the name. When the project lies outside, the
/// agent reads that there was an operation and how it ended, and otherwise all of it. A person always reads the names.
#[test]
fn adding_commands_when_a_person_adds_outside_should_not_name_the_place_nor_the_item_to_an_agent() {
    for (is_outside, command, is_taken) in [true, false].into_iter().flat_map(|is_outside| {
        [(ADD_NEW_ITEM, false), (ADD_NEW_ITEM, true), (ADD_NEW_FOLDER, false), (ADD_NEW_FOLDER, true)]
            .map(|(command, is_taken)| (is_outside, command, is_taken))
    }) {
        // Arrange
        let case = format!("outside: {is_outside}, {command}, the name is taken: {is_taken}");
        let elsewhere = TempDir::new().expect("a temporary folder can be created");
        let folder = elsewhere.path().join(SECRET);
        let secret = folder.join(format!("{SECRET}.csproj"));
        let projects = |files: &SampleSolutionFolder| Ok(vec![(files.project_path(LIBRARY), Vec::new()), (secret.clone(), Vec::new())]);
        let shell = ReferenceShell::with_projects(projects).expect("the shell can be set up");
        let (node, place) =
            if is_outside { (format!("project|{}", secret.to_string_lossy()), folder) } else { (shell.files.key(LIBRARY), shell.files.files.path(LIBRARY)) };
        let name = if command == ADD_NEW_ITEM { format!("{ITEM}.cs") } else { ITEM.to_owned() };
        if is_taken {
            fs::create_dir_all(place.join(&name)).expect("the folder can be created");
        }

        // Act
        shell.run(command, &[("node", &node), ("name", &name)]);

        // Assert
        let read = |state: &str| shell.files.shell.context.read(|app| StateRegistry::read(app, state)).unwrap_or_default();
        let (operations, status) = (read(OPERATIONS), read(STATUS_BAR));
        let result = if is_taken { "failed" } else { "succeeded" };
        assert_eq!(operations.pointer("/operations/0/result"), Some(&json!(result)), "{case}: {operations}");
        assert_eq!(status.to_string().contains(ITEM), is_taken, "{case}: a person reads what failed: {status}");
        let (told, told_status) = (shell.state_for_an_agent(OPERATIONS), shell.state_for_an_agent(STATUS_BAR));
        if !is_outside {
            assert_eq!((told, told_status), (operations, status), "{case}");
            continue;
        }
        assert!(operations.to_string().contains(SECRET), "{case}: a person reads the target: {operations}");
        let failures = if is_taken { json!([{ "item": "an item outside the folders AI agents may use", "reason": NOT_ADDED }]) } else { json!([]) };
        let field = |wanted: &str| told.pointer(&format!("/operations/0/{wanted}")).cloned().unwrap_or_default();
        assert_eq!(field("target"), json!("a folder outside the folders AI agents may use"), "{case}: {told}");
        assert_eq!((field("result"), field("failures")), (json!(result), failures), "{case}: {told}");
        assert!(
            ![&told, &told_status].iter().any(|state: &&Value| state.to_string().contains(SECRET) || state.to_string().contains(ITEM)),
            "{case}: {told} {told_status}"
        );
        assert_eq!(told_status.to_string().contains(NOT_ADDED), is_taken, "{case}: {told_status}");
    }
}
