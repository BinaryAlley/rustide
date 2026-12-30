//! Unit tests for [`LanguageHostClient`].

use std::{
    env, iter,
    path::{Path, PathBuf},
    slice,
    sync::mpsc,
    thread,
};

use parking_lot::Mutex;
use rustide_host_protocol::{
    CancelRequestNotification, ClassifyOutcome, ClassifyRequest, ClassifyResponse, CompletionCommitOutcome, CompletionCommitRequest, CompletionCommitResponse,
    CompletionDescriptionOutcome, CompletionDescriptionRequest, CompletionDescriptionResponse, CompletionOutcome, CompletionRequest, CompletionResponse,
    CompletionTrigger, ConfigurationPair, DocumentChange, DocumentChangedNotification, DocumentClosedNotification, DocumentOpenedNotification,
    EvaluateProjectsResponse, EvaluationCompletion, LanguageKnowledgeChangedNotification, MessageFromHost, MessageToHost, OpenWorkspaceRequest,
    OpenWorkspaceResponse, PROTOCOL_VERSION, ProjectEvaluatedNotification, ProjectEvaluationOutcome, ProjectPropertiesOutcome, ProjectPropertiesResponse,
    RequestId, SourceFilesAddedNotification, Utf16Offset, WorkspaceClosedNotification,
};
use rustide_text::{TextSnapshot, TextVersion};

use crate::{
    AgentChange, EvaluationCause, EvaluationClearance, EvaluationGate, EvaluationRefusal, EvaluationWork, LanguageHostClient, LanguageHostEvent,
    WorkspaceError,
    fixtures::{FakeLanguageHost, persons_clearance, project_of},
};

#[test]
fn open_workspace_when_no_host_is_running_should_start_one_on_another_thread() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    let has_started_before_any_message = fake_host.try_next_start().is_some();

    // Act
    let _pending = client.open_workspace(&env::temp_dir().join("Sample.slnx"), persons_clearance());

    // Assert
    let host = fake_host.next_start().expect("the first message starts a host");
    assert!(!has_started_before_any_message, "the host is started only when a message must be sent");
    assert_ne!(host.connecting_thread(), thread::current().id());
}

#[test]
fn open_workspace_when_host_is_ready_should_send_the_solution_path_with_the_requests_identifier() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    let solution_path = env::temp_dir().join("Sample.slnx");

    // Act
    let pending = client.open_workspace(&solution_path, persons_clearance());

    // Assert
    let mut host = fake_host.next_start().expect("the first message starts a host");
    host.send_ready().expect("the client reads the host's messages");
    let message = host.receive().expect("the client sends the request");
    assert_eq!(
        message,
        MessageToHost::OpenWorkspaceRequest(OpenWorkspaceRequest {
            request_id: pending.request_id(),
            solution_path: solution_path.to_string_lossy().into_owned(),
            configuration: None,
            platform: None,
            unloaded_project_paths: Vec::new(),
        })
    );
}

#[test]
fn open_workspace_when_host_answers_should_resolve_with_its_response() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    let pending = client.open_workspace(&env::temp_dir().join("Sample.slnx"), persons_clearance());
    let mut host = fake_host.next_start().expect("the first message starts a host");
    host.send_ready().expect("the client reads the host's messages");
    host.receive().expect("the client sends the request");
    let response = OpenWorkspaceResponse { request_id: pending.request_id(), completion: EvaluationCompletion::Completed };
    host.send(&MessageFromHost::OpenWorkspaceResponse(response.clone())).expect("the client reads the host's messages");

    // Act
    let result = fake_host.wait_for(pending);

    // Assert
    assert_eq!(result, Some(Ok(MessageFromHost::OpenWorkspaceResponse(response))));
}

#[test]
fn request_when_called_should_send_the_message_made_with_the_identifier_it_returns() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    let mut given_request_id = None;

    // Act
    let pending = client.request(|request_id| {
        given_request_id = Some(request_id);
        MessageToHost::ClassifyRequest(ClassifyRequest {
            request_id,
            path: "C:/a.cs".to_owned(),
            version: 1,
            start: Utf16Offset::new(0),
            end: Utf16Offset::new(0),
            colorize_regular_expressions: true,
            colorize_json: true,
        })
    });

    // Assert
    assert_eq!(given_request_id, Some(pending.request_id()));
    let mut host = fake_host.next_start().expect("the first message starts a host");
    host.send_ready().expect("the client reads the host's messages");
    let message = host.receive().expect("the client sends the request");
    assert!(matches!(message, MessageToHost::ClassifyRequest(ClassifyRequest { request_id, .. }) if request_id == pending.request_id()), "sent: {message:?}");
}

#[test]
fn request_when_called_twice_should_give_each_request_its_own_identifier() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    let first = client.request(|request_id| {
        MessageToHost::ClassifyRequest(ClassifyRequest {
            request_id,
            path: "C:/a.cs".to_owned(),
            version: 1,
            start: Utf16Offset::new(0),
            end: Utf16Offset::new(0),
            colorize_regular_expressions: true,
            colorize_json: true,
        })
    });

    // Act
    let second = client.request(|request_id| {
        MessageToHost::ClassifyRequest(ClassifyRequest {
            request_id,
            path: "C:/a.cs".to_owned(),
            version: 1,
            start: Utf16Offset::new(0),
            end: Utf16Offset::new(0),
            colorize_regular_expressions: true,
            colorize_json: true,
        })
    });

    // Assert
    assert_ne!(first.request_id(), second.request_id());
}

#[test]
fn request_when_responses_arrive_out_of_order_should_match_each_to_its_request() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    let first = client.request(|request_id| {
        MessageToHost::ClassifyRequest(ClassifyRequest {
            request_id,
            path: "C:/a.cs".to_owned(),
            version: 1,
            start: Utf16Offset::new(0),
            end: Utf16Offset::new(1),
            colorize_regular_expressions: true,
            colorize_json: true,
        })
    });
    let second = client.request(|request_id| {
        MessageToHost::ClassifyRequest(ClassifyRequest {
            request_id,
            path: "C:/a.cs".to_owned(),
            version: 1,
            start: Utf16Offset::new(1),
            end: Utf16Offset::new(2),
            colorize_regular_expressions: true,
            colorize_json: true,
        })
    });
    let first_response = ClassifyResponse { request_id: first.request_id(), outcome: ClassifyOutcome::Failed { message: "first".to_owned() } };
    let second_response = ClassifyResponse { request_id: second.request_id(), outcome: ClassifyOutcome::Failed { message: "second".to_owned() } };
    let mut host = fake_host.next_start().expect("the first message starts a host");
    host.send_ready().expect("the client reads the host's messages");
    host.receive().expect("the client sends the first request");
    host.receive().expect("the client sends the second request");
    host.send(&MessageFromHost::ClassifyResponse(second_response.clone())).expect("the client reads the host's messages");
    host.send(&MessageFromHost::ClassifyResponse(first_response.clone())).expect("the client reads the host's messages");

    // Act
    let results = fake_host.wait_for(async { (first.await, second.await) });

    // Assert
    assert_eq!(results, Some((Ok(MessageFromHost::ClassifyResponse(first_response)), Ok(MessageFromHost::ClassifyResponse(second_response)))));
}

#[test]
fn request_when_host_has_not_announced_itself_should_return_without_waiting_for_it() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    let document_path = env::temp_dir().join("Shelf.cs");
    let (returned_sender, returned) = async_channel::bounded(1);
    let caller_client = client.clone();
    let _opened = client.open_workspace(&env::temp_dir().join("Sample.slnx"), persons_clearance());
    let _host = fake_host.next_start().expect("the first message starts a host");

    // Act
    thread::spawn(move || {
        caller_client.open_document(&document_path, &TextSnapshot::new("class A { }", TextVersion::new(1)));
        caller_client.change_document(
            &document_path,
            &TextSnapshot::new("class B { }", TextVersion::new(2)),
            vec![DocumentChange { start: Utf16Offset::new(6), end: Utf16Offset::new(7), text: "B".to_owned() }],
        );
        let pending = caller_client.request(|request_id| {
            MessageToHost::ClassifyRequest(ClassifyRequest {
                request_id,
                path: document_path.to_string_lossy().into_owned(),
                version: 2,
                start: Utf16Offset::new(0),
                end: Utf16Offset::new(11),
                colorize_regular_expressions: true,
                colorize_json: true,
            })
        });
        caller_client.close_document(&document_path);
        caller_client.close_workspace();
        returned_sender.send_blocking(pending.request_id())
    });

    // Assert
    let has_returned = fake_host.wait_for(returned.recv()).is_some_and(|received| received.is_ok());
    assert!(has_returned, "no method waits for a host that has not announced itself");
}

#[test]
fn change_document_when_called_after_open_should_write_every_message_in_the_order_given() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    let solution_path = env::temp_dir().join("Sample.slnx");
    let document_path = env::temp_dir().join("Shelf.cs");
    let path = document_path.to_string_lossy().into_owned();
    let first_change = DocumentChange { start: Utf16Offset::new(0), end: Utf16Offset::new(0), text: "é".to_owned() };
    let second_change = DocumentChange { start: Utf16Offset::new(1), end: Utf16Offset::new(2), text: "𝄞".to_owned() };
    let opened = client.open_workspace(&solution_path, persons_clearance());
    client.open_document(&document_path, &TextSnapshot::new("a", TextVersion::new(1)));

    // Act
    client.change_document(&document_path, &TextSnapshot::new("éa", TextVersion::new(2)), vec![first_change.clone()]);
    client.change_document(&document_path, &TextSnapshot::new("é𝄞", TextVersion::new(3)), vec![second_change.clone()]);
    client.close_document(&document_path);
    client.close_workspace();

    // Assert
    let mut host = fake_host.next_start().expect("the first message starts a host");
    host.send_ready().expect("the client reads the host's messages");
    host.receive_until(|message| matches!(message, MessageToHost::WorkspaceClosedNotification(_))).expect("the client closes the workspace");
    assert_eq!(
        host.received(),
        [
            MessageToHost::OpenWorkspaceRequest(OpenWorkspaceRequest {
                request_id: opened.request_id(),
                solution_path: solution_path.to_string_lossy().into_owned(),
                configuration: None,
                platform: None,
                unloaded_project_paths: Vec::new(),
            }),
            MessageToHost::DocumentOpenedNotification(DocumentOpenedNotification { path: path.clone(), version: 1, text: "a".to_owned() }),
            MessageToHost::DocumentChangedNotification(DocumentChangedNotification { path: path.clone(), version: 2, changes: vec![first_change] }),
            MessageToHost::DocumentChangedNotification(DocumentChangedNotification { path: path.clone(), version: 3, changes: vec![second_change] }),
            MessageToHost::DocumentClosedNotification(DocumentClosedNotification { path }),
            MessageToHost::WorkspaceClosedNotification(WorkspaceClosedNotification {}),
        ]
    );
}

#[test]
fn change_document_when_one_version_has_several_changes_should_send_them_together_in_order() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    let document_path = env::temp_dir().join("Shelf.cs");
    let path = document_path.to_string_lossy().into_owned();
    client.open_document(&document_path, &TextSnapshot::new("ab𝄞cd", TextVersion::new(1)));
    let mut host = fake_host.next_start().expect("the first message starts a host");
    host.send_ready().expect("the client reads the host's messages");
    host.receive().expect("the client opens the document");
    let changes = vec![
        DocumentChange { start: Utf16Offset::new(0), end: Utf16Offset::new(0), text: "é".to_owned() },
        DocumentChange { start: Utf16Offset::new(2), end: Utf16Offset::new(4), text: String::new() },
        DocumentChange { start: Utf16Offset::new(6), end: Utf16Offset::new(6), text: "!".to_owned() },
    ];

    // Act
    client.change_document(&document_path, &TextSnapshot::new("éabcd!", TextVersion::new(2)), changes.clone());

    // Assert
    let message = host.receive().expect("the client sends the change");
    assert_eq!(message, MessageToHost::DocumentChangedNotification(DocumentChangedNotification { path: path.clone(), version: 2, changes }));
    assert_eq!(host.mirrored_document(&path), Some((2, "éabcd!".to_owned())));
}

#[test]
fn change_document_when_document_is_not_open_should_send_nothing() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    let _opened = client.open_workspace(&env::temp_dir().join("Sample.slnx"), persons_clearance());
    let mut host = fake_host.next_start().expect("the first message starts a host");
    host.send_ready().expect("the client reads the host's messages");
    host.receive().expect("the client opens the workspace");

    // Act
    client.change_document(
        &env::temp_dir().join("Never opened.cs"),
        &TextSnapshot::new("x", TextVersion::new(2)),
        vec![DocumentChange { start: Utf16Offset::new(0), end: Utf16Offset::new(0), text: "x".to_owned() }],
    );
    // The workspace's close is written after anything the change wrote, so it marks the end of what to look at.
    client.close_workspace();

    // Assert
    let message = host.receive().expect("the client closes the workspace");
    assert_eq!(message, MessageToHost::WorkspaceClosedNotification(WorkspaceClosedNotification {}));
}

#[test]
fn open_document_when_document_is_already_open_should_replace_its_text() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    let document_path = env::temp_dir().join("Shelf.cs");
    let path = document_path.to_string_lossy().into_owned();
    client.open_document(&document_path, &TextSnapshot::new("first", TextVersion::new(1)));
    let mut host = fake_host.next_start().expect("the first message starts a host");
    host.send_ready().expect("the client reads the host's messages");
    host.receive().expect("the client opens the document");

    // Act
    client.open_document(&document_path, &TextSnapshot::new("sécond", TextVersion::new(5)));

    // Assert
    host.receive().expect("the client sends the new text");
    assert_eq!(host.mirrored_document(&path), Some((5, "sécond".to_owned())));
}

#[test]
fn request_when_host_stops_before_answering_should_fail_with_host_failed() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    let pending = client.request(|request_id| {
        MessageToHost::ClassifyRequest(ClassifyRequest {
            request_id,
            path: "C:/a.cs".to_owned(),
            version: 1,
            start: Utf16Offset::new(0),
            end: Utf16Offset::new(0),
            colorize_regular_expressions: true,
            colorize_json: true,
        })
    });
    let mut host = fake_host.next_start().expect("the first message starts a host");
    host.send_ready().expect("the client reads the host's messages");
    host.receive().expect("the client sends the request");
    host.exit();

    // Act
    let result = fake_host.wait_for(pending);

    // Assert
    assert!(matches!(result, Some(Err(WorkspaceError::HostFailed { .. }))), "unexpected result: {result:?}");
}

#[test]
fn request_when_host_fails_to_start_should_fail_and_send_stopped() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    fake_host.fail_next_starts(1);
    let client = fake_host.client();
    let events = client.events();
    let pending = client.request(|request_id| {
        MessageToHost::ClassifyRequest(ClassifyRequest {
            request_id,
            path: "C:/a.cs".to_owned(),
            version: 1,
            start: Utf16Offset::new(0),
            end: Utf16Offset::new(0),
            colorize_regular_expressions: true,
            colorize_json: true,
        })
    });

    // Act
    let result = fake_host.wait_for(pending);

    // Assert
    assert!(matches!(result, Some(Err(WorkspaceError::HostFailed { .. } | WorkspaceError::HostStartFailed { .. }))), "unexpected result: {result:?}");
    assert!(matches!(fake_host.next_stop(&events), Some(LanguageHostEvent::Stopped { is_given_up: false, .. })));
}

#[test]
fn events_when_host_announces_this_protocol_version_should_send_started() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    let events = client.events();
    let _opened = client.open_workspace(&env::temp_dir().join("Sample.slnx"), persons_clearance());
    let mut host = fake_host.next_start().expect("the first message starts a host");
    host.send_ready().expect("the client reads the host's messages");

    // Act
    let event = fake_host.wait_for(events.recv());

    // Assert
    assert_eq!(event, Some(Ok(LanguageHostEvent::Started)));
}

/// Covers SYNTAX-083: the notification is told each time it comes, and answers nothing that is waiting.
#[test]
fn events_when_host_says_that_it_knows_more_should_send_knowledge_changed_each_time() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    let events = client.events();
    let pending = client.open_workspace(&env::temp_dir().join("Sample.slnx"), persons_clearance());
    let mut host = fake_host.next_start().expect("the first message starts a host");
    host.send_ready().expect("the client reads the host's messages");
    let notification = MessageFromHost::LanguageKnowledgeChangedNotification(LanguageKnowledgeChangedNotification {});
    let response = OpenWorkspaceResponse { request_id: pending.request_id(), completion: EvaluationCompletion::Completed };

    // Act
    for message in [notification.clone(), MessageFromHost::OpenWorkspaceResponse(response.clone()), notification] {
        host.send(&message).expect("the client reads the host's messages");
    }

    // Assert
    assert_eq!(fake_host.wait_for(pending), Some(Ok(MessageFromHost::OpenWorkspaceResponse(response))));
    let received: Vec<_> = iter::from_fn(|| fake_host.wait_for(events.recv()).and_then(Result::ok)).take(3).collect();
    assert_eq!(received, [LanguageHostEvent::Started, LanguageHostEvent::KnowledgeChanged, LanguageHostEvent::KnowledgeChanged]);
}

#[test]
fn events_when_host_exits_should_send_stopped_without_giving_up() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    let events = client.events();
    let _opened = client.open_workspace(&env::temp_dir().join("Sample.slnx"), persons_clearance());
    let mut host = fake_host.next_start().expect("the first message starts a host");
    host.send_ready().expect("the client reads the host's messages");
    host.receive().expect("the client opens the workspace");
    host.exit();

    // Act
    let event = fake_host.next_stop(&events);

    // Assert
    assert!(matches!(event, Some(LanguageHostEvent::Stopped { is_given_up: false, .. })), "unexpected event: {event:?}");
}

#[test]
fn events_when_host_speaks_another_protocol_version_should_send_stopped_and_not_started() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    let events = client.events();
    let opened = client.open_workspace(&env::temp_dir().join("Sample.slnx"), persons_clearance());
    let mut host = fake_host.next_start().expect("the first message starts a host");
    let other_version = PROTOCOL_VERSION.saturating_add(1);
    host.send_bytes(format!("{{\"type\":\"hostReadyNotification\",\"body\":{{\"protocolVersion\":{other_version}}}}}\n").as_bytes())
        .expect("the client reads the host's messages");

    // Act
    let event = fake_host.wait_for(events.recv());

    // Assert
    assert!(matches!(event, Some(Ok(LanguageHostEvent::Stopped { .. }))), "unexpected event: {event:?}");
    let result = fake_host.wait_for(opened);
    assert!(matches!(result, Some(Err(WorkspaceError::HostFailed { .. }))), "unexpected result: {result:?}");
}

#[test]
fn request_when_host_stopped_should_start_a_new_host_that_first_gets_the_workspace_and_the_latest_texts() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    let events = client.events();
    let solution_path = env::temp_dir().join("Sample.slnx");
    let shelf_path = env::temp_dir().join("Shelf.cs");
    let crate_path = env::temp_dir().join("Crate.cs");
    let _opened = client.open_workspace(&solution_path, persons_clearance());
    client.open_document(&shelf_path, &TextSnapshot::new("class Shelf { }", TextVersion::new(1)));
    client.change_document(
        &shelf_path,
        &TextSnapshot::new("class Shélf { }", TextVersion::new(2)),
        vec![DocumentChange { start: Utf16Offset::new(8), end: Utf16Offset::new(9), text: "é".to_owned() }],
    );
    client.open_document(&crate_path, &TextSnapshot::new("class 𝄞 { }", TextVersion::new(7)));
    let mut first_host = fake_host.next_start().expect("the first message starts a host");
    first_host.send_ready().expect("the client reads the host's messages");
    first_host
        .receive_until(|message| matches!(message, MessageToHost::DocumentOpenedNotification(notification) if notification.version == 7))
        .expect("the client opens both documents");
    first_host.exit();
    fake_host.next_stop(&events).expect("the client notices the stop");

    // Act
    let _pending = client.request(|request_id| {
        MessageToHost::ClassifyRequest(ClassifyRequest {
            request_id,
            path: shelf_path.to_string_lossy().into_owned(),
            version: 2,
            start: Utf16Offset::new(0),
            end: Utf16Offset::new(15),
            colorize_regular_expressions: true,
            colorize_json: true,
        })
    });

    // Assert
    let mut second_host = fake_host.next_start().expect("the next message starts a new host");
    second_host.send_ready().expect("the client reads the host's messages");
    second_host.receive_until(|message| matches!(message, MessageToHost::ClassifyRequest(_))).expect("the client sends the request");
    let received = second_host.received();
    assert!(
        matches!(received.first(), Some(MessageToHost::OpenWorkspaceRequest(request)) if request.solution_path == solution_path.to_string_lossy()),
        "the workspace comes first: {received:?}"
    );
    assert!(matches!(received.last(), Some(MessageToHost::ClassifyRequest(_))), "the request comes after the replay: {received:?}");
    assert_eq!(second_host.mirrored_document(&shelf_path.to_string_lossy()), Some((2, "class Shélf { }".to_owned())));
    assert_eq!(second_host.mirrored_document(&crate_path.to_string_lossy()), Some((7, "class 𝄞 { }".to_owned())));
    assert!(!received.iter().any(|message| matches!(message, MessageToHost::DocumentChangedNotification(_))), "nothing is sent twice: {received:?}");
}

/// Covers SECTX-058: a host that starts later loads the solution without the projects that were unloaded meanwhile.
#[test]
fn set_unloaded_projects_when_a_new_host_starts_later_should_hand_them_to_it_too() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    let events = client.events();
    let unloaded = env::temp_dir().join("Core.csproj");
    let _opened = client.open_workspace(&env::temp_dir().join("Sample.slnx"), persons_clearance());
    let mut first_host = fake_host.next_start().expect("the first message starts a host");
    first_host.send_ready().expect("the client reads the host's messages");
    client.set_unloaded_projects(slice::from_ref(&unloaded));
    first_host.exit();
    fake_host.next_stop(&events).expect("the client notices the stop");

    // Act
    client.open_document(&env::temp_dir().join("Shelf.cs"), &TextSnapshot::new("class Shelf { }", TextVersion::new(1)));

    // Assert
    let mut second_host = fake_host.next_start().expect("the next message starts a new host");
    second_host.send_ready().expect("the client reads the host's messages");
    let first_message = second_host.receive_until(|message| matches!(message, MessageToHost::OpenWorkspaceRequest(_)));
    let Some(MessageToHost::OpenWorkspaceRequest(request)) = first_message else { panic!("unexpected message: {first_message:?}") };
    assert_eq!(request.unloaded_project_paths, [unloaded.to_string_lossy().into_owned()]);
}

/// Covers RENAME-004: whoever needs the whole solution learns when a new host starts to load it, before anything else is answered, and when that has ended.
/// The load that somebody asked for has an answer of its own and tells neither.
#[test]
fn events_when_a_new_host_loads_the_workspace_again_should_tell_the_start_and_the_end() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    let events = client.events();
    let shelf_path = env::temp_dir().join("Shelf.cs");
    let _opened = client.open_workspace(&env::temp_dir().join("Sample.slnx"), persons_clearance());
    let loaded = |request_id| MessageFromHost::OpenWorkspaceResponse(OpenWorkspaceResponse { request_id, completion: EvaluationCompletion::Completed });
    let mut first_host = fake_host.next_start().expect("the first message starts a host");
    first_host.send_ready().expect("the client reads the host's messages");
    let request_of = |message: Option<MessageToHost>| match message {
        Some(MessageToHost::OpenWorkspaceRequest(request)) => request.request_id,
        other => panic!("the workspace comes first: {other:?}"),
    };
    let first_request = request_of(first_host.receive());
    first_host.send(&loaded(first_request)).expect("the client reads the host's messages");
    first_host.exit();
    let next_event = || fake_host.wait_for(events.recv()).and_then(Result::ok);
    let first_events: Vec<_> = iter::from_fn(next_event).take(2).collect();

    // Act
    client.open_document(&shelf_path, &TextSnapshot::new("class Shelf { }", TextVersion::new(1)));
    let mut second_host = fake_host.next_start().expect("the next message starts a new host");
    let second_start = next_event();
    second_host.send_ready().expect("the client reads the host's messages");
    let second_request = request_of(second_host.receive());
    let started = next_event();
    second_host.send(&loaded(second_request)).expect("the client reads the host's messages");
    let ended = next_event();

    // Assert
    assert!(matches!(&first_events[..], [LanguageHostEvent::Started, LanguageHostEvent::Stopped { .. }]), "{first_events:?}");
    assert_eq!(second_start, Some(LanguageHostEvent::WorkspaceRepeating));
    assert_eq!(started, Some(LanguageHostEvent::Started));
    assert_eq!(ended, Some(LanguageHostEvent::WorkspaceRepeated));
}

#[test]
fn change_document_when_it_starts_a_new_host_should_not_send_the_change_after_the_latest_text() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    let events = client.events();
    let document_path = env::temp_dir().join("Shelf.cs");
    let path = document_path.to_string_lossy().into_owned();
    client.open_document(&document_path, &TextSnapshot::new("aé", TextVersion::new(1)));
    let mut first_host = fake_host.next_start().expect("the first message starts a host");
    first_host.send_ready().expect("the client reads the host's messages");
    first_host.receive().expect("the client opens the document");
    first_host.exit();
    fake_host.next_stop(&events).expect("the client notices the stop");

    // Act
    client.change_document(
        &document_path,
        &TextSnapshot::new("aé!", TextVersion::new(2)),
        vec![DocumentChange { start: Utf16Offset::new(2), end: Utf16Offset::new(2), text: "!".to_owned() }],
    );
    // The document's close is written after anything the change wrote, so it marks the end of what to look at.
    client.close_document(&document_path);

    // Assert
    let mut second_host = fake_host.next_start().expect("the change starts a new host");
    second_host.send_ready().expect("the client reads the host's messages");
    second_host.receive_until(|message| matches!(message, MessageToHost::DocumentClosedNotification(_))).expect("the client closes the document");
    assert_eq!(
        second_host.received(),
        [
            MessageToHost::DocumentOpenedNotification(DocumentOpenedNotification { path: path.clone(), version: 2, text: "aé!".to_owned() }),
            MessageToHost::DocumentClosedNotification(DocumentClosedNotification { path }),
        ]
    );
}

#[test]
fn close_document_when_host_restarts_later_should_not_send_the_closed_document_again() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    let events = client.events();
    let closed_path = env::temp_dir().join("Closed.cs");
    let kept_path = env::temp_dir().join("Kept.cs");
    client.open_document(&closed_path, &TextSnapshot::new("closed", TextVersion::new(1)));
    client.open_document(&kept_path, &TextSnapshot::new("kept", TextVersion::new(1)));
    let mut first_host = fake_host.next_start().expect("the first message starts a host");
    first_host.send_ready().expect("the client reads the host's messages");

    // Act
    client.close_document(&closed_path);

    // Assert
    first_host.receive_until(|message| matches!(message, MessageToHost::DocumentClosedNotification(_))).expect("the client closes the document");
    first_host.exit();
    fake_host.next_stop(&events).expect("the client notices the stop");
    let _pending = client.request(|request_id| {
        MessageToHost::ClassifyRequest(ClassifyRequest {
            request_id,
            path: "C:/a.cs".to_owned(),
            version: 1,
            start: Utf16Offset::new(0),
            end: Utf16Offset::new(0),
            colorize_regular_expressions: true,
            colorize_json: true,
        })
    });
    let mut second_host = fake_host.next_start().expect("the next message starts a new host");
    second_host.send_ready().expect("the client reads the host's messages");
    second_host.receive_until(|message| matches!(message, MessageToHost::ClassifyRequest(_))).expect("the client sends the request");
    assert_eq!(second_host.mirrored_document(&closed_path.to_string_lossy()), None);
    assert_eq!(second_host.mirrored_document(&kept_path.to_string_lossy()), Some((1, "kept".to_owned())));
}

#[test]
fn close_workspace_when_host_restarts_later_should_not_open_the_workspace_again() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    let events = client.events();
    let _opened = client.open_workspace(&env::temp_dir().join("Sample.slnx"), persons_clearance());
    let mut first_host = fake_host.next_start().expect("the first message starts a host");
    first_host.send_ready().expect("the client reads the host's messages");

    // Act
    client.close_workspace();

    // Assert
    first_host.receive_until(|message| matches!(message, MessageToHost::WorkspaceClosedNotification(_))).expect("the client closes the workspace");
    first_host.exit();
    fake_host.next_stop(&events).expect("the client notices the stop");
    let _pending = client.request(|request_id| {
        MessageToHost::ClassifyRequest(ClassifyRequest {
            request_id,
            path: "C:/a.cs".to_owned(),
            version: 1,
            start: Utf16Offset::new(0),
            end: Utf16Offset::new(0),
            colorize_regular_expressions: true,
            colorize_json: true,
        })
    });
    let mut second_host = fake_host.next_start().expect("the next message starts a new host");
    second_host.send_ready().expect("the client reads the host's messages");
    second_host.receive_until(|message| matches!(message, MessageToHost::ClassifyRequest(_))).expect("the client sends the request");
    let received = second_host.received();
    assert!(!received.iter().any(|message| matches!(message, MessageToHost::OpenWorkspaceRequest(_))), "received: {received:?}");
}

#[test]
fn events_when_host_stops_three_times_without_answering_should_say_the_client_gave_up_the_third_time() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    let events = client.events();
    let mut stops = Vec::new();

    for _ in 0..3 {
        let _pending = client.request(|request_id| {
            MessageToHost::ClassifyRequest(ClassifyRequest {
                request_id,
                path: "C:/a.cs".to_owned(),
                version: 1,
                start: Utf16Offset::new(0),
                end: Utf16Offset::new(0),
                colorize_regular_expressions: true,
                colorize_json: true,
            })
        });
        let mut host = fake_host.next_start().expect("each message after a stop starts a new host");
        host.send_ready().expect("the client reads the host's messages");
        host.receive().expect("the client sends the request");
        host.exit();

        // Act
        stops.push(fake_host.next_stop(&events));
    }

    // Assert
    let given_up: Vec<Option<bool>> = stops
        .iter()
        .map(|stop| match stop {
            Some(LanguageHostEvent::Stopped { is_given_up, .. }) => Some(*is_given_up),
            _ => None,
        })
        .collect();
    assert_eq!(given_up, [Some(false), Some(false), Some(true)]);
}

#[test]
fn request_when_client_gave_up_should_fail_at_once_without_starting_a_host() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    let events = client.events();
    for _ in 0..3 {
        let _pending = client.request(|request_id| {
            MessageToHost::ClassifyRequest(ClassifyRequest {
                request_id,
                path: "C:/a.cs".to_owned(),
                version: 1,
                start: Utf16Offset::new(0),
                end: Utf16Offset::new(0),
                colorize_regular_expressions: true,
                colorize_json: true,
            })
        });
        let mut host = fake_host.next_start().expect("each message after a stop starts a new host");
        host.send_ready().expect("the client reads the host's messages");
        host.receive().expect("the client sends the request");
        host.exit();
        fake_host.next_stop(&events).expect("the client notices the stop");
    }

    // Act
    let result = fake_host.wait_for(client.request(|request_id| {
        MessageToHost::ClassifyRequest(ClassifyRequest {
            request_id,
            path: "C:/a.cs".to_owned(),
            version: 1,
            start: Utf16Offset::new(0),
            end: Utf16Offset::new(0),
            colorize_regular_expressions: true,
            colorize_json: true,
        })
    }));

    // Assert
    assert!(matches!(result, Some(Err(WorkspaceError::HostFailed { .. }))), "unexpected result: {result:?}");
    assert!(fake_host.try_next_start().is_none(), "a client that gave up starts no host");
}

#[test]
fn events_when_host_answered_since_the_last_stops_should_not_give_up() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    let events = client.events();
    for _ in 0..2 {
        let _pending = client.request(|request_id| {
            MessageToHost::ClassifyRequest(ClassifyRequest {
                request_id,
                path: "C:/a.cs".to_owned(),
                version: 1,
                start: Utf16Offset::new(0),
                end: Utf16Offset::new(0),
                colorize_regular_expressions: true,
                colorize_json: true,
            })
        });
        let mut host = fake_host.next_start().expect("each message after a stop starts a new host");
        host.send_ready().expect("the client reads the host's messages");
        host.receive().expect("the client sends the request");
        host.exit();
        fake_host.next_stop(&events).expect("the client notices the stop");
    }
    let answered = client.request(|request_id| {
        MessageToHost::ClassifyRequest(ClassifyRequest {
            request_id,
            path: "C:/a.cs".to_owned(),
            version: 1,
            start: Utf16Offset::new(0),
            end: Utf16Offset::new(0),
            colorize_regular_expressions: true,
            colorize_json: true,
        })
    });
    let mut answering_host = fake_host.next_start().expect("the next message starts a new host");
    answering_host.send_ready().expect("the client reads the host's messages");
    answering_host.receive().expect("the client sends the request");
    answering_host
        .send(&MessageFromHost::ClassifyResponse(ClassifyResponse { request_id: answered.request_id(), outcome: ClassifyOutcome::Cancelled }))
        .expect("the client reads the host's messages");
    fake_host.wait_for(answered).expect("the client resolves the answered request").expect("the host answered the request");
    answering_host.exit();

    // Act
    let event = fake_host.next_stop(&events);

    // Assert
    assert!(matches!(event, Some(LanguageHostEvent::Stopped { is_given_up: false, .. })), "unexpected event: {event:?}");
}

#[test]
fn open_workspace_when_client_gave_up_should_start_a_new_host() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    let events = client.events();
    let solution_path = env::temp_dir().join("Sample.slnx");
    for _ in 0..3 {
        let _pending = client.request(|request_id| {
            MessageToHost::ClassifyRequest(ClassifyRequest {
                request_id,
                path: "C:/a.cs".to_owned(),
                version: 1,
                start: Utf16Offset::new(0),
                end: Utf16Offset::new(0),
                colorize_regular_expressions: true,
                colorize_json: true,
            })
        });
        let mut host = fake_host.next_start().expect("each message after a stop starts a new host");
        host.send_ready().expect("the client reads the host's messages");
        host.receive().expect("the client sends the request");
        host.exit();
        fake_host.next_stop(&events).expect("the client notices the stop");
    }

    // Act
    let pending = client.open_workspace(&solution_path, persons_clearance());

    // Assert
    let mut host = fake_host.next_start().expect("opening the workspace again starts a new host");
    host.send_ready().expect("the client reads the host's messages");
    let message = host.receive_until(|message| matches!(message, MessageToHost::OpenWorkspaceRequest(_)));
    assert!(
        matches!(&message, Some(MessageToHost::OpenWorkspaceRequest(request)) if request.request_id == pending.request_id() && request.solution_path == solution_path.to_string_lossy()),
        "received: {message:?}"
    );
}

#[test]
fn drop_when_last_clone_is_dropped_should_stop_the_host() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    let remaining_client = client.clone();
    let opened = client.open_workspace(&env::temp_dir().join("Sample.slnx"), persons_clearance());
    let mut host = fake_host.next_start().expect("the first message starts a host");
    host.send_ready().expect("the client reads the host's messages");
    host.receive().expect("the client opens the workspace");
    drop(client);
    remaining_client.close_workspace();
    host.receive().expect("a remaining clone still talks to the host");
    drop(opened);

    // Act
    drop(remaining_client);

    // Assert
    assert!(host.wait_until_closed(), "the host is stopped when the last clone is dropped");
}

#[test]
fn events_when_called_on_clones_should_share_the_events() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    let clone = LanguageHostClient::clone(&client);
    let _opened = clone.open_workspace(&env::temp_dir().join("Sample.slnx"), persons_clearance());
    let mut host = fake_host.next_start().expect("the first message starts a host");
    host.send_ready().expect("the client reads the host's messages");

    // Act
    let event = fake_host.wait_for(client.events().recv());

    // Assert
    assert_eq!(event, Some(Ok(LanguageHostEvent::Started)));
}

#[test]
fn request_when_completion_answers_arrive_interleaved_with_others_should_match_each_to_its_request() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    let path = || "C:/a.cs".to_owned();
    let completion = client.request(|request_id| {
        MessageToHost::CompletionRequest(CompletionRequest {
            request_id,
            path: path(),
            version: 1,
            position: Utf16Offset::new(2),
            trigger: CompletionTrigger::Typed { character: '.' },
            input: None,
        })
    });
    let classification = client.request(|request_id| {
        MessageToHost::ClassifyRequest(ClassifyRequest {
            request_id,
            path: path(),
            version: 1,
            start: Utf16Offset::new(0),
            end: Utf16Offset::new(2),
            colorize_regular_expressions: true,
            colorize_json: true,
        })
    });
    let description =
        client.request(|request_id| MessageToHost::CompletionDescriptionRequest(CompletionDescriptionRequest { request_id, path: path(), entry_id: 3 }));
    let commit = client.request(|request_id| {
        MessageToHost::CompletionCommitRequest(CompletionCommitRequest { request_id, path: path(), version: 1, entry_id: 3, commit_character: None })
    });
    let completion_response = MessageFromHost::CompletionResponse(CompletionResponse {
        request_id: completion.request_id(),
        outcome: CompletionOutcome::Failed { message: "completion".to_owned() },
    });
    let classify_response = MessageFromHost::ClassifyResponse(ClassifyResponse {
        request_id: classification.request_id(),
        outcome: ClassifyOutcome::Failed { message: "classify".to_owned() },
    });
    let description_response = MessageFromHost::CompletionDescriptionResponse(CompletionDescriptionResponse {
        request_id: description.request_id(),
        outcome: CompletionDescriptionOutcome::Failed { message: "description".to_owned() },
    });
    let commit_response = MessageFromHost::CompletionCommitResponse(CompletionCommitResponse {
        request_id: commit.request_id(),
        outcome: CompletionCommitOutcome::Failed { message: "commit".to_owned() },
    });
    let mut host = fake_host.next_start().expect("the first message starts a host");
    host.send_ready().expect("the client reads the host's messages");
    for _ in 0..4 {
        host.receive().expect("the client sends every request");
    }
    for response in [&commit_response, &classify_response, &completion_response, &description_response] {
        host.send(response).expect("the client reads the host's messages");
    }

    // Act
    let results = fake_host.wait_for(async { (completion.await, classification.await, description.await, commit.await) });

    // Assert
    assert_eq!(results, Some((Ok(completion_response), Ok(classify_response), Ok(description_response), Ok(commit_response))));
}

#[test]
fn request_when_pending_completion_requests_are_dropped_should_cancel_each_at_the_host() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    let completion = client.request(|request_id| {
        MessageToHost::CompletionRequest(CompletionRequest {
            request_id,
            path: "C:/a.cs".to_owned(),
            version: 1,
            position: Utf16Offset::new(0),
            trigger: CompletionTrigger::Invoked,
            input: None,
        })
    });
    let description = client.request(|request_id| {
        MessageToHost::CompletionDescriptionRequest(CompletionDescriptionRequest { request_id, path: "C:/a.cs".to_owned(), entry_id: 1 })
    });
    let commit = client.request(|request_id| {
        MessageToHost::CompletionCommitRequest(CompletionCommitRequest {
            request_id,
            path: "C:/a.cs".to_owned(),
            version: 1,
            entry_id: 1,
            commit_character: Some('('),
        })
    });
    let request_ids = [completion.request_id(), description.request_id(), commit.request_id()];
    let mut host = fake_host.next_start().expect("the first message starts a host");
    host.send_ready().expect("the client reads the host's messages");
    for _ in 0..3 {
        host.receive().expect("the client sends every request");
    }

    // Act
    drop((completion, description, commit));

    // Assert
    let cancellations = [host.receive(), host.receive(), host.receive()];
    assert_eq!(cancellations, request_ids.map(|request_id| Some(MessageToHost::CancelRequestNotification(CancelRequestNotification { request_id }))));
}

#[test]
fn request_when_host_stops_before_answering_completion_requests_should_fail_each_with_host_failed() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    let completion = client.request(|request_id| {
        MessageToHost::CompletionRequest(CompletionRequest {
            request_id,
            path: "C:/a.cs".to_owned(),
            version: 1,
            position: Utf16Offset::new(0),
            trigger: CompletionTrigger::Invoked,
            input: None,
        })
    });
    let description = client.request(|request_id| {
        MessageToHost::CompletionDescriptionRequest(CompletionDescriptionRequest { request_id, path: "C:/a.cs".to_owned(), entry_id: 1 })
    });
    let commit = client.request(|request_id| {
        MessageToHost::CompletionCommitRequest(CompletionCommitRequest {
            request_id,
            path: "C:/a.cs".to_owned(),
            version: 1,
            entry_id: 1,
            commit_character: None,
        })
    });
    let mut host = fake_host.next_start().expect("the first message starts a host");
    host.send_ready().expect("the client reads the host's messages");
    for _ in 0..3 {
        host.receive().expect("the client sends every request");
    }
    host.exit();

    // Act
    let results = fake_host.wait_for(async { [completion.await, description.await, commit.await] });

    // Assert
    let results = results.expect("every request ends when the host stops");
    assert!(results.iter().all(|result| matches!(result, Err(WorkspaceError::HostFailed { .. }))), "unexpected results: {results:?}");
}

#[test]
fn request_when_completion_answer_arrives_after_its_request_was_dropped_should_give_the_next_request_only_its_own_answer() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    let dropped = client.request(|request_id| {
        MessageToHost::CompletionRequest(CompletionRequest {
            request_id,
            path: "C:/a.cs".to_owned(),
            version: 1,
            position: Utf16Offset::new(0),
            trigger: CompletionTrigger::Invoked,
            input: None,
        })
    });
    let dropped_id = dropped.request_id();
    let mut host = fake_host.next_start().expect("the first message starts a host");
    host.send_ready().expect("the client reads the host's messages");
    host.receive().expect("the client sends the first request");
    drop(dropped);
    host.receive().expect("the client cancels the first request");
    let next = client.request(|request_id| {
        MessageToHost::CompletionRequest(CompletionRequest {
            request_id,
            path: "C:/a.cs".to_owned(),
            version: 2,
            position: Utf16Offset::new(1),
            trigger: CompletionTrigger::Typed { character: 'a' },
            input: None,
        })
    });
    host.receive().expect("the client sends the next request");
    let late_response = MessageFromHost::CompletionResponse(CompletionResponse { request_id: dropped_id, outcome: CompletionOutcome::Cancelled });
    let next_response = MessageFromHost::CompletionResponse(CompletionResponse {
        request_id: next.request_id(),
        outcome: CompletionOutcome::Failed { message: "next".to_owned() },
    });
    host.send(&late_response).expect("the client reads the host's messages");
    host.send(&next_response).expect("the client reads the host's messages");

    // Act
    let result = fake_host.wait_for(next);

    // Assert
    assert_eq!(result, Some(Ok(next_response)));
}

#[test]
fn request_when_host_fails_to_start_should_fail_each_completion_request() {
    // Arrange
    let requests: [fn(RequestId) -> MessageToHost; 3] = [
        |request_id| {
            MessageToHost::CompletionRequest(CompletionRequest {
                request_id,
                path: "C:/a.cs".to_owned(),
                version: 1,
                position: Utf16Offset::new(0),
                trigger: CompletionTrigger::Invoked,
                input: None,
            })
        },
        |request_id| MessageToHost::CompletionDescriptionRequest(CompletionDescriptionRequest { request_id, path: "C:/a.cs".to_owned(), entry_id: 1 }),
        |request_id| {
            MessageToHost::CompletionCommitRequest(CompletionCommitRequest {
                request_id,
                path: "C:/a.cs".to_owned(),
                version: 1,
                entry_id: 1,
                commit_character: None,
            })
        },
    ];

    for make in requests {
        let fake_host = FakeLanguageHost::default();
        fake_host.fail_next_starts(1);
        let client = fake_host.client();

        // Act
        let result = fake_host.wait_for(client.request(make));

        // Assert
        assert!(matches!(result, Some(Err(WorkspaceError::HostFailed { .. } | WorkspaceError::HostStartFailed { .. }))), "unexpected result: {result:?}");
    }
}

/// Covers FILEOP-192: the host knows of the new file before it gets its text, so the document is in its project from the start.
#[test]
fn add_source_files_when_the_document_is_opened_next_should_tell_the_host_first() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    let (project, file) = (env::temp_dir().join("Sample.csproj"), env::temp_dir().join("Order.cs"));
    let _workspace = client.open_workspace(&env::temp_dir().join("Sample.slnx"), persons_clearance());

    // Act
    client.add_source_files(&project, slice::from_ref(&file));
    client.open_document(&file, &TextSnapshot::new("class Order;", TextVersion::default()));

    // Assert
    let mut host = fake_host.next_start().expect("the first message starts a host");
    host.send_ready().expect("the client reads the host's messages");
    host.receive_until(|message| matches!(message, MessageToHost::DocumentOpenedNotification(_))).expect("the document is opened");
    let expected = SourceFilesAddedNotification { project_path: project.to_string_lossy().into_owned(), paths: vec![file.to_string_lossy().into_owned()] };
    let is_told_first = matches!(
        host.received(),
        [.., MessageToHost::SourceFilesAddedNotification(added), MessageToHost::DocumentOpenedNotification(_)] if *added == expected
    );
    assert!(is_told_first, "{host:?}");
}

/// A host that starts later reads the projects from the disk, where the files are, so nothing has to be kept for it and none is started.
#[test]
fn add_source_files_when_no_host_is_running_should_not_start_one() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();

    // Act
    client.add_source_files(&env::temp_dir().join("Sample.csproj"), &[env::temp_dir().join("Order.cs")]);

    // Assert
    let _workspace = client.open_workspace(&env::temp_dir().join("Sample.slnx"), persons_clearance());
    let mut host = fake_host.next_start().expect("opening the workspace starts a host");
    host.send_ready().expect("the client reads the host's messages");
    assert!(matches!(host.receive(), Some(MessageToHost::OpenWorkspaceRequest(_))), "{host:?}");
}

/// Returns the paths of `count` files in the temporary folder, none of which is there, and how the protocol names them.
fn changed_files(count: usize) -> (Vec<PathBuf>, Vec<String>) {
    let paths: Vec<PathBuf> = (0..count).map(|number| env::temp_dir().join(format!("File{number}.cs"))).collect();
    let names = paths.iter().map(|path| path.to_string_lossy().into_owned()).collect();
    (paths, names)
}

/// Covers DIAG-044: 1,000 paths go in one message, and more in several, each path once and in the order given.
#[test]
fn tell_of_changed_files_when_there_are_many_should_send_at_most_a_thousand_in_one_message() {
    for (count, expected) in [(1, vec![1]), (1_000, vec![1_000]), (1_001, vec![1_000, 1]), (2_500, vec![1_000, 1_000, 500])] {
        // Arrange
        let fake_host = FakeLanguageHost::default();
        let client = fake_host.client();
        let mut host = fake_host.start_with_workspace(&client).expect("the host starts");
        let (paths, names) = changed_files(count);

        // Act
        client.tell_of_changed_files(&paths);

        // Assert
        let told = host.told_changes(&client).expect("the client's messages arrive");
        assert_eq!(told.iter().map(Vec::len).collect::<Vec<_>>(), expected, "{count} files");
        assert_eq!(told.concat(), names, "{count} files");
    }
}

/// Covers DIAG-044: a path that is there twice is named once, and one that is not absolute is left out.
#[test]
fn tell_of_changed_files_when_paths_are_repeated_or_relative_should_name_each_absolute_one_once() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    let mut host = fake_host.start_with_workspace(&client).expect("the host starts");
    let (paths, names) = changed_files(2);
    let [first, second] = paths.as_slice() else { panic!("two files were asked for") };

    // Act
    client.tell_of_changed_files(&[second.clone(), PathBuf::from("Order.cs"), first.clone(), PathBuf::new(), second.clone(), first.clone()]);

    // Assert
    assert_eq!(host.told_changes(&client), Some(vec![names.into_iter().rev().collect()]));
}

/// Covers DIAG-044: more than a thousand paths of which many are the same are counted without the repeated ones.
#[test]
fn tell_of_changed_files_when_only_repeated_paths_exceed_the_limit_should_send_one_message() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    let mut host = fake_host.start_with_workspace(&client).expect("the host starts");
    let (paths, names) = changed_files(600);

    // Act
    client.tell_of_changed_files(&[paths.clone(), paths].concat());

    // Assert
    assert_eq!(host.told_changes(&client), Some(vec![names]));
}

/// Covers DIAG-044: no message is sent when no path is left to name.
#[test]
fn tell_of_changed_files_when_there_is_nothing_to_name_should_send_nothing() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    let mut host = fake_host.start_with_workspace(&client).expect("the host starts");

    // Act
    client.tell_of_changed_files(&[]);
    client.tell_of_changed_files(&[PathBuf::from("Order.cs")]);

    // Assert
    assert_eq!(host.told_changes(&client), Some(Vec::new()));
}

/// Covers DIAG-016: the host has the text of an open document from the editor. Once the document is closed, its file counts, and a change of it is told.
#[test]
fn tell_of_changed_files_when_a_document_is_open_should_leave_it_out_until_it_is_closed() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    let mut host = fake_host.start_with_workspace(&client).expect("the host starts");
    let (paths, names) = changed_files(2);
    let [open, closed] = paths.as_slice() else { panic!("two files were asked for") };
    client.open_document(open, &TextSnapshot::new("class Order;", TextVersion::default()));

    // Act
    client.tell_of_changed_files(slice::from_ref(open));
    client.tell_of_changed_files(&[open.clone(), closed.clone()]);
    let while_open = host.told_changes(&client);
    client.close_document(open);
    client.tell_of_changed_files(slice::from_ref(open));

    // Assert
    let [open_name, closed_name] = names.as_slice() else { panic!("two files were asked for") };
    assert_eq!(while_open, Some(vec![vec![closed_name.clone()]]));
    assert_eq!(host.told_changes(&client), Some(vec![vec![open_name.clone()]]));
}

/// Covers DIAG-015 and DIAG-016: a host that has not announced itself yet, and loads the solution then, is told once it listens, after it was told of the
/// solution. Nothing waits for it.
#[test]
fn tell_of_changed_files_when_the_host_has_not_announced_itself_should_return_and_tell_it_later() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    let _workspace = client.open_workspace(&env::temp_dir().join("Sample.slnx"), persons_clearance());
    let mut host = fake_host.next_start().expect("the first message starts a host");
    let (paths, names) = changed_files(3_000);
    let (returned_sender, returned) = async_channel::bounded(1);
    let caller = client.clone();

    // Act
    thread::spawn(move || {
        caller.tell_of_changed_files(&paths);
        returned_sender.send_blocking(())
    });
    let has_returned = fake_host.wait_for(returned.recv()).is_some_and(|received| received.is_ok());

    // Assert
    assert!(has_returned, "telling waits for the host");
    host.send_ready().expect("the client reads the host's messages");
    assert_eq!(host.told_changes(&client).map(|told| told.concat()), Some(names));
    assert!(matches!(host.received().first(), Some(MessageToHost::OpenWorkspaceRequest(_))), "the solution comes first");
}

/// Covers DIAG-016: without a running host nothing is told, none is started, and nothing is kept for the next one, which reads all files anew.
#[test]
fn tell_of_changed_files_when_no_host_is_running_should_start_none_and_keep_nothing() {
    for has_stopped in [false, true] {
        // Arrange
        let fake_host = FakeLanguageHost::default();
        let client = fake_host.client();
        let events = client.events();
        if has_stopped {
            fake_host.start_with_workspace(&client).expect("the host starts").exit();
            fake_host.next_stop(&events).expect("the client notices the stop");
        }

        // Act
        client.tell_of_changed_files(&changed_files(2).0);
        let is_started = fake_host.try_next_start().is_some();
        let mut host = fake_host.start_with_workspace(&client).expect("opening the workspace starts a host");

        // Assert
        assert!(!is_started, "has stopped before: {has_stopped}");
        assert_eq!(host.told_changes(&client), Some(Vec::new()), "has stopped before: {has_stopped}");
    }
}

/// Covers DIAG-016: the cancellation of a request that a host was started for, which has stopped by then, starts no other host.
#[test]
fn request_when_it_is_dropped_before_its_host_stops_should_start_no_other_host() {
    // Arrange
    let (start_sender, starts) = mpsc::channel();
    let (gate, opened_gate) = mpsc::channel::<()>();
    let opened_gate = Mutex::new(opened_gate);
    let client = LanguageHostClient::with_connection(move || {
        let _is_counted = start_sender.send(()).is_ok();
        let _is_open = opened_gate.lock().recv().is_ok();
        Err(WorkspaceError::HostFailed { reason: "the host stops at once".to_owned() })
    });
    let request = client.open_workspace(&env::temp_dir().join("Sample.slnx"), persons_clearance());

    // Act
    drop(request);
    drop(gate);
    drop(client);

    // Assert
    assert_eq!(starts.iter().count(), 1);
}

/// Returns the identifier of the evaluation request that `message` is, if it is one for `project` alone.
fn evaluation_request_for(message: Option<MessageToHost>, project: &Path) -> Option<RequestId> {
    if let Some(MessageToHost::EvaluateProjectsRequest(request)) = message
        && request.project_paths == [project.to_string_lossy()]
    {
        Some(request.request_id)
    } else {
        None
    }
}

/// Covers FILEOP-012 and FILEOP-194: one project is read again by the host that is running, not all of them by a new one.
#[test]
fn evaluate_project_when_the_host_answers_should_resolve_with_what_it_found() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    let project = env::temp_dir().join("Sample.csproj");
    let evaluated = ProjectEvaluationOutcome::Evaluated { project: Box::new(project_of(&[&env::temp_dir().join("Order.cs")])) };

    // Act
    let pending = client.evaluate_project(&env::temp_dir().join("Sample.slnx"), &project, persons_clearance());

    // Assert
    let mut host = fake_host.next_start().expect("the first message starts a host");
    host.send_ready().expect("the client reads the host's messages");
    let request_id = evaluation_request_for(host.receive(), &project).expect("the request names the project alone");
    let notification = ProjectEvaluatedNotification { request_id, project_path: project.to_string_lossy().into_owned(), outcome: evaluated.clone() };
    host.send(&MessageFromHost::ProjectEvaluatedNotification(notification)).expect("the client reads the host's messages");
    host.send(&MessageFromHost::EvaluateProjectsResponse(EvaluateProjectsResponse { request_id, completion: EvaluationCompletion::Completed }))
        .expect("the client reads the host's messages");
    assert_eq!(fake_host.wait_for(pending), Some(Ok(evaluated)));
}

#[test]
fn evaluate_project_when_the_host_fails_or_stops_should_return_an_error() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    let project = env::temp_dir().join("Sample.csproj");
    let failed = client.evaluate_project(&env::temp_dir().join("Sample.slnx"), &project, persons_clearance());
    let stopped = client.evaluate_project(&env::temp_dir().join("Sample.slnx"), &project, persons_clearance());
    let mut host = fake_host.next_start().expect("the first message starts a host");
    host.send_ready().expect("the client reads the host's messages");
    let request_id = evaluation_request_for(host.receive(), &project).expect("the request names the project alone");

    // Act
    let completion = EvaluationCompletion::Failed { message: "no SDK was found".to_owned() };
    host.send(&MessageFromHost::EvaluateProjectsResponse(EvaluateProjectsResponse { request_id, completion })).expect("the client reads the host's messages");
    let failed_result = fake_host.wait_for(failed);
    host.exit();
    let stopped_result = fake_host.wait_for(stopped);

    // Assert
    assert!(matches!(&failed_result, Some(Err(error)) if error.to_string().contains("no SDK was found")), "{failed_result:?}");
    assert!(matches!(stopped_result, Some(Err(_))), "{stopped_result:?}");
}

#[test]
fn evaluate_project_when_the_pending_result_is_dropped_should_cancel_it_at_the_host() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    let project = env::temp_dir().join("Sample.csproj");
    let pending = client.evaluate_project(&env::temp_dir().join("Sample.slnx"), &project, persons_clearance());
    let mut host = fake_host.next_start().expect("the first message starts a host");
    host.send_ready().expect("the client reads the host's messages");
    let request_id = evaluation_request_for(host.receive(), &project).expect("the request names the project alone");

    // Act
    drop(pending);

    // Assert
    assert_eq!(host.receive(), Some(MessageToHost::CancelRequestNotification(CancelRequestNotification { request_id })));
}

/// Returns a gate and the clearance it gave Rustide itself for `work`, after which an agent has written a file of the build.
fn outdated_clearance(work: EvaluationWork) -> (EvaluationGate, EvaluationClearance) {
    let gate = EvaluationGate::default();
    let clearance = gate.decide(EvaluationCause::Rustide, work).expect("no agent has written anything yet");
    write_build_file(&gate);
    (gate, clearance)
}

/// Notes at `gate` that an agent has written a file of the build.
fn write_build_file(gate: &EvaluationGate) {
    drop(gate.begin_writing(AgentChange::of_files([env::temp_dir().join("Directory.Build.props")])));
}

/// Covers MCPOPTIONS-065 and MCPOPTIONS-066: the clearance is asked once more right before the host is told, so nothing slips through while a host starts.
#[test]
fn open_workspace_when_the_clearance_holds_no_longer_should_fail_and_tell_that_the_workspace_waits() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    let events = client.events();
    let (_gate, clearance) = outdated_clearance(EvaluationWork::Load);

    // Act
    let pending = client.open_workspace(&env::temp_dir().join("Sample.slnx"), clearance);

    // Assert
    let mut host = fake_host.next_start().expect("the first message starts a host");
    host.send_ready().expect("the client reads the host's messages");
    assert_eq!(fake_host.wait_for(pending), Some(Err(WorkspaceError::NotCleared(EvaluationRefusal::Waits))));
    let has_told = iter::from_fn(|| fake_host.wait_for(events.recv()).and_then(Result::ok)).take(2).any(|event| event == LanguageHostEvent::WorkspaceWaits);
    assert!(has_told, "the listeners learn why nothing is loaded");
    let solution = client.open_workspace(&env::temp_dir().join("Next.slnx"), persons_clearance());
    let is_the_next_one = matches!(host.receive(), Some(MessageToHost::OpenWorkspaceRequest(request)) if request.request_id == solution.request_id());
    assert!(is_the_next_one, "the first message that the host gets is the one that was cleared");
}

/// Covers MCPOPTIONS-065 and MCPOPTIONS-066.
#[test]
fn evaluate_project_when_the_clearance_holds_no_longer_should_fail_without_telling_the_host() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    let project = env::temp_dir().join("Sample.csproj");
    let (_gate, clearance) = outdated_clearance(EvaluationWork::Project(project.clone()));

    // Act
    let pending = client.evaluate_project(&env::temp_dir().join("Sample.slnx"), &project, clearance);

    // Assert
    let _host = fake_host.next_start().expect("the first message starts a host");
    assert_eq!(fake_host.wait_for(pending), Some(Err(WorkspaceError::NotCleared(EvaluationRefusal::Waits))));
}

/// Covers MCPOPTIONS-066: a way that does not ask is closed.
#[test]
fn request_when_the_message_has_projects_evaluated_should_fail() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    let solution_path = env::temp_dir().join("Sample.slnx").to_string_lossy().into_owned();

    // Act
    let pending = client.request(|request_id| {
        MessageToHost::OpenWorkspaceRequest(OpenWorkspaceRequest {
            request_id,
            solution_path,
            configuration: None,
            platform: None,
            unloaded_project_paths: Vec::new(),
        })
    });

    // Assert
    let _host = fake_host.next_start().expect("the first message starts a host");
    assert_eq!(fake_host.wait_for(pending), Some(Err(WorkspaceError::NotCleared(EvaluationRefusal::Waits))));
}

/// Covers MCPOPTIONS-065: a host that stopped is started again by itself, which must not run what an agent has written since, not even when a person had
/// opened the solution.
#[test]
fn request_when_an_agent_wrote_a_build_file_before_the_host_stopped_should_start_a_new_host_without_the_workspace() {
    // Arrange
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    let events = client.events();
    let gate = EvaluationGate::default();
    let clearance = gate.decide(EvaluationCause::Person, EvaluationWork::Load).expect("a person may always");
    let path = env::temp_dir().join("Shelf.cs");
    let _opened = client.open_workspace(&env::temp_dir().join("Sample.slnx"), clearance);
    client.open_document(&path, &TextSnapshot::new("class Shelf { }", TextVersion::new(1)));
    let mut first_host = fake_host.next_start().expect("the first message starts a host");
    first_host.send_ready().expect("the client reads the host's messages");
    first_host.receive_until(|message| matches!(message, MessageToHost::DocumentOpenedNotification(_))).expect("the client opens the document");
    write_build_file(&gate);
    first_host.exit();
    fake_host.next_stop(&events).expect("the client notices the stop");

    // Act
    client.change_document(
        &path,
        &TextSnapshot::new("class Shelf {  }", TextVersion::new(2)),
        vec![DocumentChange { start: Utf16Offset::new(13), end: Utf16Offset::new(13), text: " ".to_owned() }],
    );
    let _pending = client.request(|request_id| {
        MessageToHost::ClassifyRequest(ClassifyRequest {
            request_id,
            path: path.to_string_lossy().into_owned(),
            version: 2,
            start: Utf16Offset::new(0),
            end: Utf16Offset::new(16),
            colorize_regular_expressions: true,
            colorize_json: true,
        })
    });

    // Assert
    let mut second_host = fake_host.next_start().expect("the request starts a new host");
    second_host.send_ready().expect("the client reads the host's messages");
    second_host.receive_until(|message| matches!(message, MessageToHost::ClassifyRequest(_))).expect("the client asks its question");
    let has_loaded = second_host.received().iter().any(|message| matches!(message, MessageToHost::OpenWorkspaceRequest(_)));
    assert!(!has_loaded, "{:?}", second_host.received());
    let has_told = iter::from_fn(|| fake_host.wait_for(events.recv()).and_then(Result::ok)).take(2).any(|event| event == LanguageHostEvent::WorkspaceWaits);
    assert!(has_told, "the listeners learn why the language services are missing");
}

/// Covers PROJPROP-021: the request names the project, the configurations and the properties, and its answer ends it.
#[test]
fn project_properties_when_the_host_answers_should_return_the_answer() {
    // Arrange
    let fake = FakeLanguageHost::default();
    let client = fake.client();
    let mut host = fake.start_with_workspace(&client).expect("the host starts");
    let project = env::temp_dir().join("River.Gate.csproj");
    let pair = ConfigurationPair { configuration: "Debug".to_owned(), platform: "AnyCPU".to_owned() };

    // Act
    let pending = client.project_properties(&project, &project, (vec![pair.clone()], vec!["Nullable".to_owned()]), persons_clearance());
    let request = host.receive_until(|message| matches!(message, MessageToHost::ProjectPropertiesRequest(_)));
    let Some(MessageToHost::ProjectPropertiesRequest(request)) = request else { panic!("no request came") };
    let answer = MessageFromHost::ProjectPropertiesResponse(ProjectPropertiesResponse {
        request_id: request.request_id,
        outcome: ProjectPropertiesOutcome::Failed { message: "no SDK".to_owned() },
    });
    host.send(&answer).expect("the client reads");
    let received = fake.wait_for(pending).expect("the answer comes in time");

    // Assert
    assert_eq!((request.project_path, request.pairs, request.names), (project.to_string_lossy().into_owned(), vec![pair], vec!["Nullable".to_owned()]));
    assert_eq!(received.expect("the request was answered"), answer);
}
