//! Unit tests for [`SingleRequest`].

use std::{
    future::Future as _,
    pin::pin,
    task::{Context, Poll, Waker},
};

use rustide_host_protocol::{DiagnosticsRequest, MessageToHost, RequestId};
use rustide_workspace::{LanguageHostClient, PendingResponse, fixtures::FakeLanguageHost};

use crate::single_request::SingleRequest;

/// Sends a request about `path` through `client`.
fn send(client: &LanguageHostClient, path: &str) -> PendingResponse {
    client.request(|request_id| MessageToHost::DiagnosticsRequest(DiagnosticsRequest { request_id, path: path.to_owned(), version: 1 }))
}

/// Returns the request that `message` sends or cancels, and whether it sends it.
fn told(message: Option<MessageToHost>) -> Option<(RequestId, bool)> {
    match message {
        Some(MessageToHost::DiagnosticsRequest(request)) => Some((request.request_id, true)),
        Some(MessageToHost::CancelRequestNotification(cancelled)) => Some((cancelled.request_id, false)),
        _ => None,
    }
}

/// Covers QUICKACT-026: at most one request of a kind is under way, and the host is told so before it gets the new one.
#[test]
fn start_when_a_request_is_under_way_should_cancel_it_before_the_new_one_is_sent() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let (client, single) = (fake_host.client(), SingleRequest::default());
    let mut first = pin!(single.start(|| send(&client, "first")));
    let mut host = fake_host.next_start().expect("a request starts the host");
    host.send_ready().expect("the client reads the host's messages");
    let (first_id, _) = told(host.receive()).expect("the first request is sent");

    // Act
    let mut second = pin!(single.clone().start(|| send(&client, "second")));

    // Assert
    assert_eq!(told(host.receive()), Some((first_id, false)));
    assert!(matches!(told(host.receive()), Some((second_id, true)) if second_id != first_id));
    let mut context = Context::from_waker(Waker::noop());
    assert!(matches!(first.as_mut().poll(&mut context), Poll::Ready(None)), "the first one was given up");
    assert!(second.as_mut().poll(&mut context).is_pending(), "the second one still waits");
}

/// Covers QUICKACT-026: giving up an answer that a later request has replaced leaves the later one alone, and giving up the current one cancels it.
#[test]
fn drop_when_a_later_request_has_the_place_should_cancel_only_its_own() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let (client, single) = (fake_host.client(), SingleRequest::default());
    let first = single.start(|| send(&client, "first"));
    let mut host = fake_host.next_start().expect("a request starts the host");
    host.send_ready().expect("the client reads the host's messages");
    host.receive().expect("the first request is sent");
    let second = single.start(|| send(&client, "second"));
    host.receive().expect("the first request is cancelled");
    let (second_id, _) = told(host.receive()).expect("the second request is sent");

    // Act
    drop(first);
    drop(second);

    // Assert
    assert_eq!(told(host.receive()), Some((second_id, false)));
}
