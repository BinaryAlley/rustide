//! Unit tests for [`PendingResponse`].

use rustide_host_protocol::{CancelRequestNotification, ClassifyOutcome, ClassifyRequest, ClassifyResponse, MessageFromHost, MessageToHost, Utf16Offset};

use crate::{PendingResponse, fixtures::FakeLanguageHost};

#[test]
fn drop_when_response_is_not_ready_should_cancel_the_request_at_the_host() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    let pending: PendingResponse = client.request(|request_id| {
        MessageToHost::ClassifyRequest(ClassifyRequest {
            request_id,
            path: "C:/a.cs".to_owned(),
            version: 1,
            start: Utf16Offset::new(0),
            end: Utf16Offset::new(4),
            colorize_regular_expressions: true,
            colorize_json: true,
        })
    });
    let request_id = pending.request_id();
    let mut host = fake_host.next_start().expect("the first message starts a host");
    host.send_ready().expect("the client reads the host's messages");
    host.receive().expect("the client sends the request");

    // Act
    drop(pending);

    // Assert
    let message = host.receive();
    assert_eq!(message, Some(MessageToHost::CancelRequestNotification(CancelRequestNotification { request_id })));
}

#[test]
fn drop_when_response_has_arrived_should_not_cancel_the_request() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    let pending = client.request(|request_id| {
        MessageToHost::ClassifyRequest(ClassifyRequest {
            request_id,
            path: "C:/a.cs".to_owned(),
            version: 1,
            start: Utf16Offset::new(0),
            end: Utf16Offset::new(4),
            colorize_regular_expressions: true,
            colorize_json: true,
        })
    });
    let mut host = fake_host.next_start().expect("the first message starts a host");
    host.send_ready().expect("the client reads the host's messages");
    host.receive().expect("the client sends the request");
    host.send(&MessageFromHost::ClassifyResponse(ClassifyResponse { request_id: pending.request_id(), outcome: ClassifyOutcome::Cancelled }))
        .expect("the client reads the host's messages");

    // Act
    let result = fake_host.wait_for(pending);

    // Assert
    assert!(matches!(result, Some(Ok(MessageFromHost::ClassifyResponse(_)))), "unexpected result: {result:?}");
    // The next request is written after any cancellation the drop wrote, so it marks the end of what to look at.
    let next = client.request(|request_id| {
        MessageToHost::ClassifyRequest(ClassifyRequest {
            request_id,
            path: "C:/a.cs".to_owned(),
            version: 1,
            start: Utf16Offset::new(4),
            end: Utf16Offset::new(8),
            colorize_regular_expressions: true,
            colorize_json: true,
        })
    });
    let message = host.receive();
    assert!(matches!(&message, Some(MessageToHost::ClassifyRequest(request)) if request.request_id == next.request_id()), "received: {message:?}");
}
