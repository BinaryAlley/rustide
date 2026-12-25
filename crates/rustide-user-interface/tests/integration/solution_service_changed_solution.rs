//! Integration tests for [`SolutionService::take_changed_solution`]: how a project that Rustide added to the solution file gets into the open solution, its
//! tree and the language host (specs/shell/new-project.md, "Add > Existing Project").

use std::{cell::RefCell, fs, io, rc::Rc, sync::Arc};

use gpui::{Entity, TestAppContext};
use rustide_host_protocol::{EvaluateProjectsResponse, EvaluationCompletion, MessageFromHost, MessageToHost, ProjectEvaluationOutcome};
use rustide_user_interface::{LanguageHost, SolutionEvent, SolutionService, fixtures::expect_other_threads};
use rustide_workspace::{
    NodeKey, ProjectState, SolutionFile,
    fixtures::{FakeLanguageHost, SampleSolutionFolder},
};

use crate::solution_service_added_items::{answer_evaluation_of, loaded_project, next_evaluation, ready_host, service_showing, wait_until};

/// The project that the tests add.
const ADDED: &str = "Sample.Added";

/// Writes the project [`ADDED`] and names it in the solution file, and returns the solution as it is then.
fn write_added_project(files: &SampleSolutionFolder) -> io::Result<SolutionFile> {
    fs::create_dir_all(files.path(ADDED))?;
    fs::write(files.project_path(ADDED), "<Project Sdk=\"Microsoft.NET.Sdk\" />\n")?;
    fs::write(files.path("Sample.Added/Order.cs"), "")?;
    let path = files.path("SampleSolution.slnx");
    let text = fs::read_to_string(&path)?;
    let changed = text.replace("</Solution>", &format!("  <Project Path=\"{ADDED}/{ADDED}.csproj\" />\n</Solution>"));
    fs::write(&path, &changed)?;
    SolutionFile::parse(&path, &changed).map_err(io::Error::other)
}

/// Returns what stands for the state of [`ADDED`] in the session of `service`.
fn state_name(service: &SolutionService, files: &SampleSolutionFolder) -> &'static str {
    match service.session().and_then(|session| session.project_state(&files.project_path(ADDED))) {
        None => "unknown",
        Some(ProjectState::Loading) => "loading",
        Some(ProjectState::Loaded(_)) => "loaded",
        Some(ProjectState::Failed { .. }) => "failed",
    }
}

/// Returns whether the tree of `service` shows [`ADDED`].
fn is_shown(service: &SolutionService, files: &SampleSolutionFolder) -> bool {
    let key = NodeKey::from(format!("project|{}", files.project_path(ADDED).to_string_lossy()).as_str());
    service.tree().is_some_and(|tree| tree.find(&key).is_some())
}

/// Returns where the events of `service` are kept from now on.
fn heard_events(context: &TestAppContext, service: &Entity<SolutionService>) -> Rc<RefCell<Vec<SolutionEvent>>> {
    let heard: Rc<RefCell<Vec<SolutionEvent>>> = Rc::default();
    let hearing = Rc::clone(&heard);
    context.update(|app| app.subscribe(service, move |_, event, _| hearing.borrow_mut().push(event.clone())).detach());
    heard
}

/// Covers NEWPROJ-050 and NEWPROJ-067: the project is loading at once and its features hear of it; the others keep what is known of them; the language host
/// reads the new one alone and loads the solution again for its services.
#[test]
fn take_changed_solution_when_a_project_was_added_should_show_it_loading_and_read_it_alone() {
    // Arrange
    let mut context = TestAppContext::single();
    let files = Rc::new(SampleSolutionFolder::new(0).expect("the files can be written"));
    let fake_host = FakeLanguageHost::default();
    expect_other_threads(&context);
    context.update(|app| LanguageHost::set(app, fake_host.client()));
    let service = service_showing(&mut context, &files);
    let heard = heard_events(&context, &service);
    let library = context.read(|app| loaded_project(service.read(app), &files, "Sample.Library"));
    let solution = write_added_project(&files).expect("the files can be written");

    // Act
    service.update(&mut context, |opened, service_context| opened.take_changed_solution(solution, service_context));
    let at_once = context.read(|app| state_name(service.read(app), &files));
    context.run_until_parked();
    let is_shown_loading = context.read(|app| is_shown(service.read(app), &files) && state_name(service.read(app), &files) == "loading");
    let mut host = ready_host(&fake_host).expect("the first message starts a host");
    let (request_id, projects) = next_evaluation(&mut host).expect("the new project is read");
    answer_evaluation_of(&mut host, request_id, &files.project_path(ADDED), files.evaluation(ADDED)).expect("the client reads the host's messages");
    let waited_files = Rc::clone(&files);
    wait_until(&context, &service, move |opened| state_name(opened, &waited_files) == "loaded");
    let is_workspace_loaded = host.receive_until(|message| matches!(message, MessageToHost::OpenWorkspaceRequest(_))).is_some()
        || host.received().iter().any(|message| matches!(message, MessageToHost::OpenWorkspaceRequest(_)));

    // Assert
    assert_eq!(at_once, "loading");
    assert!(is_shown_loading, "the tree shows the project before the host has read it");
    assert_eq!(projects, [files.project_path(ADDED).to_string_lossy().into_owned()]);
    assert_eq!(*heard.borrow(), [SolutionEvent::ProjectAdded { path: files.project_path(ADDED) }]);
    assert!(is_workspace_loaded, "the language services load the solution with the new project");
    let library_after = context.read(|app| loaded_project(service.read(app), &files, "Sample.Library"));
    assert!(library.zip(library_after).is_some_and(|(before, after)| Arc::ptr_eq(&before, &after)), "no other project is read again");
}

/// Covers NEWPROJ-067: a project that cannot be loaded, or that nobody can load, is in the tree all the same, as one that failed.
#[test]
fn take_changed_solution_when_the_project_cannot_be_read_should_show_it_as_failed() {
    let broken = || ProjectEvaluationOutcome::Failed { message: "the project is broken".to_owned() };
    for case in ["the project is broken", "the host gives up", "there is no host"] {
        // Arrange
        let mut context = TestAppContext::single();
        let files = Rc::new(SampleSolutionFolder::new(0).expect("the files can be written"));
        let fake_host = FakeLanguageHost::default();
        expect_other_threads(&context);
        let has_host = case != "there is no host";
        if has_host {
            context.update(|app| LanguageHost::set(app, fake_host.client()));
        }
        let service = service_showing(&mut context, &files);
        let solution = write_added_project(&files).expect("the files can be written");

        // Act
        service.update(&mut context, |opened, service_context| opened.take_changed_solution(solution, service_context));
        context.run_until_parked();
        if has_host {
            let mut host = ready_host(&fake_host).expect("the first message starts a host");
            let (request_id, _) = next_evaluation(&mut host).expect("the new project is read");
            if case == "the project is broken" {
                answer_evaluation_of(&mut host, request_id, &files.project_path(ADDED), broken()).expect("the client reads the host's messages");
            } else {
                let completion = EvaluationCompletion::Failed { message: "no SDK was found".to_owned() };
                host.send(&MessageFromHost::EvaluateProjectsResponse(EvaluateProjectsResponse { request_id, completion }))
                    .expect("the client reads the host's messages");
            }
            let waited_files = Rc::clone(&files);
            wait_until(&context, &service, move |opened| state_name(opened, &waited_files) == "failed");
        }

        // Assert
        context.run_until_parked();
        assert_eq!(context.read(|app| state_name(service.read(app), &files)), "failed", "case: {case}");
        assert!(context.read(|app| is_shown(service.read(app), &files)), "case: {case}");
    }
}

/// Without an open solution there is nothing that could take it in, and nobody hears of a project.
#[test]
fn take_changed_solution_when_no_solution_is_open_should_do_nothing() {
    // Arrange
    let mut context = TestAppContext::single();
    let files = SampleSolutionFolder::new(0).expect("the files can be written");
    let service = service_showing(&mut context, &files);
    let heard = heard_events(&context, &service);
    let solution = write_added_project(&files).expect("the files can be written");
    service.update(&mut context, SolutionService::close);

    // Act
    service.update(&mut context, |closed, service_context| closed.take_changed_solution(solution, service_context));
    context.run_until_parked();

    // Assert
    assert!(context.read(|app| service.read(app).session().is_none()));
    assert_eq!(*heard.borrow(), Vec::<SolutionEvent>::new());
}
