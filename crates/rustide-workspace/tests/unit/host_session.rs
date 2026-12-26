//! Unit tests for talking to a started language host.

use std::{io::Cursor, path::PathBuf};

use rustide_host_protocol::{EvaluateProjectsRequest, PROTOCOL_VERSION, ProjectEvaluationOutcome, RequestId};

use crate::{SolutionLoadEvent, WorkspaceError, host_session::run_host_session};

/// Returns the request the tests send.
fn request() -> EvaluateProjectsRequest {
    EvaluateProjectsRequest {
        request_id: RequestId::new(7),
        solution_path: "/solution/Shop.slnx".to_owned(),
        project_paths: vec!["/solution/A.csproj".to_owned()],
        configuration: None,
        platform: None,
    }
}

/// Returns the line with which a host says that it is ready and speaks this build's protocol.
fn ready_line() -> String {
    format!("{{\"type\":\"hostReadyNotification\",\"body\":{{\"protocolVersion\":{PROTOCOL_VERSION}}}}}\n")
}

#[test]
fn run_host_session_when_host_reports_projects_should_forward_them_and_send_the_request() {
    // Arrange
    let ready = ready_line();
    let host_output = format!(
        "{ready}{}{}{}",
        "{\"type\":\"projectEvaluatedNotification\",\"body\":{\"requestId\":3,\"projectPath\":\"/other\",\"outcome\":{\"kind\":\"failed\",\"message\":\"x\"}}}\n",
        "{\"type\":\"projectEvaluatedNotification\",\"body\":{\"requestId\":7,\"projectPath\":\"/solution/A.csproj\",\"outcome\":{\"kind\":\"failed\",\"message\":\"broken\"}}}\n",
        "{\"type\":\"evaluateProjectsResponse\",\"body\":{\"requestId\":7,\"completion\":{\"kind\":\"completed\"}}}\n",
    );
    let mut written = Vec::new();
    let (sender, receiver) = async_channel::unbounded();

    // Act
    let result = run_host_session(Cursor::new(host_output), &mut written, request(), &sender);

    // Assert
    assert_eq!(result, Ok(()));
    assert_eq!(
        receiver.try_recv(),
        Ok(SolutionLoadEvent::ProjectEvaluated {
            project_path: PathBuf::from("/solution/A.csproj"),
            outcome: ProjectEvaluationOutcome::Failed { message: "broken".to_owned() }
        })
    );
    assert_eq!(receiver.len(), 0);
    let written = String::from_utf8(written).expect("the request is UTF-8");
    assert!(written.starts_with("{\"type\":\"evaluateProjectsRequest\"") && written.ends_with('\n'), "written: {written}");
}

#[test]
fn run_host_session_when_host_misbehaves_should_return_host_failed() {
    // Arrange
    let ready = ready_line();
    let cases = [
        ("no output", String::new()),
        ("another protocol version", "{\"type\":\"hostReadyNotification\",\"body\":{\"protocolVersion\":99}}\n".to_owned()),
        (
            "no ready notification first",
            "{\"type\":\"evaluateProjectsResponse\",\"body\":{\"requestId\":7,\"completion\":{\"kind\":\"completed\"}}}\n".to_owned(),
        ),
        ("exits after ready", ready.clone()),
        ("invalid line", format!("{ready}not json\n")),
        (
            "request failed",
            format!(
                "{ready}{{\"type\":\"evaluateProjectsResponse\",\"body\":{{\"requestId\":7,\"completion\":{{\"kind\":\"failed\",\"message\":\"no SDK\"}}}}}}\n"
            ),
        ),
    ];

    for (case, host_output) in cases {
        let (sender, _receiver) = async_channel::unbounded();

        // Act
        let result = run_host_session(Cursor::new(host_output), Vec::new(), request(), &sender);

        // Assert
        assert!(matches!(result, Err(WorkspaceError::HostFailed { .. })), "case: {case}, unexpected result: {result:?}");
    }
}

#[test]
fn run_host_session_when_request_is_cancelled_should_end_without_error() {
    // Arrange
    let ready = ready_line();
    let host_output = format!("{ready}{{\"type\":\"evaluateProjectsResponse\",\"body\":{{\"requestId\":7,\"completion\":{{\"kind\":\"cancelled\"}}}}}}\n");
    let (sender, _receiver) = async_channel::unbounded();

    // Act
    let result = run_host_session(Cursor::new(host_output), Vec::new(), request(), &sender);

    // Assert
    assert_eq!(result, Ok(()));
}

#[test]
fn run_host_session_when_nobody_listens_should_stop_at_the_first_project() {
    // Arrange
    let ready = ready_line();
    let host_output = format!(
        "{ready}{}",
        "{\"type\":\"projectEvaluatedNotification\",\"body\":{\"requestId\":7,\"projectPath\":\"/solution/A.csproj\",\"outcome\":{\"kind\":\"failed\",\"message\":\"m\"}}}\n"
    );
    let (sender, receiver) = async_channel::unbounded();
    drop(receiver);

    // Act
    let result = run_host_session(Cursor::new(host_output), Vec::new(), request(), &sender);

    // Assert
    assert_eq!(result, Ok(()));
}

#[test]
fn run_host_session_when_the_request_cannot_be_written_should_return_host_failed() {
    // Arrange
    let (sender, _receiver) = async_channel::unbounded();
    let mut full_buffer = [0_u8; 4];

    // Act
    let result = run_host_session(Cursor::new(ready_line()), Cursor::new(&mut full_buffer[..]), request(), &sender);

    // Assert
    assert!(matches!(result, Err(WorkspaceError::HostFailed { .. })), "unexpected result: {result:?}");
}
