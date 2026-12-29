//! The behavior tests of renaming files and folders of the solution through MCP alone, against a real workbench (specs/solution-explorer/file-operations.md,
//! FILEOP-210 to FILEOP-213; ADR 0006, Rename and Move Files).

use std::{collections::BTreeSet, fs};

use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, RENAME_AND_MOVE_FILES};
use rustide_workspace::fixtures::SampleSolutionFolder;
use serde_json::{Value, json};

use crate::new_files_over_mcp::{FilesSession, node};

/// The tool that renames.
const RENAME: &str = "command_solution-explorer_rename";

/// Renames the node `below` of the project `Sample.Library` to `name` as an agent whom the user lets rename, and lets it finish.
fn rename_as_an_agent(session: &FilesSession, files: &SampleSolutionFolder, below: &str, name: &str) -> CommandOutcome {
    let arguments = CommandArguments::default().with("node", node(files, "Sample.Library", below)).with("name", name);
    let outcome = session.context.update(|app| {
        CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), BTreeSet::from([RENAME_AND_MOVE_FILES.name]), |agent_app| {
            CommandDispatcher::run(CommandId::new("solution-explorer.rename"), &arguments, agent_app)
        })
    });
    session.context.run_until_parked();
    outcome
}

/// Covers FILEOP-210 and FILEOP-211: the tool is there, and without the permission it names the permission and renames nothing.
#[test]
fn serve_mcp_when_an_agent_renames_without_the_permission_should_refuse_and_change_nothing() {
    // Arrange
    let files = SampleSolutionFolder::new(0).expect("the files can be written");
    let session = FilesSession::with_files(&files).expect("the session can be set up");

    // Act
    let (text, is_error) = session.call(RENAME, &json!({ "node": node(&files, "Sample.Library", "/Models/Customer.cs"), "name": "Client.cs" }));

    // Assert
    assert!(is_error && text.contains(RENAME_AND_MOVE_FILES.name), "{text}");
    assert!(files.path("Sample.Library/Models/Customer.cs").is_file() && !files.path("Sample.Library/Models/Client.cs").exists());
}

/// Covers FILEOP-210 and FILEOP-213: with the permission files and folders get their new names, and the agent reads how each rename ended.
#[test]
fn serve_mcp_when_an_agent_may_rename_should_rename_and_tell_how_it_ended() {
    // Arrange
    let files = SampleSolutionFolder::new(0).expect("the files can be written");
    let session = FilesSession::with_files(&files).expect("the session can be set up");

    // Act
    let outcomes = [rename_as_an_agent(&session, &files, "/Models/Customer.cs", "Client.cs"), rename_as_an_agent(&session, &files, "/Models", "Entities")];

    // Assert
    let state = session.state("state_solution-explorer_file-operations");
    let operations = state.get("operations").and_then(Value::as_array).cloned().unwrap_or_default();
    let ended: Vec<[Option<&Value>; 2]> = operations.iter().map(|operation| ["kind", "result"].map(|name| operation.get(name))).collect();
    assert!(outcomes.iter().all(|outcome| matches!(outcome, CommandOutcome::Started { .. })), "{outcomes:?}");
    assert_eq!(ended, [[Some(&json!("rename")), Some(&json!("succeeded"))]; 2], "{state}");
    assert!(files.path("Sample.Library/Entities/Client.cs").is_file() && !files.path("Sample.Library/Models").exists());
}

/// Covers FILEOP-212 with GITBASE-098: a name that leads into Git's own folder is closed to an agent also with the permission.
#[test]
fn serve_mcp_when_an_agent_names_a_folder_like_gits_should_refuse_and_change_nothing() {
    // Arrange
    let files = SampleSolutionFolder::new(0).expect("the files can be written");
    let contents = fs::read(files.path("Sample.Library/Models/Customer.cs")).expect("the file can be read");
    let session = FilesSession::with_files(&files).expect("the session can be set up");

    // Act
    let outcome = rename_as_an_agent(&session, &files, "/Models", ".git");

    // Assert
    assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.ends_with('.')), "{outcome:?}");
    assert!(!files.path("Sample.Library/.git").exists());
    assert_eq!(fs::read(files.path("Sample.Library/Models/Customer.cs")).ok(), Some(contents));
}
