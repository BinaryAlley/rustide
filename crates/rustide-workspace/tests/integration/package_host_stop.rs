//! Integration tests for [`LanguageHostClient::stop_host`], with a host for packages (specs/packages/nuget-window.md, NUGET-046).

use rustide_host_protocol::{ListPackageSourcesRequest, MessageToHost};
use rustide_workspace::{LanguageHostClient, PendingResponse, WorkspaceError, fixtures::FakeLanguageHost};

/// Asks the host behind `client` for the sources.
fn ask_for_sources(client: &LanguageHostClient) -> PendingResponse {
    client.request(|request_id| MessageToHost::ListPackageSourcesRequest(ListPackageSourcesRequest { request_id, folder: "C:/Shop".to_owned() }))
}

/// Covers NUGET-046: a host that hangs is ended, what was asked fails with the reason, and the next request starts a new host.
#[test]
fn stop_host_when_the_host_hangs_should_fail_what_was_asked_and_start_a_new_one_later() {
    // Arrange
    let host = FakeLanguageHost::default();
    let client = host.client();
    let asked = ask_for_sources(&client);
    let mut hanging = host.next_start().expect("a host starts");
    hanging.send_ready().expect("the client listens");
    hanging.receive_until(|message| matches!(message, MessageToHost::ListPackageSourcesRequest(_))).expect("the request arrives");

    // Act
    client.stop_host("it says nothing");

    // Assert
    assert_eq!(host.wait_for(asked), Some(Err(WorkspaceError::HostFailed { reason: "it says nothing".to_owned() })));
    let _again = ask_for_sources(&client);
    let mut fresh = host.next_start().expect("a new host starts");
    fresh.send_ready().expect("the client listens");
    assert!(fresh.receive_until(|message| matches!(message, MessageToHost::ListPackageSourcesRequest(_))).is_some());
}

/// Covers NUGET-046: without a running host nothing happens, and nothing is started.
#[test]
fn stop_host_when_none_runs_should_do_nothing() {
    // Arrange
    let host = FakeLanguageHost::default();
    let client = host.client();

    // Act
    client.stop_host("nobody needs it");

    // Assert
    assert_eq!(client.start_count(), 0);
}
