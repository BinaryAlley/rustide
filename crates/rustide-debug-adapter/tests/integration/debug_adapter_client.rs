//! Integration tests for [`DebugAdapterClient`].

use std::collections::BTreeMap;

use rustide_debug_adapter::{
    AdapterRequest, AdapterResponse, DebugAdapterClient, DebugAdapterEvent, DebuggedThreadId, LaunchRequest, OutputCategory, PauseReason,
    fixtures::{FakeAdapterProcess, FakeDebugAdapter, ReceivedMessage},
};
use serde_json::json;

/// Sends `request` through `client`, answers it as a debugger that did what was asked, and returns the client's answer.
fn answered(
    fake_adapter: &FakeDebugAdapter,
    client: &DebugAdapterClient,
    process: &mut FakeAdapterProcess,
    request: AdapterRequest,
) -> Option<AdapterResponse> {
    let command = request.command();
    let pending = client.request(request);
    let (sequence, _) = process.receive_request()?;
    process.respond(sequence, command, &json!({})).ok()?;
    fake_adapter.wait_for(pending)?.ok()
}

#[test]
fn request_when_a_whole_session_is_played_should_keep_requests_answers_and_events_apart() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::default();
    let client = fake_adapter.client();
    let events = client.events();
    let thread_id = DebuggedThreadId::new(4242);
    let launch = LaunchRequest {
        program: "Shop.App.dll".to_owned(),
        arguments: Vec::new(),
        working_directory: "shop".to_owned(),
        environment: BTreeMap::new(),
        should_stop_at_entry: false,
        is_limited_to_user_code: true,
        should_step_over_properties: true,
    };
    let opening = client.request(AdapterRequest::initialize());
    let mut process = fake_adapter.next_start().expect("the client starts the debugger");
    let (opening_sequence, _) = process.receive_request().expect("the client writes the request");
    process.respond(opening_sequence, "initialize", &json!({"supportsConfigurationDoneRequest": true})).expect("the client reads");
    process.send_event("initialized", &json!({})).expect("the client reads");

    // Act
    let answers = [
        fake_adapter.wait_for(opening).and_then(Result::ok),
        answered(&fake_adapter, &client, &mut process, AdapterRequest::Launch(launch.clone())),
        answered(&fake_adapter, &client, &mut process, AdapterRequest::ConfigurationDone),
    ];
    process.send_event("output", &json!({"category": "stdout", "output": "3 items\n"})).expect("the client reads");
    process.send_event("stopped", &json!({"reason": "breakpoint", "threadId": 4242, "allThreadsStopped": true})).expect("the client reads");
    let resumed = answered(&fake_adapter, &client, &mut process, AdapterRequest::Resume { thread_id });
    process.send_event("exited", &json!({"exitCode": 0})).expect("the client reads");
    process.send_event("terminated", &json!({})).expect("the client reads");

    // Assert
    assert_eq!(answers, [Some(AdapterResponse::Done), Some(AdapterResponse::Done), Some(AdapterResponse::Done)]);
    assert_eq!(resumed, Some(AdapterResponse::Done));
    let requests: Vec<AdapterRequest> = process
        .received()
        .iter()
        .filter_map(|message| match message {
            ReceivedMessage::Request { request, .. } => Some(request.clone()),
            ReceivedMessage::Refusal { .. } => None,
        })
        .collect();
    assert_eq!(
        requests,
        [AdapterRequest::initialize(), AdapterRequest::Launch(launch), AdapterRequest::ConfigurationDone, AdapterRequest::Resume { thread_id }]
    );
    let reported: Vec<Option<DebugAdapterEvent>> = (0..5).map(|_| fake_adapter.next_event(&events)).collect();
    let paused = DebugAdapterEvent::Paused { reason: PauseReason::Breakpoint, thread_id: Some(thread_id), text: None, are_all_threads_paused: true };
    let expected = [
        DebugAdapterEvent::Initialized,
        DebugAdapterEvent::Output { category: OutputCategory::StandardOutput, text: "3 items\n".to_owned() },
        paused,
        DebugAdapterEvent::Exited { exit_code: 0 },
        DebugAdapterEvent::Terminated,
    ];
    assert_eq!(reported, expected.map(Some));
}
