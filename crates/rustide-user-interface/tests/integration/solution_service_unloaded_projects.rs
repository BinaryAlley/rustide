//! Integration tests for [`SolutionService::unload_projects`] and [`SolutionService::load_projects`]: what is known of the projects, what the language host is
//! asked for, and what is remembered (specs/solution-explorer/context-menus.md, "Unloading and reloading projects").

use std::{path::PathBuf, rc::Rc, slice, sync::Arc, thread, time::Duration};

use gpui::{AppContext as _, Entity, TestAppContext};
use rustide_commands::CommandOrigin;
use rustide_host_protocol::{MessageToHost, ProjectEvaluationOutcome};
use rustide_user_interface::{CommandDispatcher, LanguageHost, SolutionService, SolutionState, fixtures::expect_other_threads};
use rustide_workspace::{
    HostLaunchOptions, ProjectState, RememberedUnloadedProjects, SolutionSession,
    fixtures::{FakeLanguageHost, SampleSolutionFolder, SolutionOnDisk},
};

use crate::solution_service_added_items::{answer_evaluation_of, loaded_project, next_evaluation, ready_host, service_showing, wait_until};

/// The project that is unloaded.
const LIBRARY: &str = "Sample.Library";

/// A project that stays loaded.
const APPLICATION: &str = "Sample.Standard";

/// The pause between two looks at the disk.
const PAUSE: Duration = Duration::from_millis(10);

/// How often is looked, which takes far longer than anything here does.
const LOOK_COUNT: u32 = 3_000;

/// Waits until `expected` is remembered as unloaded with the solution of `files`, and returns whether that happens.
pub(crate) fn is_remembered(context: &TestAppContext, files: &SolutionOnDisk, expected: Option<&[PathBuf]>) -> bool {
    (0..LOOK_COUNT).any(|_| {
        context.run_until_parked();
        let remembered = RememberedUnloadedProjects::read(&files.state_folder());
        let is_there = remembered.as_ref().map(|unloaded| unloaded.projects.as_slice()) == expected;
        if !is_there {
            thread::park_timeout(PAUSE);
        }
        is_there
    })
}

/// Returns a service that remembers things about the solution of `files`, but has opened nothing.
pub(crate) fn remembering_service(context: &TestAppContext, files: &SolutionOnDisk) -> Entity<SolutionService> {
    expect_other_threads(context);
    let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
    context.update(|app| {
        SolutionState::start(app, Some(files.key_folder()));
        app.new(|_| SolutionService::new(options))
    })
}

/// Returns a solution with two projects on the disk.
pub(crate) fn two_projects() -> SolutionOnDisk {
    let mut files = SolutionOnDisk::new();
    files.add_project("Core", &[]);
    files.add_project("Site", &[]);
    drop(files.load());
    files
}

/// Covers SECTX-056, SECTX-058 and SECTX-059: the project is unloaded at once, no project is read again, and the language services load the solution without
/// it. What is changed in it later has nobody read it.
#[test]
fn unload_projects_when_a_project_is_loaded_should_evaluate_nothing_and_leave_it_out_of_the_language_services() {
    // Arrange
    let mut context = TestAppContext::single();
    let files = SampleSolutionFolder::new(0).expect("the files can be written");
    let fake_host = FakeLanguageHost::default();
    expect_other_threads(&context);
    context.update(|app| LanguageHost::set(app, fake_host.client()));
    let service = service_showing(&mut context, &files);
    let library = files.project_path(LIBRARY);
    let before = context.read(|app| loaded_project(service.read(app), &files, APPLICATION));

    // Act
    let has_unloaded = service.update(&mut context, |opened, service_context| opened.unload_projects(slice::from_ref(&library), service_context));
    service.update(&mut context, |opened, service_context| opened.change_packages(&library, service_context));
    context.run_until_parked();

    // Assert
    let mut host = ready_host(&fake_host).expect("the first message starts a host");
    let opened = host.receive_until(|message| matches!(message, MessageToHost::OpenWorkspaceRequest(_)));
    let Some(MessageToHost::OpenWorkspaceRequest(request)) = opened else { panic!("unexpected message: {opened:?}") };
    assert_eq!(request.unloaded_project_paths, [library.to_string_lossy().into_owned()]);
    assert!(host.asked_evaluations().is_empty(), "no project is read again");
    assert!(has_unloaded);
    assert_eq!(context.read(|app| service.read(app).session().map(SolutionSession::unloaded_projects)), Some(vec![library]));
    let after = context.read(|app| loaded_project(service.read(app), &files, APPLICATION));
    assert!(before.zip(after).is_some_and(|(before, after)| Arc::ptr_eq(&before, &after)), "the others stay as they were");
}

/// Covers SECTX-050 and SECTX-059: only the project that is loaded again is evaluated.
#[test]
fn load_projects_when_a_project_was_unloaded_should_evaluate_it_alone() {
    // Arrange
    let mut context = TestAppContext::single();
    let files = Rc::new(SampleSolutionFolder::new(0).expect("the files can be written"));
    let fake_host = FakeLanguageHost::default();
    expect_other_threads(&context);
    let service = service_showing(&mut context, &files);
    let library = files.project_path(LIBRARY);
    service.update(&mut context, |opened, service_context| opened.unload_projects(slice::from_ref(&library), service_context));
    context.update(|app| LanguageHost::set(app, fake_host.client()));

    // Act
    let has_begun =
        service.update(&mut context, |opened, service_context| opened.load_projects(&[library.clone(), files.project_path(APPLICATION)], service_context));
    context.run_until_parked();
    let mut host = ready_host(&fake_host).expect("the first message starts a host");
    let (request_id, projects) = next_evaluation(&mut host).expect("the project is read");
    answer_evaluation_of(&mut host, request_id, &library, files.evaluation(LIBRARY)).expect("the client reads the host's messages");
    let later_files = Rc::clone(&files);
    wait_until(&context, &service, move |opened| loaded_project(opened, &later_files, LIBRARY).is_some());

    // Assert
    assert!(has_begun);
    assert_eq!(projects, [library.to_string_lossy().into_owned()]);
    assert_eq!(context.read(|app| service.read(app).session().map(SolutionSession::unloaded_projects)), Some(Vec::new()));
}

/// Covers SECTX-051 and SECTX-059: what a project references is loaded as soon as the project was read and says so, and nothing else is read.
#[test]
fn load_projects_with_dependencies_when_the_project_references_an_unloaded_one_should_load_that_after_it() {
    // Arrange
    let mut context = TestAppContext::single();
    let files = Rc::new(SampleSolutionFolder::new(0).expect("the files can be written"));
    let fake_host = FakeLanguageHost::default();
    expect_other_threads(&context);
    let service = service_showing(&mut context, &files);
    let (application, library) = (files.project_path(APPLICATION), files.project_path(LIBRARY));
    let both = [application.clone(), library.clone()];
    service.update(&mut context, |opened, service_context| opened.unload_projects(&both, service_context));
    context.update(|app| LanguageHost::set(app, fake_host.client()));
    let ProjectEvaluationOutcome::Evaluated { mut project } = files.evaluation(APPLICATION) else { panic!("the sample's application can be evaluated") };
    project.project_references = vec![library.to_string_lossy().into_owned()];

    // Act
    service.update(&mut context, |opened, service_context| opened.load_projects_with_dependencies(slice::from_ref(&application), service_context));
    context.run_until_parked();
    let mut host = ready_host(&fake_host).expect("the first message starts a host");
    let (first_id, first) = next_evaluation(&mut host).expect("the project is read");
    answer_evaluation_of(&mut host, first_id, &application, ProjectEvaluationOutcome::Evaluated { project }).expect("the client reads the host's messages");
    let waited_files = Rc::clone(&files);
    wait_until(&context, &service, move |opened| loaded_project(opened, &waited_files, APPLICATION).is_some());
    context.run_until_parked();
    let (second_id, second) = next_evaluation(&mut host).expect("the referenced project is read");
    answer_evaluation_of(&mut host, second_id, &library, files.evaluation(LIBRARY)).expect("the client reads the host's messages");
    let later_files = Rc::clone(&files);
    wait_until(&context, &service, move |opened| loaded_project(opened, &later_files, LIBRARY).is_some());

    // Assert
    assert_eq!((first, second), (vec![application.to_string_lossy().into_owned()], vec![library.to_string_lossy().into_owned()]));
}

/// Covers SECTX-050: without a language host nothing can read the project, so it has failed. A project that is loaded stays as it is.
#[test]
fn load_projects_when_there_is_no_language_host_should_show_the_project_as_failed() {
    // Arrange
    let mut context = TestAppContext::single();
    let files = SampleSolutionFolder::new(0).expect("the files can be written");
    let service = service_showing(&mut context, &files);
    let library = files.project_path(LIBRARY);
    service.update(&mut context, |opened, service_context| opened.unload_projects(slice::from_ref(&library), service_context));

    // Act
    let begun = [LIBRARY, APPLICATION]
        .map(|project| service.update(&mut context, |opened, service_context| opened.load_projects(&[files.project_path(project)], service_context)));

    // Assert
    assert_eq!(begun, [true, false]);
    let has_failed = context.read(|app| service.read(app).session()?.project_state(&library).map(ProjectState::has_failed));
    assert_eq!(has_failed, Some(true));
}

/// Covers SECTX-055 and SOLSTATE-014: what is unloaded is remembered at once, is unloaded after the solution was opened again, and is forgotten when it is
/// loaded.
#[test]
fn open_when_projects_were_unloaded_before_should_leave_them_unloaded() {
    // Arrange
    let mut context = TestAppContext::single();
    let files = two_projects();
    let projects = ["Shop/Core/Core.csproj", "Shop/Site/Site.csproj"].map(|path| files.path(path));
    let service = remembering_service(&context, &files);
    service.update(&mut context, |opened, service_context| opened.open_load(files.load(), service_context));
    context.run_until_parked();
    service.update(&mut context, |opened, service_context| opened.unload_projects(&projects, service_context));
    let is_kept = is_remembered(&context, &files, Some(&projects));
    service.update(&mut context, SolutionService::close);

    // Act
    service.update(&mut context, |closed, service_context| closed.open(files.solution_path(), service_context));
    wait_until(&context, &service, |opened| opened.session().is_some() && !opened.is_loading());

    // Assert
    assert!(is_kept, "the unloaded projects are remembered at once");
    assert_eq!(context.read(|app| service.read(app).session().map(SolutionSession::unloaded_projects)), Some(projects.to_vec()));
    assert_eq!(context.read(|app| service.read(app).load_failure().map(ToOwned::to_owned)), None, "no host was needed");
    service.update(&mut context, |opened, service_context| opened.load_projects(&projects, service_context));
    assert!(is_remembered(&context, &files, None), "nothing is remembered once all are loaded");
}

/// Covers SECTX-055: what happens in a solution that an agent has opened is not remembered for the person.
#[test]
fn unload_projects_when_an_agent_opened_the_solution_should_remember_nothing() {
    // Arrange
    let mut context = TestAppContext::single();
    let files = two_projects();
    let project = files.path("Shop/Core/Core.csproj");
    let service = remembering_service(&context, &files);
    context.update(|app| {
        CommandDispatcher::run_for(app, CommandOrigin::Agent(None), |agent_app| {
            service.update(agent_app, |opened, service_context| opened.open_load(files.load(), service_context));
        });
    });
    context.run_until_parked();

    // Act
    let has_unloaded = service.update(&mut context, |opened, service_context| opened.unload_projects(&[project], service_context));
    context.run_until_parked();

    // Assert
    assert!(has_unloaded);
    assert_eq!(RememberedUnloadedProjects::read(&files.state_folder()), None);
}
