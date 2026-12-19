//! The behavior test of AGENTS.md rule 62 for Git: an agent reads the state of the solution's repository, and has it read again, through MCP alone, against a
//! real workbench and the installed Git.

use std::{path::PathBuf, sync::Arc};

use gpui::TestAppContext;
use rustide::Workbench;
use rustide_automation::start_automation;
use rustide_git::{GitService, GitServiceOptions, fixtures::TestRepository};
use rustide_platform::FolderWatch;
use rustide_workspace::HostLaunchOptions;
use serde_json::{Value, json};

use crate::workbench_over_mcp::{mcp_session, tool_call, tool_result, wait_until_loaded};

/// Waits, for as long as Git takes, until the Git service of `workbench` has read the repository and reads no more.
fn wait_until_read(context: &TestAppContext, workbench: &Workbench) {
    let (signal, notified) = async_channel::unbounded();
    let _subscription = context.update(|app| {
        app.observe(&workbench.git, move |_, _| {
            let _is_sent = signal.try_send(()).is_ok();
        })
    });
    context.executor().allow_parking();
    while context.read(|app| GitService::is_reading(workbench.git.read(app))) {
        let _is_notified = context.foreground_executor().block_test(notified.recv()).is_ok();
    }
}

/// Covers GITBASE-014, GITBASE-080, GITBASE-081, GITCHANGES-092 and LONGSTATE-040. Reading needs no permission.
#[test]
fn serve_mcp_when_an_agent_reads_the_repository_should_return_its_state_and_its_files_in_parts() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.commit_file("Shop.slnx", "<Solution />").expect("git works");
    for name in ["a.txt", "b.txt", "c.txt"] {
        repository.write(name, "new").expect("the folder is writable");
    }
    let context = TestAppContext::single();
    let host = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
    let (watch, events, _) = FolderWatch::with_reporter();
    let git = GitServiceOptions::new(Arc::new(repository.program())).with_folder_watch(watch, events);
    let workbench = context.update(|app| Workbench::create_with_git(app, host, git)).expect("the workbench is created once");
    let (client, answering) = context.update(start_automation);
    answering.detach();
    context.update(|app| workbench.solution.update(app, |service, service_context| service.open(repository.path("Shop.slnx"), service_context)));
    wait_until_loaded(&context, &workbench);
    wait_until_read(&context, &workbench);
    let start = [
        json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } } }),
        json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
    ];
    let session = |calls: &[Value]| mcp_session(&context, &client, vec![repository.folder()], &[&start[..], calls].concat());

    // Act
    let first = session(&[tool_call(2, "state_git_repository", &json!({})), tool_call(3, "state_git_changed-files", &json!({ "start": 1, "count": 1 }))]);
    repository.git(["checkout", "--quiet", "-b", "topic"]).expect("git works");
    let refreshing = session(&[tool_call(2, "command_git_refresh", &json!({}))]);
    wait_until_read(&context, &workbench);
    let second = session(&[tool_call(2, "state_git_repository", &json!({}))]);

    // Assert
    let (repository_state, is_repository_error) = tool_result(first.get(1));
    let (files_state, is_files_error) = tool_result(first.get(2));
    assert!(!is_repository_error && !is_files_error, "responses: {first:?}");
    assert_eq!(
        ["/status", "/name", "/branch"].map(|pointer| repository_state.pointer(pointer)),
        [Some(&json!("ready")), Some(&json!("Shop")), Some(&json!("main"))]
    );
    assert_eq!(files_state.pointer("/files/0/path"), Some(&json!("b.txt")), "state: {files_state}");
    assert_eq!(files_state.pointer("/files/1"), None, "state: {files_state}");
    assert_eq!(files_state.pointer("/fileCount"), Some(&json!(3)), "state: {files_state}");
    assert!(!tool_result(refreshing.get(1)).1, "response: {refreshing:?}");
    assert_eq!(tool_result(second.get(1)).0.pointer("/branch"), Some(&json!("topic")));
}
