//! Unit tests for [`PendingAnswers`].

use rustide_host_protocol::{
    BuildOutputNotification, BuildOutputTakenNotification, CancelRequestNotification, DeclarationsTakenNotification, FindReferencesOutcome,
    FindReferencesRequest, FindReferencesResponse, MessageFromHost, MessageToHost, ReferencesFoundNotification, ReferencesTakenNotification, RequestId,
    Utf16Offset,
};

use crate::{
    LanguageHostClient, LanguageHostEvent, PendingAnswers, WorkspaceError,
    fixtures::{FakeHostProcess, FakeLanguageHost},
};

/// Asks `client` for the references at the beginning of a file.
fn find_references(client: &LanguageHostClient) -> PendingAnswers {
    client.request_answers(|request_id| {
        MessageToHost::FindReferencesRequest(FindReferencesRequest { request_id, path: "C:/a.cs".to_owned(), version: 1, position: Utf16Offset::new(0) })
    })
}

/// Starts the host of `fake_host` and waits until it has the request with the identifier `request_id`.
fn host_with_request(fake_host: &FakeLanguageHost, request_id: RequestId) -> FakeHostProcess {
    let mut host = fake_host.next_start().expect("the first message starts a host");
    host.send_ready().expect("the client reads the host's messages");
    let is_request = |message: &MessageToHost| matches!(message, MessageToHost::FindReferencesRequest(request) if request.request_id == request_id);
    host.receive_until(is_request).expect("the client sends the request");
    host
}

/// Returns an empty batch for the request with the identifier `request_id`.
const fn batch(request_id: RequestId) -> MessageFromHost {
    MessageFromHost::ReferencesFoundNotification(ReferencesFoundNotification { request_id, definitions: Vec::new(), places: Vec::new() })
}

/// Returns the response to the request with the identifier `request_id`.
fn response(request_id: RequestId) -> MessageFromHost {
    let outcome = FindReferencesOutcome::Completed { symbol: "Shelf".to_owned(), has_more: false };
    MessageFromHost::FindReferencesResponse(FindReferencesResponse { request_id, outcome })
}

/// Covers FINDREF-025, FINDREF-027 and FINDREF-028: every request gets its own batches and its response behind them, and what nobody waits for is ignored.
#[test]
fn next_when_answers_of_several_requests_arrive_should_give_each_request_its_own_in_order() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    let mut first = find_references(&client);
    let mut second = find_references(&client);
    let (first_id, second_id) = (first.request_id(), second.request_id());
    let mut host = host_with_request(&fake_host, second_id);
    let unknown = RequestId::new(u64::MAX);
    for message in
        [batch(unknown), batch(first_id), response(unknown), batch(second_id), batch(first_id), response(second_id), response(first_id), batch(first_id)]
    {
        host.send(&message).expect("the client reads the host's messages");
    }

    // Act
    let of_first = [(); 4].map(|()| fake_host.wait_for(first.next()).expect("an answer or a failure comes"));
    let of_second = [(); 3].map(|()| fake_host.wait_for(second.next()).expect("an answer or a failure comes"));

    // Assert
    let [first_batch, second_batch, first_end, behind_first] = of_first;
    assert_eq!([first_batch, second_batch, first_end], [Ok(batch(first_id)), Ok(batch(first_id)), Ok(response(first_id))]);
    assert!(matches!(behind_first, Err(WorkspaceError::HostFailed { .. })), "unexpected answer behind the response: {behind_first:?}");
    let [only_batch, second_end, behind_second] = of_second;
    assert_eq!([only_batch, second_end], [Ok(batch(second_id)), Ok(response(second_id))]);
    assert!(matches!(behind_second, Err(WorkspaceError::HostFailed { .. })), "unexpected answer behind the response: {behind_second:?}");
}

/// Covers FINDREF-028: what came before the host stopped is still given.
#[test]
fn next_when_the_host_stops_should_give_what_came_before_and_then_fail() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    let events = client.events();
    let mut pending = find_references(&client);
    let mut host = host_with_request(&fake_host, pending.request_id());
    host.send(&batch(pending.request_id())).expect("the client reads the host's messages");
    host.exit();
    fake_host.next_stop(&events).expect("the client notices the stop");

    // Act
    let answers = [(); 2].map(|()| fake_host.wait_for(pending.next()).expect("an answer or a failure comes"));

    // Assert
    let [before, after] = answers;
    assert_eq!(before, Ok(batch(pending.request_id())));
    assert!(matches!(after, Err(WorkspaceError::HostFailed { .. })), "unexpected answer after the stop: {after:?}");
}

#[test]
fn next_when_the_host_fails_to_start_should_fail() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    fake_host.fail_next_starts(1);
    let mut pending = find_references(&fake_host.client());

    // Act
    let answer = fake_host.wait_for(pending.next());

    // Assert
    assert!(matches!(answer, Some(Err(WorkspaceError::HostFailed { .. }))), "unexpected answer: {answer:?}");
}

/// Covers FINDREF-005 and FINDREF-024: giving up a search cancels it, also when batches have come.
#[test]
fn drop_when_the_response_has_not_arrived_should_cancel_the_request() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    let mut pending = find_references(&client);
    let request_id = pending.request_id();
    let mut host = host_with_request(&fake_host, request_id);
    host.send(&batch(request_id)).expect("the client reads the host's messages");
    fake_host.wait_for(pending.next()).expect("the batch comes").expect("the host sent a batch");

    // Act
    drop(pending);

    // Assert
    assert_eq!(host.receive(), Some(MessageToHost::CancelRequestNotification(CancelRequestNotification { request_id })));
}

#[test]
fn drop_when_the_response_has_arrived_should_not_cancel_the_request() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    let mut pending = find_references(&client);
    let mut host = host_with_request(&fake_host, pending.request_id());
    host.send(&response(pending.request_id())).expect("the client reads the host's messages");
    fake_host.wait_for(pending.next()).expect("the response comes").expect("the host sent the response");

    // Act
    drop(pending);

    // Assert
    // The next request is written after any cancellation the drop wrote, so it marks the end of what to look at.
    let next = find_references(&client);
    let message = host.receive();
    assert!(matches!(&message, Some(MessageToHost::FindReferencesRequest(request)) if request.request_id == next.request_id()), "received: {message:?}");
}

/// Covers FINDREF-026.
#[test]
fn take_references_when_the_host_runs_should_tell_that_one_batch_was_taken() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    let pending = find_references(&client);
    let mut host = host_with_request(&fake_host, pending.request_id());

    // Act
    client.take_references(pending.request_id());

    // Assert
    let message = host.receive();
    let is_taken = matches!(
        &message,
        Some(MessageToHost::ReferencesTakenNotification(ReferencesTakenNotification { request_id, batch_count }))
            if *request_id == pending.request_id() && batch_count.get() == 1
    );
    assert!(is_taken, "received: {message:?}");
}

/// Covers GOTOALL-022.
#[test]
fn take_declarations_when_the_host_runs_should_tell_that_one_batch_was_taken() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    let pending = find_references(&client);
    let mut host = host_with_request(&fake_host, pending.request_id());

    // Act
    client.take_declarations(pending.request_id());

    // Assert
    let message = host.receive();
    let is_taken = matches!(
        &message,
        Some(MessageToHost::DeclarationsTakenNotification(DeclarationsTakenNotification { request_id, batch_count }))
            if *request_id == pending.request_id() && batch_count.get() == 1
    );
    assert!(is_taken, "received: {message:?}");
}

/// A host that starts later knows nothing of the search, so none is started for it.
#[test]
fn take_references_when_no_host_is_running_should_not_start_one() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();

    // Act
    client.take_references(RequestId::new(1));

    // Assert
    let pending = find_references(&client);
    let mut host = fake_host.next_start().expect("the request starts a host");
    host.send_ready().expect("the client reads the host's messages");
    let message = host.receive();
    assert!(matches!(&message, Some(MessageToHost::FindReferencesRequest(request)) if request.request_id == pending.request_id()), "received: {message:?}");
}

/// A host that told a batch did work, so the stops before that do not count any more.
#[test]
fn next_when_a_batch_arrived_should_count_the_host_as_one_that_answers() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    let events = client.events();
    for _ in 0..2 {
        let pending = find_references(&client);
        host_with_request(&fake_host, pending.request_id()).exit();
        fake_host.next_stop(&events).expect("the client notices the stop");
    }
    let mut pending = find_references(&client);
    let mut host = host_with_request(&fake_host, pending.request_id());
    host.send(&batch(pending.request_id())).expect("the client reads the host's messages");

    // Act
    fake_host.wait_for(pending.next()).expect("the batch comes").expect("the host sent a batch");

    // Assert
    host.exit();
    let event = fake_host.next_stop(&events);
    assert!(matches!(event, Some(LanguageHostEvent::Stopped { is_given_up: false, .. })), "unexpected event: {event:?}");
}

/// Covers NUGET-031: output that a request writes comes before its response, and only to whoever asked.
#[test]
fn next_when_output_arrives_before_the_response_should_give_it_first() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    let mut pending = find_references(&client);
    let request_id = pending.request_id();
    let mut host = host_with_request(&fake_host, request_id);
    let output =
        |request| MessageFromHost::BuildOutputNotification(BuildOutputNotification { request_id: request, omitted_output_count: 0, outputs: Vec::new() });
    for message in [output(RequestId::new(u64::MAX)), output(request_id), response(request_id)] {
        host.send(&message).expect("the client reads the host's messages");
    }

    // Act
    let answers = [(); 2].map(|()| fake_host.wait_for(pending.next()).expect("an answer or a failure comes"));

    // Assert
    assert_eq!(answers, [Ok(output(request_id)), Ok(response(request_id))]);
}

/// Covers NUGET-031.
#[test]
fn take_output_when_the_host_runs_should_tell_that_one_batch_was_taken() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    let pending = find_references(&client);
    let mut host = host_with_request(&fake_host, pending.request_id());

    // Act
    client.take_output(pending.request_id());

    // Assert
    let message = host.receive();
    let is_taken = matches!(
        &message,
        Some(MessageToHost::BuildOutputTakenNotification(BuildOutputTakenNotification { request_id, batch_count }))
            if *request_id == pending.request_id() && batch_count.get() == 1
    );
    assert!(is_taken, "received: {message:?}");
}
