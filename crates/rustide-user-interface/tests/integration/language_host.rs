//! Integration tests for [`LanguageHost`].

use std::env;

use gpui::TestAppContext;
use rustide_host_protocol::MessageToHost;
use rustide_user_interface::{LanguageHost, LanguageHostStops, StatusMessage, fixtures::expect_other_threads};
use rustide_workspace::fixtures::{FakeLanguageHost, persons_clearance};

#[test]
fn client_when_no_host_was_set_should_return_none() {
    // Arrange
    let context = TestAppContext::single();

    // Act
    let client = context.read(LanguageHost::client);

    // Assert
    assert!(client.is_none());
}

#[test]
fn client_when_a_host_was_set_should_return_a_client_that_talks_to_that_host() {
    // Arrange
    let context = TestAppContext::single();
    let fake_host = FakeLanguageHost::default();
    expect_other_threads(&context);
    context.update(|app| LanguageHost::set(app, fake_host.client()));
    let solution_path = env::temp_dir().join("Sample.slnx");

    // Act
    let returned = context.read(LanguageHost::client);

    // Assert
    let _pending = returned.expect("a host was set").open_workspace(&solution_path, persons_clearance());
    let mut host = fake_host.next_start().expect("the returned client starts the host that was set");
    host.send_ready().expect("the client reads the host's messages");
    let message = host.receive();
    assert!(
        matches!(&message, Some(MessageToHost::OpenWorkspaceRequest(request)) if request.solution_path == solution_path.to_string_lossy()),
        "received: {message:?}"
    );
}

#[test]
fn set_when_the_host_stops_should_say_so_in_the_status_bar() {
    // Arrange
    let context = TestAppContext::single();
    let fake_host = FakeLanguageHost::default();
    expect_other_threads(&context);
    context.update(|app| LanguageHost::set(app, fake_host.client()));
    let client = context.read(LanguageHost::client).expect("a host was set");
    let pending = client.open_workspace(&env::temp_dir().join("Sample.slnx"), persons_clearance());
    let host = fake_host.next_start().expect("the request starts a host");

    // Act
    host.exit();
    let answer = fake_host.wait_for(pending).expect("the stop fails the pending request");
    context.run_until_parked();

    // Assert
    assert!(answer.is_err(), "the host stopped before answering: {answer:?}");
    let text = context.read(StatusMessage::text);
    assert!(text.contains("language host stopped"), "status: {text}");
    assert_eq!(context.read(LanguageHostStops::count), 1, "QUICKACT-026: whoever observes the stops is told");
}
