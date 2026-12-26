//! The behavior test of the restore that follows an added project, through MCP and against a real workbench (NEWPROJ-062 in specs/shell/new-project.md,
//! RESTORE-045 and RESTORE-048 in specs/packages/restore-on-open.md).

use std::fs;

use rustide_user_interface::{
    OPEN_SOLUTIONS, RUN_PROGRAMS,
    fixtures::{expect_other_threads, switch_agent_permissions_on},
};
use rustide_workspace::fixtures::SampleSolutionFolder;
use serde_json::{Value, json};

use crate::new_files_over_mcp::FilesSession;

/// Covers NEWPROJ-062: an agent adds a project, which takes Open Solutions. The packages are restored only with Run Programs. Without it the project is there
/// all the same, and the agent reads what is missing.
#[test]
fn serve_mcp_when_an_agent_adds_a_project_should_restore_only_with_run_programs() {
    for is_permitted in [false, true] {
        // Arrange
        let files = SampleSolutionFolder::new(0).expect("the files can be written");
        fs::create_dir_all(files.path("Sample.Added")).expect("the folder can be made");
        fs::write(files.path("Sample.Added/Sample.Added.csproj"), "<Project Sdk=\"Microsoft.NET.Sdk\" />\n").expect("the file can be written");
        let session = FilesSession::with_files(&files).expect("the session can be set up");
        expect_other_threads(&session.context);
        let names = [OPEN_SOLUTIONS.name, RUN_PROGRAMS.name];
        session.context.update(|app| switch_agent_permissions_on(app, if is_permitted { &names } else { &names[..1] }));
        let state = |name: &str| serde_json::from_str::<Value>(&session.call(name, &json!({})).0).unwrap_or_default();

        // Act
        let added = session.call("command_file_add-existing-project", &json!({ "path": "Sample.Added/Sample.Added.csproj" }));

        // Assert
        let additions = state("state_new-project_additions");
        assert_eq!((added.1, additions.pointer("/additions/0/result")), (false, Some(&json!("succeeded"))), "{added:?} {additions}");
        let started_by = state("state_packages_restore").get("startedBy").cloned();
        assert_eq!(started_by, Some(if is_permitted { json!("command") } else { Value::Null }), "permitted: {is_permitted}");
        let refusal = additions.pointer("/additions/0/restoreRefusal").and_then(Value::as_str).unwrap_or_default();
        assert_eq!((refusal.contains(RUN_PROGRAMS.name), refusal.is_empty()), (!is_permitted, is_permitted), "{refusal}");
        assert!(!refusal.contains(OPEN_SOLUTIONS.name), "it has that one: {refusal}");
    }
}
