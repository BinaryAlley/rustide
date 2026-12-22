//! Unit tests for [`PendingDebugAnswer`].

use rustide_debug_adapter::{AdapterRequest, AdapterResponse, DebugAdapterError, fixtures::FakeDebugAdapter};
use serde_json::json;

use crate::{
    PendingDebugAnswer,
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
