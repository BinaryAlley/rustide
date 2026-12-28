//! Unit tests for [`CSharpExpressionReader`].

use std::path::{Path, PathBuf};

use rustide_host_protocol::{
    CancelRequestNotification, ExpressionConstruct, ExpressionSymbol, MessageFromHost, MessageToHost, ReadExpressionOutcome, ReadExpressionResponse,
};
use rustide_language::LanguageServiceError;
use rustide_text::TextBuffer;
use rustide_user_interface::{ExpressionReader as _, ExpressionToRead};
use rustide_workspace::fixtures::FakeLanguageHost;

use super::CSharpExpressionReader;

/// Returns a question for `Cart.cs`.
fn question() -> ExpressionToRead {
    let (path, expression) = (PathBuf::from("Cart.cs"), "depth".to_owned());
    ExpressionToRead { path, version: Some(3), line: 4, column: 8, expression, value: Some("5".to_owned()) }
}

/// Covers EXPREAD-010: the host gets everything of the question, and its answer comes back as it is.
#[test]
fn read_when_the_host_answers_should_ask_for_everything_and_return_the_answer() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let reader = CSharpExpressionReader::new(fake_host.client());
    let not_evaluable = ReadExpressionOutcome::NotEvaluable {
        symbol: ExpressionSymbol::Variable,
        type_name: Some("int".to_owned()),
        has_effects: false,
        can_be_set: true,
        construct: ExpressionConstruct::Other,
    };

    // Act
    let pending = reader.read(question());
    let mut host = fake_host.next_start().expect("a request starts a host");
    host.send_ready().expect("the client listens");
    let received = host.receive_until(|message| matches!(message, MessageToHost::ReadExpressionRequest(_)));
    let Some(MessageToHost::ReadExpressionRequest(request)) = received else { panic!("{received:?}") };
    let response = ReadExpressionResponse { request_id: request.request_id, outcome: not_evaluable.clone() };
    host.send(&MessageFromHost::ReadExpressionResponse(response)).expect("the client listens");
    let answered = fake_host.wait_for(pending);

    // Assert
    assert_eq!((request.path.as_str(), request.version, request.line, request.column), ("Cart.cs", Some(3), 4, 8));
    assert_eq!((request.expression.as_str(), request.value.as_deref()), ("depth", Some("5")));
    assert_eq!(answered, Some(Ok(not_evaluable)));
}

/// Covers EXPREAD-004 and EXPREAD-026: an answer that nobody waits for is cancelled at the host, and a host that stops is told as such.
#[test]
fn read_when_it_is_dropped_or_the_host_stops_should_cancel_or_fail() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let reader = CSharpExpressionReader::new(fake_host.client());
    let dropped = reader.read(question());
    let mut host = fake_host.next_start().expect("a request starts a host");
    host.send_ready().expect("the client listens");
    let received = host.receive_until(|message| matches!(message, MessageToHost::ReadExpressionRequest(_)));
    let Some(MessageToHost::ReadExpressionRequest(request)) = received else { panic!("{received:?}") };

    // Act
    drop(dropped);
    let is_cancel = |message: &MessageToHost| matches!(message, MessageToHost::CancelRequestNotification(CancelRequestNotification { request_id }) if *request_id == request.request_id);
    let is_cancelled = host.receive_until(is_cancel).is_some();
    let pending = reader.read(question());
    host.receive_until(|message| matches!(message, MessageToHost::ReadExpressionRequest(_)));
    host.exit();
    let answered = fake_host.wait_for(pending);

    // Assert
    assert!(is_cancelled);
    assert!(matches!(answered, Some(Err(LanguageServiceError::Unavailable { .. }))), "{answered:?}");
}

/// Covers EXPREAD-001 and EXPREAD-010: it reads C# files only, and names the version that the host has of an open one.
#[test]
fn document_version_when_a_file_is_opened_changed_and_closed_should_be_that_of_the_host() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    let reader = CSharpExpressionReader::new(client.clone());
    let path = Path::new("Cart.cs");
    let mut buffer = TextBuffer::new("class Cart;");
    let first = buffer.snapshot();

    // Act
    let before = reader.document_version(path);
    client.open_document(path, &first);
    let opened = reader.document_version(path);
    let second = buffer.apply(&[]).expect("no edit is valid");
    client.change_document(path, &second, Vec::new());
    let changed = reader.document_version(path);
    client.close_document(path);
    let closed = reader.document_version(path);

    // Assert
    assert_eq!([before, opened, changed, closed], [None, Some(first.version().get()), Some(second.version().get()), None]);
    assert_eq!([path, Path::new("Cart.CSX"), Path::new("Cart.fs")].map(|file| reader.can_read(file)), [true, true, false]);
}
