//! Unit tests for [`PendingAdapterResponse`].

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use crate::{AdapterResponse, DebugAdapterError, PendingAdapterResponse, fixtures::FakeDebugAdapter};

#[test]
fn poll_when_the_answer_was_sent_should_return_it_and_not_cancel() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::default();
    let was_cancelled = Arc::new(AtomicBool::new(false));
    let cancel_flag = Arc::clone(&was_cancelled);
    let (pending, sender) = PendingAdapterResponse::new(5, Box::new(move || cancel_flag.store(true, Ordering::SeqCst)));
    sender.succeed(AdapterResponse::Done);

    // Act
    let answer = fake_adapter.wait_for(pending);

    // Assert
    assert_eq!(answer, Some(Ok(AdapterResponse::Done)));
    assert!(!was_cancelled.load(Ordering::SeqCst));
}

#[test]
fn poll_when_the_request_failed_should_return_the_error() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::default();
    let (pending, sender) = PendingAdapterResponse::new(5, Box::new(|| {}));
    let error = DebugAdapterError::RequestRefused { command: "launch".to_owned(), message: "no such file".to_owned() };
    sender.fail(error.clone());

    // Act
    let answer = fake_adapter.wait_for(pending);

    // Assert
    assert_eq!(answer, Some(Err(error)));
}

#[test]
fn poll_when_the_sender_is_gone_should_return_adapter_stopped() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::default();
    let (pending, sender) = PendingAdapterResponse::new(5, Box::new(|| {}));
    drop(sender);

    // Act
    let answer = fake_adapter.wait_for(pending);

    // Assert
    assert!(matches!(answer, Some(Err(DebugAdapterError::AdapterStopped { .. }))), "unexpected answer: {answer:?}");
}

#[test]
fn drop_when_no_answer_came_should_cancel_the_request() {
    // Arrange
    let was_cancelled = Arc::new(AtomicBool::new(false));
    let cancel_flag = Arc::clone(&was_cancelled);
    let (pending, sender) = PendingAdapterResponse::new(5, Box::new(move || cancel_flag.store(true, Ordering::SeqCst)));

    // Act
    drop(pending);

    // Assert
    assert!(was_cancelled.load(Ordering::SeqCst));
    sender.succeed(AdapterResponse::Done);
}

#[test]
fn sequence_when_called_should_return_the_number_the_request_was_sent_with() {
    // Arrange
    let (pending, _sender) = PendingAdapterResponse::new(5, Box::new(|| {}));

    // Act
    let sequence = pending.sequence();

    // Assert
    assert_eq!(sequence, 5);
}

#[test]
fn fmt_when_called_should_name_the_request_by_its_sequence_number() {
    // Arrange
    let (pending, sender) = PendingAdapterResponse::new(5, Box::new(|| {}));

    // Act
    let texts = (format!("{pending:?}"), format!("{sender:?}"));

    // Assert
    assert!(texts.0.contains("sequence: 5"), "unexpected text: {}", texts.0);
    assert!(texts.1.starts_with("AdapterResponseSender"), "unexpected text: {}", texts.1);
}
