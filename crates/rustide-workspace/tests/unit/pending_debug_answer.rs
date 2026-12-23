//! Unit tests for [`PendingDebugAnswer`].

use rustide_debug_adapter::{AdapterRequest, AdapterResponse, CallFrameId, DebugAdapterError, fixtures::FakeDebugAdapter};
use serde_json::json;

use crate::{
    PendingDebugAnswer,
    pause_watch::PauseWatch,
    pending_debug_answer::{AnswerPurpose, DebugAnswer},
};

#[test]
fn answer_when_the_debugger_answers_should_return_the_answer_with_what_was_asked_for() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::default();
    let client = fake_adapter.client();
    let pending = PendingDebugAnswer::new(AnswerPurpose::Pausing, client.request(AdapterRequest::Threads));
    let mut process = fake_adapter.next_start().expect("the request starts the debugger");
    let (sequence, _) = process.receive_request().expect("the client writes the request");
    process.respond(sequence, "threads", &json!({"threads": []})).expect("the client reads");

    // Act
    let answer = fake_adapter.wait_for(pending.answer());

    // Assert
    let Some(DebugAnswer { purpose, result }) = answer else { panic!("the answer comes in time") };
    assert_eq!((purpose, result), (AnswerPurpose::Pausing, Ok(AdapterResponse::Threads(Vec::new()))));
}

/// Covers DEBUGRUN-027: an answer that nobody waits for any more is cancelled at the debugger.
#[test]
fn drop_when_the_answer_has_not_come_should_cancel_the_request_at_the_debugger() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::default();
    let client = fake_adapter.client();
    let pending = PendingDebugAnswer::new(AnswerPurpose::Pausing, client.request(AdapterRequest::Threads));
    let mut process = fake_adapter.next_start().expect("the request starts the debugger");
    let (sequence, _) = process.receive_request().expect("the client writes the request");

    // Act
    drop(pending);

    // Assert
    assert_eq!(process.receive_request().map(|(_, request)| request), Some(AdapterRequest::Cancel { request_id: sequence }));
}

#[test]
fn answer_when_the_debugger_refuses_should_return_the_refusal() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::default();
    let client = fake_adapter.client();
    let pending = PendingDebugAnswer::new(AnswerPurpose::Launching, client.request(AdapterRequest::ConfigurationDone));
    let mut process = fake_adapter.next_start().expect("the request starts the debugger");
    let (sequence, _) = process.receive_request().expect("the client writes the request");
    process.refuse(sequence, "configurationDone", "no program").expect("the client reads");

    // Act
    let answer = fake_adapter.wait_for(pending.answer());

    // Assert
    let refusal = DebugAdapterError::RequestRefused { command: "configurationDone".to_owned(), message: "no program".to_owned() };
    assert_eq!(answer.map(|answered| (answered.purpose, answered.result)), Some((AnswerPurpose::Launching, Err(refusal))));
}

/// Covers DEBUGRUN-027: an answer about a pause of the program is waited for only while that pause lasts. When the pause is over first, the wait ends,
/// what comes back says that the request was cancelled, and the debugger is told so by the number of the request.
#[test]
fn answer_when_the_pause_is_over_before_the_debugger_answers_should_cancel_the_request_and_say_so() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::default();
    let client = fake_adapter.client();
    let pause = PauseWatch::new();
    let frame_id = CallFrameId::new(10);
    let purpose = AnswerPurpose::ListingScopes { pause_count: 1, frame_id };
    let pending = PendingDebugAnswer::about_pause(purpose, client.request(AdapterRequest::Scopes { frame_id }), pause.clone());
    let mut process = fake_adapter.next_start().expect("the request starts the debugger");
    let (sequence, _) = process.receive_request().expect("the client writes the request");
    pause.end();

    // Act
    let answer = fake_adapter.wait_for(pending.answer());

    // Assert
    assert_eq!(answer.map(|answered| (answered.purpose, answered.result)), Some((purpose, Err(DebugAdapterError::RequestCancelled))));
    assert_eq!(process.receive_request().map(|(_, request)| request), Some(AdapterRequest::Cancel { request_id: sequence }));
}

/// Covers DEBUGRUN-027: while the pause lasts, an answer about it is waited for and returned as any other.
#[test]
fn answer_when_the_debugger_answers_while_the_pause_lasts_should_return_the_answer() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::default();
    let client = fake_adapter.client();
    let frame_id = CallFrameId::new(10);
    let purpose = AnswerPurpose::ListingScopes { pause_count: 1, frame_id };
    let pending = PendingDebugAnswer::about_pause(purpose, client.request(AdapterRequest::Scopes { frame_id }), PauseWatch::new());
    let mut process = fake_adapter.next_start().expect("the request starts the debugger");
    let (sequence, _) = process.receive_request().expect("the client writes the request");
    process.respond(sequence, "scopes", &json!({"scopes": []})).expect("the client reads");

    // Act
    let answer = fake_adapter.wait_for(pending.answer());

    // Assert
    assert_eq!(answer.map(|answered| (answered.purpose, answered.result)), Some((purpose, Ok(AdapterResponse::Scopes(Vec::new())))));
}
