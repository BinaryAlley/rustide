//! Integration tests for the Task List as an attached agent runs and reads it (specs/task-list/task-list.md, TASKLIST-060 to TASKLIST-062; AGENTS.md rules
//! 61 and 62).

use std::fs;

use rustide_automation::{AutomationRequest, AutomationResponse, RunOutcome};
use serde_json::{Value, json};

use crate::mcp_shell::{Agent, McpShell, settings_with};

/// A file with a task in its third line and another one after the code of its fourth line.
const PARCEL: &str = "class Parcel\n{\n    // TODO: weigh the parcel\n    int weight; // HACK: the scale is off\n}\n";

/// Returns the state `state` as `agent` reads it, or null when it gets none.
fn state_as(shell: &McpShell, agent: &Agent, state: &str) -> Value {
    match shell.ask(agent, AutomationRequest::ReadState { state: state.to_owned(), start: None, count: None }) {
        Ok(AutomationResponse::State { value, .. }) => value,
        _ => Value::Null,
    }
}

/// Returns the tasks in `entries`, which is the state `task-list.entries`, each with its description, its line and its column.
fn tasks_in(entries: &Value) -> Vec<(String, Option<u64>, Option<u64>)> {
    let listed = entries.get("entries").and_then(Value::as_array).cloned().unwrap_or_default();
    let number = |task: &Value, field: &str| task.get(field).and_then(Value::as_u64);
    listed
        .iter()
        .map(|task| (task.get("description").and_then(Value::as_str).unwrap_or_default().to_owned(), number(task, "line"), number(task, "column")))
        .collect()
}

/// Covers TASKLIST-001, TASKLIST-060, TASKLIST-061 and TASKLIST-062: an attached agent shows the Task List, reads the tasks of a document, narrows and
/// searches them, goes to one of them and on to the next, all through the commands and the states that a person has. A command that does nothing yet says so
/// to the agent.
#[test]
fn run_command_when_an_agent_shows_the_task_list_should_list_search_and_go_to_the_tasks_as_a_person_does() {
    // Arrange
    let shell = McpShell::new(&settings_with(&[])).expect("the app starts");
    shell.open_solution().expect("the solution opens");
    let source = shell.home.file("Parcel.cs");
    fs::write(&source, PARCEL).expect("the file can be written");
    let path = source.to_string_lossy().into_owned();
    let agent = shell.attach().expect("an agent can attach");
    let opened = shell.run_as(&agent, "file.open-file", &[("path", &path)]);
    shell.settle();

    // Act
    let shown = shell.run_as(&agent, "view.task-list", &[]);
    shell.settle();
    let entries = state_as(&shell, &agent, "task-list.entries");
    let narrowed = shell.run_as(&agent, "task-list.set-scope", &[("scope", "open-documents")]);
    let searched = shell.run_as(&agent, "task-list.search", &[("text", "scale")]);
    shell.settle();
    let when_searched = state_as(&shell, &agent, "task-list.window");
    let cleared = shell.run_as(&agent, "task-list.clear-all-filters", &[]);
    shell.settle();
    let when_cleared = state_as(&shell, &agent, "task-list.window");
    let first_id = entries.pointer("/entries/0/id").map_or_default(Value::to_string);
    let gone_to = shell.run_as(&agent, "task-list.open-entry", &[("entry", &first_id)]);
    shell.settle();
    let after_going = state_as(&shell, &agent, "task-list.entries");
    let next = shell.run_as(&agent, "view.next-task", &[]);
    shell.settle();
    let after_next = state_as(&shell, &agent, "task-list.entries");
    let rank = shell.run_as(&agent, "task-list.show-project-rank", &[]);

    // Assert
    let is_completed = |outcome: &Option<RunOutcome>| matches!(outcome, Some(RunOutcome::Completed { .. }));
    assert!(
        [&opened, &shown, &narrowed, &searched, &cleared, &gone_to, &next].into_iter().all(is_completed),
        "{opened:?} {shown:?} {narrowed:?} {searched:?} {cleared:?} {gone_to:?} {next:?}"
    );
    assert!(matches!(rank, Some(RunOutcome::NotImplemented { .. })), "a command that does nothing yet says so: {rank:?}");
    assert_eq!(shell.state("shell.docking").get("active"), Some(&json!("task-list")), "TASKLIST-001");
    let expected = [("TODO: weigh the parcel".to_owned(), Some(3), Some(8)), ("HACK: the scale is off".to_owned(), Some(4), Some(20))];
    assert_eq!(tasks_in(&entries), expected, "TASKLIST-060: {entries}");
    assert_eq!(entries.pointer("/entries/0/file"), Some(&json!(path)));
    let filters = |window: &Value| (window.get("scope").cloned(), window.get("search").cloned(), window.get("rows").and_then(Value::as_array).map(Vec::len));
    assert_eq!(filters(&when_searched), (Some(json!("open-documents")), Some(json!("scale")), Some(1)), "TASKLIST-062: {when_searched}");
    assert_eq!(filters(&when_cleared), (Some(json!("entire-solution")), Some(json!("")), Some(2)), "TASKLIST-062: {when_cleared}");
    let selected = |state: &Value| -> Vec<bool> {
        let listed = state.get("entries").and_then(Value::as_array).cloned().unwrap_or_default();
        listed.iter().map(|task| task.get("isSelected") == Some(&json!(true))).collect()
    };
    assert_eq!((selected(&entries), selected(&after_going), selected(&after_next)), (vec![false, false], vec![true, false], vec![false, true]));
    assert_eq!(shell.state("shell.documents").get("active"), Some(&json!(path)), "the task opens for the agent as for a person");
}
