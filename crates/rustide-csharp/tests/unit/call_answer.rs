//! Unit tests for [`call_information`] and the request that it answers.

use std::{
    env,
    task::{Context, Waker},
};

use rustide_host_protocol::{
    CancelRequestNotification, DescribedCall, DescribedOverload, DescribedParameter, DescriptionPart as ProtocolDescriptionPart, MessageFromHost,
    MessageToHost, ParameterInfoOutcome, ParameterInfoResponse, Utf16Offset,
};
use rustide_language::{CallInformation, CallOverload, CallParameter, DescriptionPart, LanguageService, LanguageServiceError};
use rustide_syntax::Classification;
use rustide_text::{ByteOffset, TextSnapshot, TextVersion};
use rustide_workspace::fixtures::FakeLanguageHost;

use super::call_information;
use crate::CSharpLanguageService;

/// Returns a call from `start` to the bracket at `open` with one overload.
fn described_call(start: u32, open: u32) -> DescribedCall {
    let part = |text: &str, classification: Option<&str>| ProtocolDescriptionPart { text: text.to_owned(), classification: classification.map(str::to_owned) };
    DescribedCall {
        start: Utf16Offset::new(start),
        open: Utf16Offset::new(open),
        is_attribute: true,
        called: Some(0),
        overloads: vec![DescribedOverload {
            before_parameters: vec![part("Add", Some("keyword")), part("(", Some("no such color"))],
            parameters: vec![DescribedParameter {
                name: "name".to_owned(),
                parts: vec![part("string name", None)],
                takes_rest: true,
                documentation: vec![part("What.", None)],
            }],
            after_parameters: vec![part(")", None)],
            documentation: vec![part("Adds.", None)],
        }],
    }
}

/// Returns what [`described_call`] is for the editor, from `start` to `open` in bytes.
fn call(start: usize, open: usize) -> CallInformation {
    let part =
        |text: &str, classification: Option<&'static str>| DescriptionPart { text: text.to_owned(), classification: classification.map(Classification::new) };
    CallInformation {
        start: ByteOffset::new(start),
        open: ByteOffset::new(open),
        is_attribute: true,
        called: Some(0),
        overloads: vec![CallOverload {
            before_parameters: vec![part("Add", Some("keyword")), part("(", None)],
            parameters: vec![CallParameter {
                name: "name".to_owned(),
                parts: vec![part("string name", None)],
                takes_rest: true,
                documentation: vec![part("What.", None)],
            }],
            after_parameters: vec![part(")", None)],
            documentation: vec![part("Adds.", None)],
        }],
    }
}

/// Covers PARAMINFO-012 and PARAMINFO-014: the caret goes out in UTF-16 with the version and the typed character, and the answer comes back in bytes.
#[test]
fn describe_call_when_host_answers_should_ask_in_utf16_and_return_the_matching_result() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let service = CSharpLanguageService::new(fake_host.client());
    let path = env::temp_dir().join("Shelf.cs");
    let snapshot = TextSnapshot::new("/*é*/ Add(", TextVersion::new(4));
    let mut document = service.open_document(&path, &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let cases = [
        ("a call", Some('('), ParameterInfoOutcome::Described { call: Some(described_call(6, 9)) }, Ok(Some(call(7, 10)))),
        ("no call", None, ParameterInfoOutcome::Described { call: None }, Ok(None)),
        ("cancelled", None, ParameterInfoOutcome::Cancelled, Err(LanguageServiceError::Outdated)),
        (
            "failed",
            None,
            ParameterInfoOutcome::Failed { message: "no compilation".to_owned() },
            Err(LanguageServiceError::Failed { message: "no compilation".to_owned() }),
        ),
    ];

    for (case, typed, outcome, expected) in cases {
        let mut describing = document.describe_call(&snapshot, ByteOffset::new(11), typed);
        assert!(describing.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
        let Some(MessageToHost::ParameterInfoRequest(request)) = host.receive_until(|message| matches!(message, MessageToHost::ParameterInfoRequest(_))) else {
            panic!("the service asks the host about the call");
        };
        host.send(&MessageFromHost::ParameterInfoResponse(ParameterInfoResponse { request_id: request.request_id, outcome }))
            .expect("the client reads the host's messages");

        // Act
        let result = fake_host.wait_for(describing);

        // Assert
        assert_eq!(request.path, path.to_string_lossy(), "case: {case}");
        assert_eq!((request.version, request.position, request.typed_character), (4, Utf16Offset::new(10), typed), "case: {case}");
        assert_eq!(result, Some(expected), "case: {case}");
    }
}

/// Covers PARAMINFO-012.
#[test]
fn describe_call_when_answer_is_dropped_before_it_arrives_should_cancel_the_request() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let service = CSharpLanguageService::new(fake_host.client());
    let snapshot = TextSnapshot::new("Add(", TextVersion::new(1));
    let mut document = service.open_document(&env::temp_dir().join("Shelf.cs"), &snapshot);
    let mut host = fake_host.next_start().expect("opening a document sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let mut describing = document.describe_call(&snapshot, ByteOffset::new(4), Some('('));
    assert!(describing.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending(), "the host has not answered yet");
    let Some(MessageToHost::ParameterInfoRequest(request)) = host.receive_until(|message| matches!(message, MessageToHost::ParameterInfoRequest(_))) else {
        panic!("the service asks the host about the call");
    };

    // Act
    drop(describing);

    // Assert
    assert_eq!(host.receive(), Some(MessageToHost::CancelRequestNotification(CancelRequestNotification { request_id: request.request_id })));
}

/// Covers PARAMINFO-014: an answer that does not fit the text gives no box, and nothing crashes.
#[test]
fn call_information_when_the_answer_does_not_fit_should_return_none() {
    // Arrange: 7 UTF-16 code units, with a character of two of them at 0.
    let snapshot = TextSnapshot::new("𝄞.Add(", TextVersion::new(1));
    let cases = [
        ("the bracket is at the end of the text", described_call(3, 7)),
        ("the bracket is behind the text", described_call(3, 8)),
        ("the largest offsets", described_call(u32::MAX, u32::MAX)),
        ("the bracket is before the start", described_call(6, 3)),
        ("the start is in a character", described_call(1, 6)),
        ("no overloads", DescribedCall { overloads: Vec::new(), ..described_call(0, 6) }),
    ];

    for (case, answer) in cases {
        // Act
        let information = call_information(&snapshot, answer);

        // Assert
        assert_eq!(information, None, "case: {case}");
    }
}

/// Covers PARAMINFO-009: an index of no overload is as good as none.
#[test]
fn call_information_when_the_called_overload_does_not_exist_should_leave_it_out() {
    // Act
    let information = call_information(&TextSnapshot::new("Add(", TextVersion::new(1)), DescribedCall { called: Some(1), ..described_call(0, 3) });

    // Assert
    assert_eq!(information, Some(CallInformation { called: None, ..call(0, 3) }));
}
