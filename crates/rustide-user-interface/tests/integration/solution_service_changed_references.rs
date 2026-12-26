//! Integration tests for [`SolutionService::change_references`]: how a change of a project's references gets into the open solution, its tree and the language
//! host (specs/solution-explorer/references.md).

use std::{path::PathBuf, slice, time::SystemTime};

use gpui::{App, AppContext as _, Entity, TestAppContext};
use rustide_host_protocol::MessageToHost;
use rustide_user_interface::{LanguageHost, SolutionService, fixtures::expect_other_threads};
use rustide_workspace::{
    HostLaunchOptions, NodeKey,
    fixtures::{FakeLanguageHost, SampleSolutionFolder},
};

/// The project whose references the tests change.
const LIBRARY: &str = "Sample.Library";

/// Returns a service that has `files` open and loaded, with every project.
fn service_showing(context: &mut TestAppContext, files: &SampleSolutionFolder) -> Entity<SolutionService> {
    let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
    let service = context.update(|app| app.new(|_| SolutionService::new(options)));
    let load = files.load();
    service.update(context, |opened, service_context| opened.open_load(load, service_context));
    files.finish_everything();
    context.run_until_parked();
    service
}

/// Returns whether the tree of `service` shows a reference of the library to `project`.
fn shows_reference(context: &TestAppContext, service: &Entity<SolutionService>, files: &SampleSolutionFolder, project: &str) -> bool {
    let library = files.project_path(LIBRARY);
    let key = NodeKey::from(format!("project|{}/|dependencies/Projects/{project}", library.to_string_lossy()).as_str());
    context.read(|app| service.read(app).tree().is_some_and(|tree| tree.find(&key).is_some()))
}

/// Covers REFS-006 and REFS-020: the tree shows the change at once, with a language host or without one.
#[test]
fn change_references_when_there_is_no_language_host_should_show_the_change_in_the_tree() {
    // Arrange
    let mut context = TestAppContext::single();
    let files = SampleSolutionFolder::new(0).expect("the files can be written");
    let service = service_showing(&mut context, &files);
    let (library, standard) = (files.project_path(LIBRARY), files.project_path("Sample.Standard"));
    let before = shows_reference(&context, &service, &files, "Sample.Standard");

    // Act
    service.update(&mut context, |opened, service_context| opened.change_references(&library, slice::from_ref(&standard), &[], service_context));
    context.run_until_parked();
    let added = shows_reference(&context, &service, &files, "Sample.Standard");
    service.update(&mut context, |opened, service_context| opened.change_references(&library, &[], slice::from_ref(&standard), service_context));
    context.run_until_parked();

    // Assert
    assert_eq!((before, added, shows_reference(&context, &service, &files, "Sample.Standard")), (false, true, false));
}

/// Covers REFS-011: the project is evaluated again, and no other one is; the language services load the solution again, with the referenced project.
#[test]
fn change_references_when_there_is_a_language_host_should_have_it_load_the_change() {
    // Arrange
    let mut context = TestAppContext::single();
    let files = SampleSolutionFolder::new(50).expect("the files can be written");
    let fake_host = FakeLanguageHost::default();
    expect_other_threads(&context);
    context.update(|app| LanguageHost::set(app, fake_host.client()));
    let service = service_showing(&mut context, &files);
    let (library, standard) = (files.project_path(LIBRARY), files.project_path("Sample.Standard"));

    // Act
    service.update(&mut context, |opened, service_context| opened.change_references(&library, &[standard], &[], service_context));
    let is_reading = context.read(|app| service.read(app).is_reading_projects());
    context.run_until_parked();

    // Assert
    let mut host = fake_host.next_start().expect("the first message starts a host");
    host.send_ready().expect("the client reads the host's messages");
    service.update(&mut context, SolutionService::close);
    host.receive_until(|message| matches!(message, MessageToHost::WorkspaceClosedNotification(_))).expect("closing the solution closes the workspace");
    let opened = host.received().iter().filter(|message| matches!(message, MessageToHost::OpenWorkspaceRequest(_))).count();
    let evaluated = host
        .received()
        .iter()
        .filter_map(|message| if let MessageToHost::EvaluateProjectsRequest(request) = message { Some(request.project_paths.clone()) } else { None });
    assert_eq!(evaluated.collect::<Vec<Vec<String>>>(), [vec![library.to_string_lossy().into_owned()]]);
    assert!(is_reading);
    assert_eq!(opened, 1);
}

/// Covers BUILDCONFIG-025: a project is read again with the path of the solution file, from which the host finds the project's pair, and not with the folder.
#[test]
fn change_references_when_the_project_is_read_again_should_name_the_solution_file() {
    // Arrange
    let mut context = TestAppContext::single();
    let files = SampleSolutionFolder::new(0).expect("the files can be written");
    let fake_host = FakeLanguageHost::default();
    expect_other_threads(&context);
    context.update(|app| LanguageHost::set(app, fake_host.client()));
    let service = service_showing(&mut context, &files);
    let (library, standard) = (files.project_path(LIBRARY), files.project_path("Sample.Standard"));

    // Act
    service.update(&mut context, |opened, service_context| opened.change_references(&library, &[standard], &[], service_context));

    // Assert
    let mut host = fake_host.next_start().expect("the first message starts a host");
    host.send_ready().expect("the client reads the host's messages");
    let message = host.receive_until(|message| matches!(message, MessageToHost::EvaluateProjectsRequest(_)));
    let named = if let Some(MessageToHost::EvaluateProjectsRequest(request)) = message { Some(request.solution_path) } else { None };
    assert_eq!(named, Some(files.path("SampleSolution.slnx").to_string_lossy().into_owned()));
}

/// Covers REFS-057: the file was written for a solution that is no longer the open one. Nothing of the solution that is open now is read again.
#[test]
fn change_references_when_another_solution_is_open_should_read_nothing_again() {
    // Arrange
    let mut context = TestAppContext::single();
    let [closed, open] = [(); 2].map(|()| SampleSolutionFolder::new(0).expect("the files can be written"));
    let fake_host = FakeLanguageHost::default();
    expect_other_threads(&context);
    context.update(|app| LanguageHost::set(app, fake_host.client()));
    let service = service_showing(&mut context, &open);
    let (library, standard) = (closed.project_path(LIBRARY), closed.project_path("Sample.Standard"));

    // Act
    service.update(&mut context, |opened, service_context| opened.change_references(&library, &[standard], &[], service_context));
    let is_reading = context.read(|app| service.read(app).is_reading_projects());

    // Assert
    assert!(!is_reading);
    assert!(!shows_reference(&context, &service, &open, "Sample.Standard"));
}

/// Covers RESTORE-054: what restores packages can tell that they may be others now, and since when the language services know what they know.
#[test]
fn package_change_count_when_references_changed_should_differ_and_the_load_should_have_a_time() {
    // Arrange
    let mut context = TestAppContext::single();
    let files = SampleSolutionFolder::new(0).expect("the files can be written");
    let fake_host = FakeLanguageHost::default();
    expect_other_threads(&context);
    context.update(|app| LanguageHost::set(app, fake_host.client()));
    let service = service_showing(&mut context, &files);
    let (library, standard) = (files.project_path(LIBRARY), files.project_path("Sample.Standard"));
    let known = |app: &App| (service.read(app).package_change_count(), service.read(app).language_load_start());
    let before = context.read(known);
    let start = SystemTime::now();

    // Act
    context.update(|app| service.update(app, |opened, service_context| opened.change_references(&library, &[standard], &[], service_context)));

    // Assert
    let after = context.read(known);
    assert_ne!(after.0, before.0);
    assert_eq!(before.1, None, "nothing had been loaded for the language services");
    assert!(after.1.is_some_and(|time| time >= start));
    context.update(|app| service.update(app, SolutionService::close));
    assert_eq!(context.read(known).1, None, "the load belonged to the solution that was closed");
}
