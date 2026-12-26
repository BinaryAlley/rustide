//! The behavior test of the restore that follows a new reference between projects, through MCP and against a real workbench (REFS-011 in
//! specs/solution-explorer/references.md, RESTORE-045 and RESTORE-051 in specs/packages/restore-on-open.md).

use rustide_user_interface::{
    OPEN_SOLUTIONS, RUN_PROGRAMS,
    fixtures::{expect_other_threads, switch_agent_permissions_on},
};
use rustide_workspace::fixtures::SampleSolutionFolder;
use serde_json::{Value, json};

use crate::new_files_over_mcp::{FilesSession, node};

/// Returns the state that the tool `name` reads for the agent of `session`.
fn state(session: &FilesSession, name: &str) -> Value {
    serde_json::from_str(&session.call(name, &json!({})).0).unwrap_or_default()
}

/// Returns what started the last restore, and what the last operation of `session` says about the restore after it.
fn told(session: &FilesSession) -> (Value, String, Value) {
    let started_by = state(session, "state_packages_restore").get("startedBy").cloned().unwrap_or_default();
    let operations = state(session, "state_solution-explorer_file-operations");
    let last = operations.get("operations").and_then(Value::as_array).and_then(|all| all.last()).cloned().unwrap_or_default();
    let refusal = last.get("restoreRefusal").and_then(Value::as_str).unwrap_or_default().to_owned();
    (started_by, refusal, last.get("result").cloned().unwrap_or_default())
}

/// Covers REFS-011: a person's new reference has the packages restored at once, by the command that everybody uses.
#[test]
fn add_project_reference_when_a_person_does_it_should_restore_the_packages() {
    // Arrange
    let files = SampleSolutionFolder::new(0).expect("the files can be written");
    let session = FilesSession::with_files(&files).expect("the session can be set up");
    expect_other_threads(&session.context);

    // Act
    let arguments = [("node", node(&files, "Sample.Library", "")), ("projects", "Sample.Standard".to_owned())];
    session.run_as_a_person("solution-explorer.add-project-reference", &arguments.each_ref().map(|(name, value)| (*name, value.as_str())));

    // Assert
    assert_eq!(told(&session), (json!("command"), String::new(), json!("succeeded")));
}

/// Covers RESTORE-051 and RESTORE-048: the reference of an agent is something that it has written, so the restore after it takes both permissions. Without
/// them the reference is there all the same, and the agent reads what is missing.
#[test]
fn serve_mcp_when_an_agent_adds_a_reference_should_restore_only_with_both_permissions() {
    for (given, missing) in [
        (&[][..], &[RUN_PROGRAMS.name, OPEN_SOLUTIONS.name][..]),
        (&[RUN_PROGRAMS.name][..], &[OPEN_SOLUTIONS.name][..]),
        (&[RUN_PROGRAMS.name, OPEN_SOLUTIONS.name][..], &[][..]),
    ] {
        // Arrange
        let files = SampleSolutionFolder::new(0).expect("the files can be written");
        let session = FilesSession::with_files(&files).expect("the session can be set up");
        expect_other_threads(&session.context);
        session.context.update(|app| switch_agent_permissions_on(app, given));

        // Act
        let added = session
            .call("command_solution-explorer_add-project-reference", &json!({ "node": node(&files, "Sample.Library", ""), "projects": "Sample.Standard" }));

        // Assert
        let (started_by, refusal, result) = told(&session);
        assert_eq!((added.1, result), (false, json!("succeeded")), "{given:?}: {added:?}");
        assert_eq!(started_by, if missing.is_empty() { json!("command") } else { Value::Null }, "{given:?}");
        assert_eq!(refusal.is_empty(), missing.is_empty(), "{given:?}: {refusal}");
        for name in [RUN_PROGRAMS.name, OPEN_SOLUTIONS.name] {
            assert_eq!(refusal.contains(name), missing.contains(&name), "{given:?}: {refusal}");
        }
    }
}
