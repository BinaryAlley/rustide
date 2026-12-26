//! Integration tests for what an agent reads of the files and folders that a person adds outside of its folders (specs/solution-explorer/file-operations.md,
//! FILEOP-217).

use std::fs;

use rustide_user_interface::StateRegistry;
use rustide_workspace::fixtures::SampleSolutionFolder;
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::{
    file_shell::{ADD_NEW_FOLDER, ADD_NEW_ITEM, CONFIRM_NEW_ITEM, SET_NEW_ITEM_NAME},
    reference_shell::{ADD_PROJECT_REFERENCE, REMOVE, ReferenceShell, TOGGLE_REFERENCE, failed_message},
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

/// Sets up the shell with [`LIBRARY`] and the project [`SECRET`] in `elsewhere`, and returns it with the key of the node of the latter.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn shell_with_secret(elsewhere: &TempDir) -> Result<(ReferenceShell, String), String> {
    let secret = elsewhere.path().join(SECRET).join(format!("{SECRET}.csproj"));
    let projects = |files: &SampleSolutionFolder| Ok(vec![(files.project_path(LIBRARY), Vec::new()), (secret.clone(), Vec::new())]);
    Ok((ReferenceShell::with_projects(projects)?, format!("project|{}", secret.to_string_lossy())))
}

/// Covers FILEOP-217 with FILEOP-214: while a person has the dialog open for a folder outside, an agent reads that it is open and whether Add is enabled, but
/// neither the folder nor what is typed nor what is wrong with it, and pressing Add tells it nothing either. For a folder of its own it reads all of it.
#[test]
fn new_item_dialog_when_a_person_has_it_open_for_a_place_outside_should_not_tell_an_agent_what_it_is_about() {
    for is_outside in [true, false] {
        // Arrange
        let elsewhere = TempDir::new().expect("a temporary folder can be created");
        let (shell, secret) = shell_with_secret(&elsewhere).expect("the shell can be set up");
        let node = if is_outside { secret } else { shell.files.key(LIBRARY) };
        shell.run(ADD_NEW_ITEM, &[("node", &node)]);
        shell.run(SET_NEW_ITEM_NAME, &[("name", &format!("{ITEM}.cs, {ITEM}.cs"))]);

        // Act
        let told = shell.state_for_an_agent("solution-explorer.new-item");
        let confirmed = shell.run_as_an_agent(CONFIRM_NEW_ITEM, &[]);

        // Assert
        let dialog = shell.files.dialog();
        let message = dialog.get("message").and_then(Value::as_str).unwrap_or_default();
        assert!(message.contains(ITEM), "outside: {is_outside}: a person reads what is wrong: {dialog}");
        if !is_outside {
            assert_eq!(told, dialog);
            continue;
        }
        assert_eq!(told.get("isAddEnabled"), Some(&json!(false)), "{told}");
        assert_eq!(told.get("folder"), Some(&json!("a folder outside the folders AI agents may use")), "{told}");
        assert!(![SECRET, ITEM].iter().any(|word| told.to_string().contains(word)), "{told}");
        assert!(!failed_message(&confirmed).is_empty() && !failed_message(&confirmed).contains(ITEM), "{confirmed:?}");
    }
}

/// Covers FILEOP-217 and REFS-056 for a command of a person that is refused at once, before an operation begins: the status bar says why, which names an item
/// or a project outside, and an agent reads the sentence without names there. When everything lies in its folders, it reads what the person reads.
#[test]
fn status_bar_when_a_command_of_a_person_outside_is_refused_at_once_should_not_name_anything_to_an_agent() {
    for (is_outside, command) in [true, false].into_iter().flat_map(|is_outside| [(is_outside, ADD_NEW_ITEM), (is_outside, ADD_PROJECT_REFERENCE)]) {
        // Arrange
        let elsewhere = TempDir::new().expect("a temporary folder can be created");
        let (shell, secret) = shell_with_secret(&elsewhere).expect("the shell can be set up");
        let (node, project) = if is_outside { (secret, SECRET) } else { (shell.files.key(LIBRARY), LIBRARY) };
        // An item that is named twice, and a project that would reference itself.
        let twice = format!("{ITEM}.cs, {ITEM}.cs");
        let (argument, instead) =
            if command == ADD_NEW_ITEM { (("name", twice.as_str()), NOT_ADDED) } else { (("projects", project), "The references could not be changed.") };

        // Act
        let outcome = shell.run(command, &[("node", &node), argument]);

        // Assert
        let case = format!("outside: {is_outside}, {command}");
        let status = shell.files.shell.context.read(|app| StateRegistry::read(app, STATUS_BAR)).unwrap_or_default().to_string();
        let told = shell.state_for_an_agent(STATUS_BAR).to_string();
        let message = failed_message(&outcome);
        assert!(message.contains(ITEM) || message.contains(project), "{case}: a person is told what was wrong: {outcome:?}");
        assert!(status.contains(ITEM) || status.contains(project), "{case}: a person reads it in the status bar: {status}");
        if is_outside {
            assert!(![SECRET, ITEM].iter().any(|word| told.contains(word)), "{case}: {told}");
            assert!(told.contains(instead), "{case}: {told}");
        } else {
            assert_eq!(told, status, "{case}");
        }
    }
}

/// Covers FILEOP-217 and REFS-056 for the other commands that are refused at once: a folder that the project leaves out, a node that cannot be removed, and a
/// project in the dialog for references that would close a circle. A person reads the name in the status bar, and an agent the sentence without names.
#[test]
fn status_bar_when_another_command_of_a_person_outside_is_refused_at_once_should_not_name_anything_to_an_agent() {
    const NOT_CHANGED: &str = "The references could not be changed.";
    for (command, instead) in [(ADD_NEW_FOLDER, NOT_ADDED), (REMOVE, NOT_CHANGED), (TOGGLE_REFERENCE, NOT_CHANGED)] {
        // Arrange
        let elsewhere = TempDir::new().expect("a temporary folder can be created");
        let secret = elsewhere.path().join(SECRET).join(format!("{SECRET}.csproj"));
        let projects = |files: &SampleSolutionFolder| {
            let library = files.project_path(LIBRARY);
            Ok(vec![(library.clone(), Vec::new()), (secret.clone(), vec![library])])
        };
        let shell = ReferenceShell::with_projects(projects).expect("the shell can be set up");
        let path = secret.to_string_lossy().into_owned();
        let node = format!("project|{path}");
        let arguments = match command {
            ADD_NEW_FOLDER => vec![("node", node.as_str()), ("name", "obj")],
            REMOVE => vec![("node", node.as_str())],
            _ => vec![("project", path.as_str())],
        };
        if command == TOGGLE_REFERENCE {
            shell.open(LIBRARY);
        }

        // Act
        let outcome = shell.run(command, &arguments);

        // Assert
        let status = shell.files.shell.context.read(|app| StateRegistry::read(app, STATUS_BAR)).unwrap_or_default().to_string();
        let told = shell.state_for_an_agent(STATUS_BAR).to_string();
        assert!(failed_message(&outcome).contains(SECRET) && status.contains(SECRET), "{command}: a person reads the name: {outcome:?} {status}");
        assert!(told.contains(instead) && !told.contains(SECRET), "{command}: {told}");
    }
}
