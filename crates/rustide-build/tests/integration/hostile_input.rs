//! Hostile-input tests: nothing the build process sends breaks the frontend or looks like success (AGENTS.md rules 26 and 30).

use rustide_host_protocol::{BuildOutcome, BuildSeverity, HostReadyNotification, MessageFromHost, PROTOCOL_VERSION, ProjectBuildOutcome, RequestId};
use serde_json::json;

use crate::build_shell::{BUILD_SOLUTION, BuildShell, plain, report};

#[test]
fn build_when_the_process_sends_no_message_should_fail_and_let_the_next_one_start() {
    // Arrange
    let lines: [(&str, &[u8]); 5] = [
        ("text", b"Unhandled exception.\n"),
        ("an empty line", b"\n"),
        ("bytes that are not UTF-8", b"\xff\xfe\n"),
        ("half a message", b"{\"type\":\"buildSolutionResponse\",\"body\":{\n"),
        ("a message this version does not have", b"{\"type\":\"buildPausedNotification\",\"body\":{}}\n"),
    ];
    let shell = BuildShell::new().expect("the shell can be set up");

    for (case, line) in lines {
        let mut build = shell.start_build().expect("the build starts");
        build.send_started(1).expect("the engine reads");

        // Act
        build.process.send_bytes(line).expect("the engine reads");

        // Assert
        assert_eq!(shell.wait_for_end(), "failed", "case: {case}");
        assert_eq!(shell.entries().len(), 1, "case: {case}");
        assert!(build.process.wait_until_closed(), "case: {case}: the process was not ended");
    }
}

#[test]
fn build_when_the_process_speaks_another_version_should_fail() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");
    shell.run(BUILD_SOLUTION);
    let mut process = shell.host.next_start().expect("a host is started");

    // Act
    let ready = HostReadyNotification { protocol_version: PROTOCOL_VERSION + 1 };
    process.send(&MessageFromHost::HostReadyNotification(ready)).expect("the engine reads");

    // Assert
    assert_eq!(shell.wait_for_end(), "failed");
    assert_eq!(shell.entries().len(), 1);
}

/// Messages about projects the host never named, named twice or ended twice change nothing else, and what they say is not lost.
#[test]
fn build_when_messages_contradict_each_other_should_go_on_to_its_result() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");
    let mut build = shell.start_build().expect("the build starts");

    // Act
    build.send_project_finished(9, "Never.Started", ProjectBuildOutcome::Succeeded).expect("the engine reads");
    build.send_started(1).expect("the engine reads");
    build.send_started(0).expect("the engine reads");
    for _ in 0..2 {
        build.send_project_started(1, "Shop.Core").expect("the engine reads");
        build.send_project_finished(1, "Shop.Core", ProjectBuildOutcome::Failed).expect("the engine reads");
    }
    let unknown = vec![report(Some(u32::MAX), BuildSeverity::Error, "of an unknown project", None), plain(Some(0), "of project 0")];
    build.send_outputs(u64::MAX, unknown).expect("the engine reads");
    build.send_response_to(RequestId::new(999), BuildOutcome::Succeeded, [1; 4]).expect("the engine reads");
    build.send_response(BuildOutcome::Failed, [u32::MAX; 4]).expect("the engine reads");

    // Assert
    assert_eq!(shell.wait_for_end(), "failed");
    assert_eq!(shell.current()["failedCount"], json!(u32::MAX));
    assert!(shell.lines().contains(&"0>of project 0".to_owned()), "unexpected lines: {:?}", shell.lines());
    let descriptions: Vec<_> = shell.entries().iter().map(|entry| entry[1].clone()).collect();
    assert_eq!(descriptions, [json!("of an unknown project")]);
}

#[test]
fn build_when_texts_are_strange_should_show_them_and_end() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");
    let mut build = shell.start_build().expect("the build starts");
    let long = "x".repeat(5_000_000);
    let texts = ["", "\r\n\r\n", "\u{0}\u{7}\u{8}", "\u{202e}right to left", "\u{1b}[31m", long.as_str()];

    // Act
    for text in texts {
        build.send_outputs(0, vec![plain(None, text), report(None, BuildSeverity::Error, text, Some(text))]).expect("the engine reads");
    }
    build.send_response(BuildOutcome::Failed, [0, 1, 0, 0]).expect("the engine reads");

    // Assert
    assert_eq!(shell.wait_for_end(), "failed");
    assert_eq!(shell.entries().len(), texts.len());
    assert!(shell.lines().iter().all(|line| line.chars().count() <= 10_000), "a line was not cut");
}

/// Covers BUILDBASE-026: a process that goes on after its response does not stay behind, and what it says then changes nothing.
#[test]
fn build_when_the_process_stays_after_its_response_should_end_it() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");
    let mut build = shell.start_build().expect("the build starts");

    // Act
    build.send_response(BuildOutcome::Succeeded, [1, 0, 0, 0]).expect("the engine reads");
    // The engine may have stopped reading already, which is fine.
    drop(build.send_response(BuildOutcome::Failed, [0, 1, 0, 0]));

    // Assert
    assert_eq!(shell.wait_for_end(), "succeeded");
    assert!(build.process.wait_until_closed(), "the process was not ended");
    assert_eq!(shell.current()["state"], json!("succeeded"));
}
