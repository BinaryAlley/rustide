//! Unit tests for [`GoToAll`] with the declarations that a language host tells.

use std::{
    pin::pin,
    task::{Context, Poll, Waker},
};

use rustide_host_protocol::{
    CompletionEntryKind, Declaration, DeclarationsFoundNotification, DeclaringFile, ListDeclarationsOutcome, ListDeclarationsResponse, MessageFromHost,
    MessageToHost, RequestId,
};
use rustide_workspace::fixtures::{FakeHostProcess, FakeLanguageHost};

use super::take_declarations;
use crate::declaration_index::DeclarationIndex;

/// Returns the batch with one class for the request `request_id`.
fn batch(request_id: RequestId) -> MessageFromHost {
    let class =
        Declaration { name: "Basket".to_owned(), signature: String::new(), container: String::new(), icon: CompletionEntryKind::Class, line: 1, column: 7 };
    let files = vec![DeclaringFile { path: "C:/Shop/Basket.cs".to_owned(), declarations: vec![class] }];
    MessageFromHost::DeclarationsFoundNotification(DeclarationsFoundNotification { request_id, files })
}

/// Waits until `host` is asked for the declarations, and returns the request and the revision that it names.
fn asked(host: &mut FakeHostProcess) -> (RequestId, Option<u64>) {
    let message = host.receive_until(|message| matches!(message, MessageToHost::ListDeclarationsRequest(_)));
    let Some(MessageToHost::ListDeclarationsRequest(request)) = message else { panic!("the host is asked: {message:?}") };
    (request.request_id, request.known_revision)
}

/// Covers GOTOALL-022: every batch is confirmed, and the next list is asked for from the revision that the last one had.
#[test]
fn take_declarations_when_the_host_tells_them_should_confirm_each_batch_and_remember_the_revision() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    let index = DeclarationIndex::default();
    let (news, _told) = async_channel::unbounded();
    let mut taking = pin!(take_declarations(&client, &index, &news));
    let is_waiting = matches!(taking.as_mut().poll(&mut Context::from_waker(Waker::noop())), Poll::Pending);
    let mut host = fake_host.next_start().expect("the request starts a host");
    host.send_ready().expect("the client reads the host's messages");
    let (request_id, revision_at_first) = asked(&mut host);
    let outcome = ListDeclarationsOutcome::Completed { revision: 4, is_whole: true };
    for message in [batch(request_id), MessageFromHost::ListDeclarationsResponse(ListDeclarationsResponse { request_id, outcome })] {
        host.send(&message).expect("the client reads the host's messages");
    }

    // Act
    let is_complete = fake_host.wait_for(taking);

    // Assert
    assert_eq!((is_waiting, revision_at_first, is_complete), (true, None, Some(true)));
    let confirmation = host.receive();
    assert!(
        matches!(&confirmation, Some(MessageToHost::DeclarationsTakenNotification(taken)) if taken.request_id == request_id && taken.batch_count.get() == 1),
        "received: {confirmation:?}"
    );
    assert_eq!((index.files().len(), index.begin()), (1, Some(4)));
}

/// Covers GOTOALL-022: what was told before the host stopped or gave up stays, and the list counts as unfinished.
#[test]
fn take_declarations_when_the_host_breaks_off_should_keep_what_came_and_say_so() {
    for stops in [true, false] {
        // Arrange
        let fake_host = FakeLanguageHost::default();
        let client = fake_host.client();
        let index = DeclarationIndex::default();
        let (news, _told) = async_channel::unbounded();
        let mut taking = pin!(take_declarations(&client, &index, &news));
        let is_waiting = taking.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending();
        let mut host = fake_host.next_start().expect("the request starts a host");
        host.send_ready().expect("the client reads the host's messages");
        let (request_id, _) = asked(&mut host);
        host.send(&batch(request_id)).expect("the client reads the host's messages");
        if stops {
            host.exit();
        } else {
            let outcome = ListDeclarationsOutcome::Failed { message: "it broke".to_owned() };
            let response = MessageFromHost::ListDeclarationsResponse(ListDeclarationsResponse { request_id, outcome });
            host.send(&response).expect("the client reads the host's messages");
        }

        // Act
        let is_complete = fake_host.wait_for(taking);

        // Assert
        assert_eq!((is_waiting, is_complete), (true, Some(false)), "stops: {stops}");
        assert_eq!((index.files().len(), index.begin()), (1, None), "stops: {stops}");
    }
}
