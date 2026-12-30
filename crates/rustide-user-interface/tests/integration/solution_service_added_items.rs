//! Integration tests for [`SolutionService::add_items`] and [`SolutionService::follow_files`]: how files and folders that Rustide made itself, or that a Git
//! operation added and removed, get into the open solution, its tree and the language host, and leave them (specs/solution-explorer/file-operations.md, "What
//! follows", and OUTSIDE-066 in specs/shell/changes-outside.md).

use std::{
    cell::RefCell,
    fs, io,
    path::{Path, PathBuf},
    rc::Rc,
    slice,
    sync::Arc,
};

use gpui::{AppContext as _, Entity, TestAppContext};
use rustide_host_protocol::{
    EvaluateProjectsResponse, EvaluationCompletion, MessageFromHost, MessageToHost, ProjectEvaluatedNotification, ProjectEvaluationOutcome, RequestId,
    SourceFilesAddedNotification,
};
use rustide_user_interface::{LanguageHost, SolutionService, fixtures::expect_other_threads};
use rustide_workspace::{
    HostLaunchOptions, LanguageHostClient, LoadedProject, NodeKey, ProjectState,
    fixtures::{FakeHostProcess, FakeLanguageHost, SampleSolutionFolder, persons_clearance},
};

/// The project that the tests add to.
const LIBRARY: &str = "Sample.Library";

/// Returns a service that has `files` open and loaded, with every project.
pub(crate) fn service_showing(context: &mut TestAppContext, files: &SampleSolutionFolder) -> Entity<SolutionService> {
    let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
    let service = context.update(|app| app.new(|_| SolutionService::new(options)));
    let load = files.load();
    service.update(context, |opened, service_context| opened.open_load(load, service_context));
    files.finish_everything();
    context.run_until_parked();
    service
}

/// Writes an empty file `name`, relative to the solution's folder, and tells `service` about it, as a file operation does.
fn write_and_add(context: &mut TestAppContext, service: &Entity<SolutionService>, files: &SampleSolutionFolder, name: &str) -> io::Result<()> {
    let path = files.path(name);
    fs::write(&path, "")?;
    service.update(context, |opened, service_context| opened.add_items(&[path], &[], service_context));
    Ok(())
}

/// Returns the loaded project `project` of `service`.
pub(crate) fn loaded_project(service: &SolutionService, files: &SampleSolutionFolder, project: &str) -> Option<Arc<LoadedProject>> {
    match service.session()?.project_state(&files.project_path(project))? {
        ProjectState::Loaded(loaded) => Some(Arc::clone(loaded)),
        ProjectState::Loading | ProjectState::Failed { .. } | ProjectState::Outdated { .. } | ProjectState::Unloaded => None,
    }
}

/// Returns whether the session of `service` has the file `name`, relative to the solution's folder, in the library.
fn has_item(service: &SolutionService, files: &SampleSolutionFolder, name: &str) -> bool {
    loaded_project(service, files, LIBRARY).is_some_and(|project| project.items.iter().any(|item| Path::new(&item.path) == files.path(name)))
}

/// Returns whether the tree of `service` shows `name`, relative to the library's folder.
fn shows(service: &SolutionService, files: &SampleSolutionFolder, name: &str) -> bool {
    let key = NodeKey::from(format!("project|{}/{name}", files.project_path(LIBRARY).to_string_lossy()).as_str());
    service.tree().is_some_and(|tree| tree.find(&key).is_some())
}

/// Waits until `is_done` holds for `service`, whose changes are awaited.
pub(crate) fn wait_until(context: &TestAppContext, service: &Entity<SolutionService>, is_done: impl Fn(&SolutionService) -> bool + 'static) {
    if context.read(|app| is_done(service.read(app))) {
        return;
    }
    let (signal, done) = async_channel::bounded::<()>(1);
    let _subscription = context.update(|app| {
        app.observe(service, move |changed, observer_app| {
            if is_done(changed.read(observer_app)) {
                signal.close();
            }
        })
    });
    context.executor().allow_parking();
    let _closed = context.foreground_executor().block_test(done.recv());
}

/// Returns the host that the client of `fake_host` started, ready to answer.
pub(crate) fn ready_host(fake_host: &FakeLanguageHost) -> Option<FakeHostProcess> {
    let mut host = fake_host.next_start()?;
    host.send_ready().ok()?;
    Some(host)
}

/// Receives messages of `host` until it is asked to evaluate projects, and returns the request's identifier and the projects it names.
pub(crate) fn next_evaluation(host: &mut FakeHostProcess) -> Option<(RequestId, Vec<String>)> {
    let message = host.receive_until(|message| matches!(message, MessageToHost::EvaluateProjectsRequest(_)))?;
    if let MessageToHost::EvaluateProjectsRequest(request) = message { Some((request.request_id, request.project_paths)) } else { None }
}

/// Answers the evaluation `request_id` of the library with `outcome`.
fn answer_evaluation(host: &mut FakeHostProcess, request_id: RequestId, files: &SampleSolutionFolder, outcome: ProjectEvaluationOutcome) -> io::Result<()> {
    answer_evaluation_of(host, request_id, &files.project_path(LIBRARY), outcome)
}

/// Answers the evaluation `request_id` of the project at `project` with `outcome`.
pub(crate) fn answer_evaluation_of(host: &mut FakeHostProcess, request_id: RequestId, project: &Path, outcome: ProjectEvaluationOutcome) -> io::Result<()> {
    let notification = ProjectEvaluatedNotification { request_id, project_path: project.to_string_lossy().into_owned(), outcome };
    host.send(&MessageFromHost::ProjectEvaluatedNotification(notification))?;
    let response = EvaluateProjectsResponse { request_id, completion: EvaluationCompletion::Completed };
    host.send(&MessageFromHost::EvaluateProjectsResponse(response))
}
/// Covers FILEOP-012: without a language host the expected change is all there is, and it is there at once; the tree follows in the background.
#[test]
fn add_items_when_there_is_no_language_host_should_change_the_session_at_once_and_the_tree_after() {
    // Arrange
    let mut context = TestAppContext::single();
    let files = SampleSolutionFolder::new(0).expect("the files can be written");
    let service = service_showing(&mut context, &files);
    let standard = context.read(|app| loaded_project(service.read(app), &files, "Sample.Standard"));

    // Act
    write_and_add(&mut context, &service, &files, "Sample.Library/Models/Order.cs").expect("the file can be written");

    // Assert
    let at_once = context.read(|app| has_item(service.read(app), &files, "Sample.Library/Models/Order.cs"));
    context.run_until_parked();
    let is_shown = context.read(|app| shows(service.read(app), &files, "Models/Order.cs"));
    let standard_after = context.read(|app| loaded_project(service.read(app), &files, "Sample.Standard"));
    assert!(at_once);
    assert!(is_shown);
    assert!(context.read(|app| !service.read(app).is_loading()));
    assert!(standard.zip(standard_after).is_some_and(|(before, after)| Arc::ptr_eq(&before, &after)), "no other project is touched");
}

/// Covers FILEOP-192 and FILEOP-194: in a solution with 1,000 projects one is read again, once, after the language services heard of its new source file.
#[test]
fn add_items_when_the_solution_has_a_thousand_projects_should_ask_the_host_for_the_changed_one_alone() {
    // Arrange
    let mut context = TestAppContext::single();
    let files = SampleSolutionFolder::new(1_000).expect("the files can be written");
    let fake_host = FakeLanguageHost::default();
    expect_other_threads(&context);
    context.update(|app| LanguageHost::set(app, fake_host.client()));
    let service = service_showing(&mut context, &files);
    let workspace = context.read(LanguageHost::client).expect("a host was set").open_workspace(&files.path("SampleSolution.slnx"), persons_clearance());
    let new_files = ["Sample.Library/Order.cs", "Sample.Library/notes.txt"].map(|name| files.path(name));

    // Act
    service.update(&mut context, |opened, service_context| opened.add_items(&new_files, &[], service_context));
    context.run_until_parked();

    // Assert
    let mut host = ready_host(&fake_host).expect("the first message starts a host");
    let library_path = files.project_path(LIBRARY).to_string_lossy().into_owned();
    let evaluation = next_evaluation(&mut host);
    assert_eq!(evaluation.map(|(_, projects)| projects), Some(vec![library_path.clone()]));
    service.update(&mut context, SolutionService::close);
    host.receive_until(|message| matches!(message, MessageToHost::WorkspaceClosedNotification(_))).expect("closing the solution closes the workspace");
    let added: Vec<&SourceFilesAddedNotification> = host
        .received()
        .iter()
        .filter_map(|message| if let MessageToHost::SourceFilesAddedNotification(added) = message { Some(added) } else { None })
        .collect();
    let order = files.path("Sample.Library/Order.cs").to_string_lossy().into_owned();
    assert_eq!(added, [&SourceFilesAddedNotification { project_path: library_path, paths: vec![order] }], "only what is compiled concerns the services");
    let evaluation_count = host.received().iter().filter(|message| matches!(message, MessageToHost::EvaluateProjectsRequest(_))).count();
    assert_eq!(evaluation_count, 1);
    drop(workspace);
}

/// Covers FILEOP-192: the language services hear of the files that are new to the project, and not again of one that it has.
#[test]
fn add_items_when_the_project_has_one_of_the_files_already_should_tell_the_host_of_the_new_one() {
    // Arrange
    let mut context = TestAppContext::single();
    let files = SampleSolutionFolder::new(0).expect("the files can be written");
    let fake_host = FakeLanguageHost::default();
    context.update(|app| LanguageHost::set(app, fake_host.client()));
    let service = service_showing(&mut context, &files);
    // Only a host that runs hears of new files, and this starts it.
    let _workspace = context.read(LanguageHost::client).expect("a host was set").open_workspace(&files.path("SampleSolution.slnx"), persons_clearance());
    let added = ["Sample.Library/Models/Customer.cs", "Sample.Library/Order.cs"].map(|name| files.path(name));

    // Act
    service.update(&mut context, |opened, service_context| opened.add_items(&added, &[], service_context));

    // Assert
    let mut host = ready_host(&fake_host).expect("the first message starts a host");
    let message = host.receive_until(|message| matches!(message, MessageToHost::SourceFilesAddedNotification(_)));
    let expected = SourceFilesAddedNotification {
        project_path: files.project_path(LIBRARY).to_string_lossy().into_owned(),
        paths: vec![files.path("Sample.Library/Order.cs").to_string_lossy().into_owned()],
    };
    assert_eq!(message, Some(MessageToHost::SourceFilesAddedNotification(expected)));
}

/// Covers FILEOP-012: the tree corrects itself when the project has been read again.
#[test]
fn add_items_when_the_project_was_read_again_should_show_what_it_really_holds() {
    // Arrange
    let mut context = TestAppContext::single();
    let files = SampleSolutionFolder::new(0).expect("the files can be written");
    let fake_host = FakeLanguageHost::default();
    expect_other_threads(&context);
    context.update(|app| LanguageHost::set(app, fake_host.client()));
    let service = service_showing(&mut context, &files);
    write_and_add(&mut context, &service, &files, "Sample.Library/Order.cs").expect("the file can be written");
    context.run_until_parked();
    let mut host = ready_host(&fake_host).expect("the first message starts a host");
    let (request_id, _) = next_evaluation(&mut host).expect("the project is read again");
    fs::write(files.path("Sample.Library/Generated.cs"), "").expect("the file can be written");

    // Act
    answer_evaluation(&mut host, request_id, &files, files.evaluation(LIBRARY)).expect("the client reads the host\'s messages");

    // Assert
    let shown_files = Rc::new(files);
    let waited_files = Rc::clone(&shown_files);
    wait_until(&context, &service, move |opened| shows(opened, &waited_files, "Generated.cs"));
    assert!(context.read(|app| shows(service.read(app), &shown_files, "Order.cs")));
}

/// Covers FILEOP-012 and AGENTS.md rule 25: what was read before a later file was made says nothing about that file, and a host that cannot read the project
/// says nothing at all, so neither takes a file away that is there.
#[test]
fn add_items_when_an_answer_is_outdated_or_missing_should_never_take_the_new_files_away() {
    // Arrange
    let mut context = TestAppContext::single();
    let files = Rc::new(SampleSolutionFolder::new(0).expect("the files can be written"));
    let fake_host = FakeLanguageHost::default();
    expect_other_threads(&context);
    context.update(|app| LanguageHost::set(app, fake_host.client()));
    let service = service_showing(&mut context, &files);
    write_and_add(&mut context, &service, &files, "Sample.Library/First.cs").expect("the file can be written");
    context.run_until_parked();
    let mut host = ready_host(&fake_host).expect("the first message starts a host");
    let (first_request, _) = next_evaluation(&mut host).expect("the project is read again");
    let outdated = files.evaluation(LIBRARY);
    write_and_add(&mut context, &service, &files, "Sample.Library/Second.cs").expect("the file can be written");
    let sightings: Rc<RefCell<Vec<bool>>> = Rc::default();
    let (seen, seen_files) = (Rc::clone(&sightings), Rc::clone(&files));
    let _subscription = context.update(|app| {
        app.observe(&service, move |changed, observer_app| {
            let opened = changed.read(observer_app);
            seen.borrow_mut().push(["First.cs", "Second.cs"].iter().all(|name| has_item(opened, &seen_files, &format!("{LIBRARY}/{name}"))));
        })
    });

    // Act
    answer_evaluation(&mut host, first_request, &files, outdated).expect("the client reads the host\'s messages");
    context.run_until_parked();
    let (second_request, _) = next_evaluation(&mut host).expect("the project is read again for the second file");
    let unreadable = EvaluationCompletion::Failed { message: "no SDK was found".to_owned() };
    host.send(&MessageFromHost::EvaluateProjectsResponse(EvaluateProjectsResponse { request_id: second_request, completion: unreadable }))
        .expect("the client reads the host's messages");
    write_and_add(&mut context, &service, &files, "Sample.Library/Third.cs").expect("the file can be written");
    context.run_until_parked();
    let (third_request, _) = next_evaluation(&mut host).expect("the project is read again for the third file");
    fs::write(files.path("Sample.Library/Generated.cs"), "").expect("the file can be written");
    answer_evaluation(&mut host, third_request, &files, files.evaluation(LIBRARY)).expect("the client reads the host\'s messages");

    // Assert
    let waited_files = Rc::clone(&files);
    wait_until(&context, &service, move |opened| has_item(opened, &waited_files, "Sample.Library/Generated.cs"));
    let seen_at_changes = sightings.borrow().clone();
    assert!(!seen_at_changes.is_empty() && seen_at_changes.iter().all(|&has_both| has_both), "{seen_at_changes:?}");
}

/// Opens a solution with a language host, and returns the client's host once it runs, with everything loaded.
#[expect(clippy::expect_used, reason = "the stand-in for the host must start, or the test that asks for it fails")]
fn solution_with_host(context: &mut TestAppContext, files: &SampleSolutionFolder) -> (Entity<SolutionService>, FakeHostProcess, LanguageHostClient) {
    let fake_host = FakeLanguageHost::default();
    expect_other_threads(context);
    let client = fake_host.client();
    let host = fake_host.start_with_workspace(&client).expect("the host starts");
    context.update(|app| LanguageHost::set(app, client.clone()));
    (service_showing(context, files), host, client)
}

/// Gives `paths` to `service` as files that a Git operation has changed.
fn follow(context: &mut TestAppContext, service: &Entity<SolutionService>, paths: Vec<PathBuf>) {
    service.update(context, |opened, service_context| opened.follow_files(paths.into(), service_context));
    context.run_until_parked();
}

/// Returns the messages about new source files that `host` has received so far.
fn added_sources(host: &FakeHostProcess) -> Vec<SourceFilesAddedNotification> {
    let messages = host.received().iter();
    messages.filter_map(|message| if let MessageToHost::SourceFilesAddedNotification(added) = message { Some(added.clone()) } else { None }).collect()
}

/// Covers OUTSIDE-066: files come and go in the tree at once, the language services hear of the new source file, and only the project is read again.
#[test]
fn follow_files_when_files_came_and_went_should_change_their_project_and_read_it_again() {
    // Arrange
    let mut context = TestAppContext::single();
    let files = SampleSolutionFolder::new(0).expect("the files can be written");
    let (service, mut host, _client) = solution_with_host(&mut context, &files);
    let [order, notes, customer] = ["Order.cs", "notes.txt", "Models/Customer.cs"].map(|name| files.path(&format!("{LIBRARY}/{name}")));
    fs::write(&order, "").expect("the file can be written");
    fs::write(&notes, "").expect("the file can be written");
    fs::remove_file(&customer).expect("the file can be deleted");

    // Act
    follow(&mut context, &service, vec![customer, order.clone(), notes, files.path("readme.md")]);

    // Assert
    let shown = ["Order.cs", "notes.txt", "Models/Customer.cs", "Models"].map(|name| context.read(|app| shows(service.read(app), &files, name)));
    let library_path = files.project_path(LIBRARY).to_string_lossy().into_owned();
    let (request_id, projects) = next_evaluation(&mut host).expect("the project is read again");
    assert_eq!(shown, [true, true, false, false]);
    assert_eq!(projects, slice::from_ref(&library_path));
    assert_eq!(added_sources(&host), [SourceFilesAddedNotification { project_path: library_path, paths: vec![order.to_string_lossy().into_owned()] }]);
    answer_evaluation(&mut host, request_id, &files, files.evaluation(LIBRARY)).expect("the client reads the host's messages");
    wait_until(&context, &service, |opened| !opened.is_reading_projects());
    assert!(context.read(|app| shows(service.read(app), &files, "Order.cs") && !shows(service.read(app), &files, "Models")));
}

/// Covers OUTSIDE-066: up to 1,000 new source files are told one by one; with more the solution is read again as a whole, and the tree shows them all the same.
#[test]
fn follow_files_when_there_are_more_than_a_thousand_new_sources_should_read_the_solution_again() {
    for (count, is_loaded_again) in [(1_000, false), (1_001, true)] {
        // Arrange
        let mut context = TestAppContext::single();
        let files = SampleSolutionFolder::new(0).expect("the files can be written");
        let (service, mut host, _client) = solution_with_host(&mut context, &files);
        let opened_before = host.received().iter().filter(|message| matches!(message, MessageToHost::OpenWorkspaceRequest(_))).count();
        let paths: Vec<PathBuf> = (0..count).map(|number| files.path(&format!("{LIBRARY}/Many{number}.cs"))).collect();
        paths.iter().try_for_each(|path| fs::write(path, "")).expect("the files can be written");

        // Act
        follow(&mut context, &service, paths);

        // Assert
        let is_shown = context.read(|app| shows(service.read(app), &files, "Many999.cs"));
        service.update(&mut context, SolutionService::close);
        host.receive_until(|message| matches!(message, MessageToHost::WorkspaceClosedNotification(_))).expect("closing the solution closes the workspace");
        let opened = host.received().iter().filter(|message| matches!(message, MessageToHost::OpenWorkspaceRequest(_))).count();
        let told: usize = added_sources(&host).iter().map(|added| added.paths.len()).sum();
        assert!(is_shown, "case: {count}");
        assert_eq!((opened > opened_before, told), (is_loaded_again, if is_loaded_again { 0 } else { count }), "case: {count}");
    }
}

/// Covers OUTSIDE-066: files that change while the solution loads are compared once it is loaded, and closing the solution forgets them.
#[test]
fn follow_files_when_the_solution_is_loading_should_wait_until_it_is_loaded() {
    // Arrange
    let mut context = TestAppContext::single();
    let files = SampleSolutionFolder::new(0).expect("the files can be written");
    let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
    let service = context.update(|app| app.new(|_| SolutionService::new(options)));
    let load = files.load();
    let outdated = files.evaluation(LIBRARY);
    service.update(&mut context, |opened, service_context| opened.open_load(load, service_context));
    let order = files.path("Sample.Library/Order.cs");
    fs::write(&order, "").expect("the file can be written");

    // Act
    follow(&mut context, &service, vec![order]);

    // Assert
    files.read_solution();
    files.report(LIBRARY, outdated);
    context.run_until_parked();
    let while_loading = context.read(|app| has_item(service.read(app), &files, "Sample.Library/Order.cs"));
    files.finish();
    context.run_until_parked();
    assert!(!while_loading);
    assert!(context.read(|app| shows(service.read(app), &files, "Order.cs")));
}

/// Covers OUTSIDE-066 and AGENTS.md rule 25: when a project changes while the files are compared with it, neither change is lost.
#[test]
fn follow_files_when_the_project_changes_meanwhile_should_compare_once_more() {
    // Arrange
    let mut context = TestAppContext::single();
    let files = SampleSolutionFolder::new(0).expect("the files can be written");
    let service = service_showing(&mut context, &files);
    let [order, invoice] = ["Order.cs", "Invoice.cs"].map(|name| files.path(&format!("{LIBRARY}/{name}")));
    fs::write(&order, "").expect("the file can be written");
    fs::write(&invoice, "").expect("the file can be written");

    // Act
    service.update(&mut context, |opened, service_context| {
        opened.follow_files(vec![order].into(), service_context);
        opened.add_items(&[invoice], &[], service_context);
    });
    context.run_until_parked();

    // Assert
    let shown = ["Order.cs", "Invoice.cs"].map(|name| context.read(|app| shows(service.read(app), &files, name)));
    assert_eq!(shown, [true, true]);
}

/// Covers OUTSIDE-066: without a solution there is nothing to compare, and what a solution that was closed waited for does not reach the next one.
#[test]
fn follow_files_when_no_solution_is_open_should_do_nothing() {
    // Arrange
    let mut context = TestAppContext::single();
    let files = SampleSolutionFolder::new(0).expect("the files can be written");
    let service = service_showing(&mut context, &files);
    service.update(&mut context, SolutionService::close);

    // Act
    follow(&mut context, &service, vec![files.path("Sample.Library/Order.cs")]);

    // Assert
    assert!(context.read(|app| service.read(app).session().is_none() && service.read(app).tree().is_none()));
}

/// Covers DIAG-016 and OUTSIDE-066: a save that is finished once the solution file was read is told, and brings a file back into its project that was missing.
#[test]
fn open_load_when_a_cut_off_save_is_finished_should_tell_the_host_of_the_file() {
    // Arrange
    let mut context = TestAppContext::single();
    let files = SampleSolutionFolder::new(0).expect("the files can be written");
    let (service, mut host, client) = solution_with_host(&mut context, &files);
    let order = files.path("Sample.Library/Order.cs");
    fs::write(&order, "").expect("the file can be written");

    // Act
    files.recover_save("Sample.Library/Order.cs");
    context.run_until_parked();

    // Assert
    let told = host.told_changes(&client);
    assert_eq!(told, Some(vec![vec![order.to_string_lossy().into_owned()]]));
    assert!(context.read(|app| shows(service.read(app), &files, "Order.cs")));
}

/// Covers DIAG-016: before the solution file was read the host cannot have read any file of the solution, so nothing is told.
#[test]
fn open_load_when_a_save_is_finished_before_the_solution_was_read_should_tell_nothing() {
    // Arrange
    let mut context = TestAppContext::single();
    let files = SampleSolutionFolder::new(0).expect("the files can be written");
    let fake_host = FakeLanguageHost::default();
    expect_other_threads(&context);
    let client = fake_host.client();
    let mut host = fake_host.start_with_workspace(&client).expect("the host starts");
    context.update(|app| LanguageHost::set(app, client.clone()));

    // Act
    files.recover_save("SampleSolution.slnx");
    let _service = service_showing(&mut context, &files);

    // Assert
    assert_eq!(host.told_changes(&client), Some(Vec::new()));
}

/// Covers FILECMD-044: a project that was read already is read again when the save of its project file is finished afterwards, and no other one is.
#[test]
fn open_load_when_the_save_of_a_project_file_is_finished_later_should_read_that_project_again() {
    // Arrange
    let mut context = TestAppContext::single();
    let files = SampleSolutionFolder::new(0).expect("the files can be written");
    let fake_host = FakeLanguageHost::default();
    expect_other_threads(&context);
    context.update(|app| LanguageHost::set(app, fake_host.client()));
    let service = service_showing(&mut context, &files);
    fs::write(files.path("Sample.Library/Generated.cs"), "").expect("the file can be written");

    // Act
    files.recover_save("Sample.Library/Sample.Library.csproj");
    context.run_until_parked();

    // Assert
    let mut host = ready_host(&fake_host).expect("the first message starts a host");
    let (request_id, projects) = next_evaluation(&mut host).expect("the project is read again");
    assert_eq!(projects, [files.project_path(LIBRARY).to_string_lossy().into_owned()]);
    answer_evaluation(&mut host, request_id, &files, files.evaluation(LIBRARY)).expect("the client reads the host's messages");
    let shown_files = Rc::new(files);
    let waited_files = Rc::clone(&shown_files);
    wait_until(&context, &service, move |opened| shows(opened, &waited_files, "Generated.cs"));
}
