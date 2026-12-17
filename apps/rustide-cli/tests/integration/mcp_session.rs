//! Integration tests for starting MCP sessions: headless in this process, and attached to a running Rustide.

use std::{
    io::{self, BufReader, Read as _},
    path::Path,
    thread,
};

use gpui::TestAppContext;
use rustide_automation::{listen_for_automation, start_automation};
use rustide_cli::{CliArguments, serve_attached_mcp, start_headless_mcp};
use rustide_workspace::fixtures::SolutionFileFixture;
use serde_json::Value;

/// The messages of a short session: initialize, then list the tools.
const SESSION: &str = concat!(
    r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}"#,
    "\n",
    r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
    "\n",
);

/// Returns the ids of the responses in `output`, in order.
fn response_ids(output: &str) -> Vec<u64> {
    output.lines().filter_map(|line| serde_json::from_str::<Value>(line).ok()?.get("id")?.as_u64()).collect()
}

#[test]
fn start_headless_mcp_when_input_ends_should_have_answered_and_quit() {
    // Arrange
    let context = TestAppContext::single();
    let mut solution_fixture = SolutionFileFixture::default();
    let solution_file = solution_fixture.create();
    let arguments = CliArguments { solution: Some(solution_file.path().to_path_buf()), allowed_folders: Vec::new(), is_attaching: false };
    let (output_reader, output_writer) = io::pipe().expect("a pipe can be created");
    let (sender, receiver) = async_channel::bounded(1);
    let reader = thread::spawn(move || {
        let mut output = String::new();
        let read = BufReader::new(output_reader).read_to_string(&mut output);
        let _sent = sender.send_blocking(read.map_or_else(|_| String::new(), |_| output));
    });

    // Act
    let started = context.update(|app| start_headless_mcp(app, arguments, BufReader::new(SESSION.as_bytes()), output_writer));
    context.executor().allow_parking();
    let output = context.foreground_executor().block_test(receiver.recv()).unwrap_or_default();
    let _joined = reader.join();

    // Assert
    assert_eq!(started, Ok(()));
    assert_eq!(response_ids(&output), [1, 2], "output: {output}");
    assert!(output.contains("state_solution-explorer_tree"), "output: {output}");
}

#[test]
fn serve_attached_mcp_when_a_rustide_listens_should_serve_it_and_otherwise_fail() {
    // Arrange
    let context = TestAppContext::single();
    let (client, answering) = context.update(start_automation);
    answering.detach();
    let endpoint = listen_for_automation(client).expect("a loopback port can be opened");
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let endpoint_file = folder.path().join("endpoint.json");
    endpoint.write(&endpoint_file).expect("the endpoint file can be written");
    let missing_file = folder.path().join("missing.json");
    let (sender, receiver) = async_channel::bounded(1);

    // Act
    let worker = thread::spawn(move || {
        let mut output = Vec::new();
        let attached = serve_attached_mcp(&CliArguments::default(), &endpoint_file, SESSION.as_bytes(), &mut output);
        let missing = serve_attached_mcp(&CliArguments::default(), Path::new(&missing_file), SESSION.as_bytes(), &mut Vec::new());
        let _sent = sender.send_blocking((attached, missing, String::from_utf8_lossy(&output).into_owned()));
    });
    context.executor().allow_parking();
    let (attached, missing, output) = context.foreground_executor().block_test(receiver.recv()).expect("the worker answers");
    let _joined = worker.join();

    // Assert
    assert_eq!(attached, Ok(()));
    assert_eq!(response_ids(&output), [1, 2], "output: {output}");
    assert!(missing.is_err());
}
