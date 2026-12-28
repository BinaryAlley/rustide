//! Integration tests for [`LanguageKnowledge`].

use std::{
    cell::Cell,
    env,
    rc::Rc,
    thread,
    time::{Duration, Instant},
};

use gpui::{Subscription, TestAppContext};
use rustide_host_protocol::{EvaluationCompletion, LanguageKnowledgeChangedNotification, MessageFromHost, MessageToHost, OpenWorkspaceResponse, RequestId};
use rustide_text::{TextSnapshot, TextVersion};
use rustide_user_interface::{LanguageHost, LanguageKnowledge, StatusMessage, fixtures::expect_other_threads};
use rustide_workspace::fixtures::{FakeHostProcess, FakeLanguageHost, persons_clearance};

/// How long to wait for something the application should do. It only guards against a test hanging, also on a machine that is busy with other work; no
/// test asserts how long anything takes.
const WAIT_LIMIT: Duration = Duration::from_secs(120);

/// Counts how often observers of the global are told something from now on, for as long as the subscription is kept.
fn count_changes(context: &TestAppContext) -> (Rc<Cell<usize>>, Subscription) {
    let count = Rc::new(Cell::new(0));
    let told = Rc::clone(&count);
    let subscription = context.update(|app| app.observe_global::<LanguageKnowledge>(move |_| told.set(told.get() + 1)));
    context.run_until_parked();
    count.set(0);
    (count, subscription)
}

/// Lets the application work until `count` is no longer 0, and returns whether that happened.
fn wait_for_change(context: &TestAppContext, count: &Cell<usize>) -> bool {
    let deadline = Instant::now() + WAIT_LIMIT;
    while Instant::now() < deadline {
        context.run_until_parked();
        if count.get() > 0 {
            return true;
        }
        thread::park_timeout(Duration::from_millis(5));
    }
    false
}

/// Takes the next host that was started, and returns it with the request to load the solution that it was sent; `None` when there is no such host or request.
fn take_load_request(fake_host: &FakeLanguageHost) -> Option<(FakeHostProcess, RequestId)> {
    let mut host = fake_host.next_start()?;
    host.send_ready().ok()?;
    let Some(MessageToHost::OpenWorkspaceRequest(request)) = host.receive_until(|message| matches!(message, MessageToHost::OpenWorkspaceRequest(_))) else {
        return None;
    };
    Some((host, request.request_id))
}

/// Returns the answer to the request `request_id` to load a solution, which was loaded.
const fn loaded(request_id: RequestId) -> MessageFromHost {
    MessageFromHost::OpenWorkspaceResponse(OpenWorkspaceResponse { request_id, completion: EvaluationCompletion::Completed })
}

/// What the host says when it knows more than before.
const KNOWS_MORE: MessageFromHost = MessageFromHost::LanguageKnowledgeChangedNotification(LanguageKnowledgeChangedNotification {});

/// Covers SYNTAX-083.
#[test]
fn mark_changed_when_called_should_tell_whoever_observes_it() {
    // Arrange
    let context = TestAppContext::single();
    let (count, _subscription) = count_changes(&context);

    // Act
    context.update(LanguageKnowledge::mark_changed);

    // Assert
    context.run_until_parked();
    assert!(count.get() > 0, "nobody was told");
}

/// Covers SYNTAX-083: every time the host says that it knows more, whoever shows something of it is told, and the end of a load alone says nothing.
#[test]
fn set_when_the_host_says_that_it_knows_more_should_tell_whoever_observes_it_each_time() {
    // Arrange
    let context = TestAppContext::single();
    let fake_host = FakeLanguageHost::default();
    expect_other_threads(&context);
    context.update(|app| app.set_global(StatusMessage::default()));
    let (count, _subscription) = count_changes(&context);

    // Act
    context.update(|app| LanguageHost::set(app, fake_host.client()));

    // Assert
    let client = context.read(LanguageHost::client).expect("a host was set");
    let pending = client.open_workspace(&env::temp_dir().join("Sample.slnx"), persons_clearance());
    let (mut host, request_id) = take_load_request(&fake_host).expect("the host is asked to load the solution");
    host.send(&loaded(request_id)).expect("the client reads the host's messages");
    assert!(matches!(fake_host.wait_for(pending), Some(Ok(_))), "the answer did not arrive");
    context.run_until_parked();
    assert_eq!(count.get(), 0, "the host has not said that it knows more");
    for time in 1..=2 {
        count.set(0);
        host.send(&KNOWS_MORE).expect("the client reads the host's messages");
        assert!(wait_for_change(&context, &count), "nobody was told, time {time}");
    }
}

/// Covers SYNTAX-083: a host that was started again knows nothing until it has loaded the solution again, which it does by itself. Documents that were
/// classified in between would keep the colors of loose files otherwise.
#[test]
fn set_when_a_new_host_says_that_it_knows_more_should_tell_whoever_observes_it() {
    // Arrange
    let context = TestAppContext::single();
    let fake_host = FakeLanguageHost::default();
    expect_other_threads(&context);
    context.update(|app| app.set_global(StatusMessage::default()));
    let (count, _subscription) = count_changes(&context);

    // Act
    context.update(|app| LanguageHost::set(app, fake_host.client()));

    // Assert
    let client = context.read(LanguageHost::client).expect("a host was set");
    let pending = client.open_workspace(&env::temp_dir().join("Sample.slnx"), persons_clearance());
    let (first_host, _) = take_load_request(&fake_host).expect("the host is asked to load the solution");
    first_host.exit();
    assert!(matches!(fake_host.wait_for(pending), Some(Err(_))), "the stop was not noticed");
    client.open_document(&env::temp_dir().join("Shelf.cs"), &TextSnapshot::new("class Shelf;", TextVersion::new(1)));
    let (mut second_host, _) = take_load_request(&fake_host).expect("the new host is asked to load the solution too");
    context.run_until_parked();
    assert_eq!(context.read(LanguageKnowledge::change_count), 0, "nothing more is known while the solution is being loaded");
    second_host.send(&KNOWS_MORE).expect("the client reads the host's messages");
    assert!(wait_for_change(&context, &count), "nobody was told");
}

/// Covers RENAME-004: the solution is missing from the moment a new host is told to load it again until it has, or until that host stops too.
#[test]
fn lacks_solution_when_a_new_host_loads_it_again_should_say_so_until_that_ends() {
    for is_stopped in [false, true] {
        // Arrange
        let context = TestAppContext::single();
        let fake_host = FakeLanguageHost::default();
        expect_other_threads(&context);
        context.update(|app| app.set_global(StatusMessage::default()));
        context.update(|app| LanguageHost::set(app, fake_host.client()));
        let client = context.read(LanguageHost::client).expect("a host was set");
        let pending = client.open_workspace(&env::temp_dir().join("Sample.slnx"), persons_clearance());
        let (first_host, _) = take_load_request(&fake_host).expect("the host is asked to load the solution");
        first_host.exit();
        assert!(matches!(fake_host.wait_for(pending), Some(Err(_))), "the stop was not noticed");
        let before = context.read(LanguageKnowledge::lacks_solution);
        let (count, _subscription) = count_changes(&context);

        // Act
        client.open_document(&env::temp_dir().join("Shelf.cs"), &TextSnapshot::new("class Shelf;", TextVersion::new(1)));
        let (mut second_host, request_id) = take_load_request(&fake_host).expect("the new host is asked to load the solution too");
        let has_told_start = wait_for_change(&context, &count);
        let while_loading = context.read(|app| (LanguageKnowledge::lacks_solution(app), LanguageKnowledge::is_loading(app)));
        count.set(0);
        if is_stopped {
            second_host.exit();
        } else {
            second_host.send(&loaded(request_id)).expect("the client reads the host's messages");
        }
        let has_told_end = wait_for_change(&context, &count);

        // Assert
        assert!(!before);
        assert!(has_told_start && has_told_end, "whoever observes it is told");
        assert_eq!(while_loading, (true, false), "what is shown from before stays");
        assert!(!context.read(LanguageKnowledge::lacks_solution), "stopped: {is_stopped}");
    }
}
