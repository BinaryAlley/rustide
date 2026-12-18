//! Integration tests for [`SolutionService`].

use std::{fs, path::PathBuf};

use gpui::{AppContext as _, Entity, TestAppContext};
use rustide_host_protocol::{MessageToHost, WorkspaceClosedNotification};
use rustide_user_interface::{LanguageHost, SolutionService, StatusMessage};
use rustide_workspace::{HostLaunchOptions, fixtures::FakeLanguageHost};

/// Returns a service whose language host cannot start.
fn service(context: &TestAppContext) -> Entity<SolutionService> {
    let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
    context.update(|app| app.new(|_| SolutionService::new(options)))
}

/// Opens `path` and waits until the service reports that `is_done` holds: the background load's events are awaited,
/// not polled.
fn open_and_wait(context: &mut TestAppContext, service: &Entity<SolutionService>, path: PathBuf, is_done: impl Fn(&SolutionService) -> bool + 'static) {
    let (signal, done) = async_channel::bounded::<()>(1);
    let subscription = context.update(|app| {
        app.observe(service, move |service, app| {
            if is_done(service.read(app)) {
                signal.close();
            }
        })
    });
    service.update(context, |service, service_context| service.open(path, service_context));
    context.executor().allow_parking();
    let outcome = context.foreground_executor().block_test(done.recv());
    assert!(matches!(outcome, Err(async_channel::RecvError)), "the signal is only ever closed");
    drop(subscription);
}

#[test]
fn open_when_solution_has_no_projects_should_show_its_tree_and_finish() {
    // Arrange
    let mut context = TestAppContext::single();
    let service = service(&context);
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Empty.slnx");
    fs::write(&path, "<Solution><Folder Name=\"/docs/\" /></Solution>").expect("the solution file can be written");

    // Act
    open_and_wait(&mut context, &service, path, |service| service.session().is_some() && !service.is_loading());

    // Assert
    let (tree, name) = context.read(|app| (service.read(app).tree(), service.read(app).session().map(|session| session.solution().name().to_owned())));
    assert_eq!(name.as_deref(), Some("Empty"));
    assert!(tree.is_some_and(|tree| tree.node_count() == 2));
    assert_eq!(context.read(StatusMessage::text).as_ref(), StatusMessage::READY);
}

#[test]
fn open_when_host_cannot_start_should_fail_the_projects_and_say_so() {
    // Arrange
    let mut context = TestAppContext::single();
    let service = service(&context);
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Sample.slnx");
    fs::write(&path, "<Solution><Project Path=\"A/A.csproj\" /></Solution>").expect("the solution file can be written");

    // Act
    open_and_wait(&mut context, &service, path, |service| service.session().is_some() && !service.is_loading());

    // Assert
    let tree = context.read(|app| service.read(app).tree()).expect("the solution file was read");
    let root_text = tree.node(tree.root()).map(|root| root.text().to_owned());
    assert_eq!(root_text.as_deref(), Some("Solution 'Sample' (0 of 1 projects)"));
    assert!(context.read(StatusMessage::text).contains("could not be loaded"));
}

#[test]
fn close_when_solution_is_open_should_forget_it() {
    // Arrange
    let mut context = TestAppContext::single();
    let service = service(&context);
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Empty.slnx");
    fs::write(&path, "<Solution />").expect("the solution file can be written");
    open_and_wait(&mut context, &service, path, |service| service.session().is_some());

    // Act
    service.update(&mut context, SolutionService::close);

    // Assert
    assert!(context.read(|app| service.read(app).session().is_none() && service.read(app).tree().is_none() && !service.read(app).is_loading()));
}

#[test]
fn open_when_a_language_host_is_set_should_open_the_solution_as_the_hosts_workspace() {
    // Arrange
    let mut context = TestAppContext::single();
    let fake_host = FakeLanguageHost::default();
    context.update(|app| LanguageHost::set(app, fake_host.client()));
    let service = service(&context);
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Empty.slnx");
    fs::write(&path, "<Solution />").expect("the solution file can be written");

    // Act
    open_and_wait(&mut context, &service, path.clone(), |service| service.session().is_some() && !service.is_loading());

    // Assert
    let mut host = fake_host.next_start().expect("opening the solution sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let message = host.receive_until(|message| matches!(message, MessageToHost::OpenWorkspaceRequest(_)));
    assert!(matches!(&message, Some(MessageToHost::OpenWorkspaceRequest(request)) if request.solution_path == path.to_string_lossy()), "received: {message:?}");
}

#[test]
fn close_when_a_language_host_is_set_should_close_the_hosts_workspace() {
    // Arrange
    let mut context = TestAppContext::single();
    let fake_host = FakeLanguageHost::default();
    context.update(|app| LanguageHost::set(app, fake_host.client()));
    let service = service(&context);
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Empty.slnx");
    fs::write(&path, "<Solution />").expect("the solution file can be written");
    open_and_wait(&mut context, &service, path, |service| service.session().is_some() && !service.is_loading());
    let mut host = fake_host.next_start().expect("opening the solution sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    host.receive_until(|message| matches!(message, MessageToHost::OpenWorkspaceRequest(_))).expect("the service opens the workspace");

    // Act
    service.update(&mut context, SolutionService::close);

    // Assert
    let message = host.receive();
    assert_eq!(message, Some(MessageToHost::WorkspaceClosedNotification(WorkspaceClosedNotification {})));
}
