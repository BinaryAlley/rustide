//! Integration tests for [`SolutionService`].

use std::{
    cell::{Cell, RefCell},
    env,
    ffi::OsStr,
    fs,
    path::PathBuf,
    rc::Rc,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

use gpui::{App, AppContext as _, Entity, Subscription, TestAppContext, TestDispatcher};
use rustide_commands::{AgentConnectionId, CommandOrigin};
use rustide_host_protocol::{EvaluationCompletion, MessageFromHost, MessageToHost, OpenWorkspaceResponse, WorkspaceClosedNotification};
use rustide_user_interface::{
    CommandDispatcher, Evaluations, LanguageHost, LanguageKnowledge, OPEN_SOLUTIONS, SolutionService, StatusMessage,
    fixtures::{expect_other_threads, switch_agent_permissions_on, switch_mcp},
};
use rustide_workspace::{
    AgentChange, FileNestingChoice, FileNestingSet, HostLaunchOptions, NodeKind, ProjectState, SolutionTree,
    fixtures::{FakeLanguageHost, FakeSolutionLoad, SampleSolutionLoad},
};

use crate::{document_well::shell, file_command_shell::FileCommandShell};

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

/// Covers TESTEXP-114 as far as the solution goes: the service knows whether an agent opened the solution, so that a feature can leave alone what only a
/// person's opening allows.
#[test]
fn is_opened_by_agent_when_a_person_or_an_agent_opened_the_solution_should_say_who_did() {
    for (origin, expected) in [(CommandOrigin::Agent(Some(AgentConnectionId::new(4))), true), (CommandOrigin::User, false)] {
        // Arrange
        let shell = FileCommandShell::new().expect("the shell can be set up");
        let context = &shell.context;
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        context.update(|app| {
            switch_mcp(app, true);
            switch_agent_permissions_on(app, &[OPEN_SOLUTIONS.name]);
        });
        // The solution that the person opened lets the agent use the folder (MCPOPTIONS-059). The other one is opened in a service of its own.
        shell.open_solution_in(folder.path()).expect("the solution can be written");
        let path = folder.path().join("Other.slnx");
        fs::write(&path, "<Solution />").expect("the folder is writable");
        let opened = service(context);
        let before = context.read(|app| opened.read(app).is_opened_by_agent());
        let (signal, ended) = async_channel::bounded::<()>(1);
        let _subscription = context.update(|app| {
            app.observe(&opened, move |observed, observer_app| {
                let observed_service = observed.read(observer_app);
                if observed_service.session().is_some() && !observed_service.is_loading() {
                    signal.close();
                }
            })
        });

        // Act
        context.update(|app| {
            CommandDispatcher::run_for(app, origin, |origin_app| opened.update(origin_app, |this, service_context| this.open(path, service_context)));
        });
        context.executor().allow_parking();
        let _closed = context.foreground_executor().block_test(ended.recv());
        let while_open = context.read(|app| opened.read(app).is_opened_by_agent());
        context.update(|app| opened.update(app, SolutionService::close));
        let after_closing = context.read(|app| opened.read(app).is_opened_by_agent());

        // Assert
        assert!(!before, "case: {origin:?}");
        assert_eq!(while_open, expected, "case: {origin:?}");
        assert!(!after_closing, "case: {origin:?}");
    }
}

/// Covers TESTEXP-114 as far as the solution goes: whoever has the service follow a load that is under way has opened the solution, a person or an agent.
#[test]
fn open_load_when_a_person_or_an_agent_follows_a_load_should_say_who_opened_the_solution() {
    for (origin, expected) in [(CommandOrigin::Agent(None), true), (CommandOrigin::User, false)] {
        // Arrange
        let context = TestAppContext::single();
        let load = FakeSolutionLoad::new("Sample", 1);
        let opened = service(&context);
        let events = load.load();

        // Act
        context.update(|app| {
            CommandDispatcher::run_for(app, origin, |origin_app| opened.update(origin_app, |this, service_context| this.open_load(events, service_context)));
        });
        let while_open = context.read(|app| opened.read(app).is_opened_by_agent());
        context.update(|app| opened.update(app, SolutionService::close));
        let after_closing = context.read(|app| opened.read(app).is_opened_by_agent());

        // Assert
        assert_eq!(while_open, expected, "case: {origin:?}");
        assert!(!after_closing, "case: {origin:?}");
    }
}

/// Covers TESTEXP-121: a feature that asks a host for the built files of the solution learns which configuration and platform are active.
#[test]
fn configuration_pair_when_a_pair_was_chosen_should_return_it_until_the_solution_is_closed() {
    // Arrange
    let mut context = TestAppContext::single();
    let chosen = service(&context);
    let before = context.read(|app| chosen.read(app).configuration_pair().map(|(configuration, platform)| (configuration.to_owned(), platform.to_owned())));

    // Act
    chosen.update(&mut context, |this, service_context| this.set_configuration_pair("Release", "x64", service_context));
    let after = context.read(|app| chosen.read(app).configuration_pair().map(|(configuration, platform)| (configuration.to_owned(), platform.to_owned())));
    chosen.update(&mut context, SolutionService::close);
    let after_closing = context.read(|app| chosen.read(app).configuration_pair().is_some());

    // Assert
    assert_eq!(before, None);
    assert_eq!(after, Some(("Release".to_owned(), "x64".to_owned())));
    assert!(!after_closing);
}

/// Covers SENEST-010 and AGENTS.md rule 24: the choice belongs to the solution, also when that is opened again, and the tree follows it in the background.
#[test]
fn set_file_nesting_when_solutions_are_opened_in_turn_should_keep_the_choice_of_each() {
    // Arrange
    let mut context = TestAppContext::single();
    let opened = service(&context);
    let chosen = FileNestingChoice { is_on: false, set: FileNestingSet::Web };
    let open = |open_context: &mut TestAppContext, load: SampleSolutionLoad| {
        let events = load.load();
        opened.update(open_context, |this, service_context| this.open_load(events, service_context));
        load.finish_everything();
        open_context.run_until_parked();
    };
    let shown =
        |read_context: &TestAppContext| read_context.read(|app| (opened.read(app).file_nesting(), opened.read(app).tree().map(|tree| tree.file_nesting())));
    let set = |set_context: &mut TestAppContext| opened.update(set_context, |this, service_context| this.set_file_nesting(chosen, service_context));
    let without_solution = (set(&mut context), shown(&context));
    open(&mut context, SampleSolutionLoad::new());
    let at_first = shown(&context);

    // Act
    let outcome = set(&mut context);
    let at_once = shown(&context);
    context.run_until_parked();
    let afterwards = shown(&context);
    open(&mut context, SampleSolutionLoad::with_container_project());
    let of_another = shown(&context);
    open(&mut context, SampleSolutionLoad::new());
    let opened_again = shown(&context);

    // Assert
    let usual = FileNestingChoice::default();
    assert_eq!(without_solution, (false, (None, None)), "without a solution there is nothing to choose for");
    assert_eq!(at_first, (Some(usual), Some(usual)));
    assert_eq!((outcome, at_once), (true, (Some(chosen), Some(usual))), "the tree is built in the background");
    assert_eq!(afterwards, (Some(chosen), Some(chosen)));
    assert_eq!(of_another, (Some(usual), Some(usual)));
    assert_eq!(opened_again, (Some(chosen), Some(chosen)));
}

/// Features that belong to no tool window, such as Quick Find, ask the application for its solution.
#[test]
fn main_when_the_shell_is_set_up_should_return_its_service() {
    // Arrange
    let context = TestAppContext::single();
    let before = context.read(SolutionService::main);
    let (solution, _documents, _created) = shell(&context, |_| false).expect("the shell can be set up");

    // Act
    let main = context.read(SolutionService::main);

    // Assert
    assert_eq!((before, main), (None, Some(solution)));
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
    expect_other_threads(&context);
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

/// Covers BUILDCONFIG-021 and BUILDCONFIG-022: opening a solution gives the host its default configuration and platform, setting the same pair again does
/// not read the projects again, and setting another pair opens the workspace in it.
#[test]
fn set_configuration_pair_when_the_pair_changes_should_read_again_and_the_opened_pair_should_not() {
    // Arrange
    let mut context = TestAppContext::single();
    let fake_host = FakeLanguageHost::default();
    expect_other_threads(&context);
    context.update(|app| LanguageHost::set(app, fake_host.client()));
    let service = service(&context);
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Demo.slnx");
    let text = "<Solution>\n  <Configurations>\n    <BuildType Name=\"Debug\" />\n    <BuildType Name=\"Release\" />\n    <Platform Name=\"Any CPU\" />\n    <Platform Name=\"x64\" />\n  </Configurations>\n  <Project Path=\"App/App.csproj\" />\n</Solution>\n";
    fs::write(&path, text).expect("the solution file can be written");
    open_and_wait(&mut context, &service, path, |service| service.session().is_some() && !service.is_loading());
    let mut host = fake_host.next_start().expect("opening the solution sends the host its first message");
    host.send_ready().expect("the client reads the host's messages");
    let message = host.receive_until(|message| matches!(message, MessageToHost::OpenWorkspaceRequest(_)));
    let opened_pair = match message {
        Some(MessageToHost::OpenWorkspaceRequest(request)) => (request.configuration, request.platform),
        other => panic!("the host opens the workspace first: {other:?}"),
    };

    // Act
    let same_pair_reads = service.update(&mut context, |service, service_context| {
        service.set_configuration_pair("Debug", "Any CPU", service_context);
        service.is_reading_projects()
    });
    let other_pair_reads = service.update(&mut context, |service, service_context| {
        service.set_configuration_pair("Release", "x64", service_context);
        service.is_reading_projects()
    });
    let reopened = host.receive_until(|received_message| matches!(received_message, MessageToHost::OpenWorkspaceRequest(_)));
    let (reopened_pair, reopened_request) = match reopened {
        Some(MessageToHost::OpenWorkspaceRequest(request)) => ((request.configuration, request.platform), request.request_id),
        other => panic!("the host opens the workspace in the new pair: {other:?}"),
    };
    host.send(&MessageFromHost::OpenWorkspaceResponse(OpenWorkspaceResponse { request_id: reopened_request, completion: EvaluationCompletion::Completed }))
        .expect("the client reads the host's messages");
    context.run_until_parked();

    // Assert
    assert_eq!(opened_pair, (Some("Debug".to_owned()), Some("Any CPU".to_owned())), "the initial open names the default pair");
    assert!(!same_pair_reads, "the opened pair does not read the projects again");
    assert!(other_pair_reads, "another pair reads the projects again");
    assert_eq!(reopened_pair, (Some("Release".to_owned()), Some("x64".to_owned())));
}

/// Covers BUILDCONFIG-021, as for a remembered pair that is known only after the first reading has begun: what that reading still finds in the old pair, and
/// how it ends, is dropped, so the projects show only what was found in the new one.
#[test]
fn set_configuration_pair_when_the_first_reading_goes_on_should_drop_what_it_still_finds() {
    // Arrange
    let mut context = TestAppContext::single();
    let fake_host = FakeLanguageHost::default();
    expect_other_threads(&context);
    context.update(|app| LanguageHost::set(app, fake_host.client()));
    let service = service(&context);
    let load = FakeSolutionLoad::new("Sample", 2);
    let events = load.load();
    service.update(&mut context, |opened, service_context| opened.open_load(events, service_context));
    load.read_solution();
    load.evaluate_project(0);
    context.run_until_parked();

    // Act
    service.update(&mut context, |opened, service_context| opened.set_configuration_pair("Release", "x64", service_context));
    load.fail_project(0);
    load.evaluate_project(1);
    load.stop();
    context.run_until_parked();

    // Assert
    let states: Vec<_> = context.read(|app| {
        let session = service.read(app).session().expect("the solution is open");
        (0..2).map(|index| session.project_state(&load.project_path(index)).cloned()).collect()
    });
    assert!(matches!(states.as_slice(), [Some(ProjectState::Loaded(_)), Some(ProjectState::Loading)]), "{states:?}");
    let message = context.read(|app| StatusMessage::text(app).to_string());
    assert!(!message.contains("the host is gone"), "{message}");
}
/// Covers BUILDCONFIG-025: the language host refuses a path that is not absolute, so one that a person has started Rustide with, such as `Shop.slnx`, is
/// completed from the folder in which Rustide runs before the solution is opened.
#[test]
fn open_when_the_path_is_relative_should_open_the_file_in_the_current_folder() {
    // Arrange
    let mut context = TestAppContext::single();
    expect_other_threads(&context);
    let service = service(&context);
    let expected = env::current_dir().expect("the test runs in a folder").join("Missing.slnx");

    // Act
    service.update(&mut context, |opened, service_context| opened.open(PathBuf::from("Missing.slnx"), service_context));

    // Assert
    let message = context.read(|app| StatusMessage::text(app).to_string());
    assert!(message.contains(&*expected.to_string_lossy()), "{message}");
}
/// Covers BUILDCONFIG-021: choosing a pair before a solution is open or without a language host keeps the pair for the next open and starts nothing.
#[test]
fn set_configuration_pair_without_a_host_or_solution_should_start_nothing() {
    // Arrange
    let mut context = TestAppContext::single();
    let service = service(&context);

    // Act — no host
    service.update(&mut context, |service, service_context| service.set_configuration_pair("Release", "x64", service_context));
    let reads_without_host = context.read(|app| service.read(app).is_reading_projects());
    let fake_host = FakeLanguageHost::default();
    expect_other_threads(&context);
    context.update(|app| LanguageHost::set(app, fake_host.client()));
    service.update(&mut context, |service, service_context| service.set_configuration_pair("Debug", "Any CPU", service_context));

    // Assert
    assert!(!reads_without_host);
    assert!(fake_host.try_next_start().is_none(), "no host starts until a solution opens");
}

#[test]
fn close_when_a_language_host_is_set_should_close_the_hosts_workspace() {
    // Arrange
    let mut context = TestAppContext::single();
    let fake_host = FakeLanguageHost::default();
    expect_other_threads(&context);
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

/// What an observer of the service read when it was notified.
#[derive(Debug, Clone)]
struct Sighting {
    /// The tree the service gave.
    tree: Option<Arc<SolutionTree>>,
    /// Whether the service said that the solution is loading.
    is_loading: bool,
}

/// Everything an observer read so far, oldest first.
type Sightings = Rc<RefCell<Vec<Sighting>>>;

/// Records what an observer of `service` reads, for as long as the subscription returned lives.
fn record_sightings(context: &TestAppContext, service: &Entity<SolutionService>) -> (Sightings, Subscription) {
    let sightings = Sightings::default();
    let recorded = Rc::clone(&sightings);
    let subscription = context.update(|app| {
        app.observe(service, move |observed, observer_app| {
            let read = observed.read(observer_app);
            recorded.borrow_mut().push(Sighting { tree: read.tree(), is_loading: read.is_loading() });
        })
    });
    (sightings, subscription)
}

/// Returns the different trees in `sightings`, in the order they were seen. A tree built again counts as another one, even
/// when nothing in it changed.
fn trees_in(sightings: &[Sighting]) -> Vec<Arc<SolutionTree>> {
    let mut trees: Vec<Arc<SolutionTree>> = sightings.iter().filter_map(|sighting| sighting.tree.clone()).collect();
    trees.dedup_by(|next, previous| Arc::ptr_eq(next, previous));
    trees
}

/// One node as a tree shows it: its depth, key, kind, text and path.
type Row = (usize, String, NodeKind, String, Option<PathBuf>);

/// Returns everything `tree` shows, in display order: each node's depth, key, kind, text and path. Two trees with the same
/// rows look the same to users and agents, however they were built.
fn rows_of(tree: &SolutionTree) -> Vec<Row> {
    let mut rows = Vec::new();
    let mut pending = vec![(tree.root(), 0)];
    while let Some((node_id, depth)) = pending.pop() {
        let Some(node) = tree.node(node_id) else { continue };
        rows.push((depth, node.key().as_str().to_owned(), node.kind(), node.text().to_owned(), node.path().cloned()));
        pending.extend(node.children().iter().rev().map(|child| (*child, depth + 1)));
    }
    rows
}

/// Returns, for each project of `tree` in display order, its text and whether the tree shows its contents.
fn projects_of(tree: &SolutionTree) -> Vec<(String, bool)> {
    let children = tree.node(tree.root()).map_or_else(Vec::new, |root| root.children().to_vec());
    let nodes = children.into_iter().filter_map(|child| tree.node(child));
    nodes
        .filter(|node| matches!(node.kind(), NodeKind::Project(_) | NodeKind::FailedProject | NodeKind::UnloadedProject))
        .map(|node| (node.text().to_owned(), !node.children().is_empty()))
        .collect()
}

/// Returns how many projects `tree` shows the contents of.
fn loaded_count(tree: &SolutionTree) -> usize {
    projects_of(tree).iter().filter(|(_, has_contents)| *has_contents).count()
}

/// Returns how many tasks wait to run away from the UI thread. Nothing in these tests but the service starts any.
fn waiting_background_tasks(context: &TestAppContext) -> usize {
    let (_, background) = context.dispatcher.scheduler().pending_task_counts();
    background
}

/// Runs the UI thread until it has handed work to the background, or has nothing left to do. The background work does not
/// run.
fn run_ui_thread(context: &TestAppContext) {
    while waiting_background_tasks(context) == 0 && context.executor().tick() {}
}

/// Runs the background work that waits. The UI thread does not run, so it has not heard of any result yet.
fn run_background(context: &TestAppContext) {
    while context.dispatcher.tick(true) {}
}

/// Returns a service that follows `load`.
fn service_following(context: &mut TestAppContext, load: &FakeSolutionLoad) -> Entity<SolutionService> {
    let service = service(context);
    service.update(context, |service, service_context| service.open_load(load.load(), service_context));
    service
}

/// Returns the latest tree of `service`.
fn tree_of(context: &TestAppContext, service: &Entity<SolutionService>) -> Option<Arc<SolutionTree>> {
    context.read(|app| service.read(app).tree())
}

/// How many projects a load has that reports them all at once.
const MANY_PROJECTS: usize = 200;

/// How many times fewer trees than events count as far fewer.
const FAR_FEWER: usize = 10;

#[test]
fn open_load_when_the_solution_was_read_should_show_the_solution_at_once_and_its_tree_after_background_work() {
    // Arrange
    let mut context = TestAppContext::single();
    let load = FakeSolutionLoad::new("Sample", 3);
    let service = service_following(&mut context, &load);
    load.read_solution();

    // Act
    run_ui_thread(&context);

    // Assert
    let name = context.read(|app| service.read(app).session().map(|session| session.solution().name().to_owned()));
    assert_eq!(name.as_deref(), Some("Sample"), "the state changes on the UI thread");
    assert!(tree_of(&context, &service).is_none(), "no background work has run yet");
    context.run_until_parked();
    let tree = tree_of(&context, &service).expect("the tree arrives once background work has run");
    assert_eq!(Some(rows_of(&tree)), load.expected_tree().as_ref().map(rows_of));
}

#[test]
fn open_load_when_a_project_was_evaluated_should_keep_the_finished_tree_until_background_work_replaces_it() {
    // Arrange
    let mut context = TestAppContext::single();
    let load = FakeSolutionLoad::new("Sample", 3);
    let service = service_following(&mut context, &load);
    load.read_solution();
    context.run_until_parked();
    let before = tree_of(&context, &service).expect("the solution was read");
    load.evaluate_project(1);

    // Act
    run_ui_thread(&context);

    // Assert
    let during = tree_of(&context, &service).expect("a load never takes the tree away");
    assert!(Arc::ptr_eq(&during, &before), "no background work has run yet, but the tree shows {} loaded projects", loaded_count(&during));
    context.run_until_parked();
    let after = tree_of(&context, &service).expect("a load never takes the tree away");
    assert!(after.version() > before.version());
    assert_eq!(Some(rows_of(&after)), load.expected_tree().as_ref().map(rows_of));
}

#[test]
fn open_load_when_many_projects_are_reported_at_once_should_show_far_fewer_trees_than_events() {
    // Arrange
    let mut context = TestAppContext::single();
    let load = FakeSolutionLoad::new("Sample", MANY_PROJECTS);
    let service = service_following(&mut context, &load);
    let (sightings, _subscription) = record_sightings(&context, &service);
    load.read_solution();
    (0..MANY_PROJECTS).for_each(|index| load.evaluate_project(index));
    load.finish();

    // Act
    context.run_until_parked();

    // Assert
    let tree = tree_of(&context, &service).expect("the solution was read");
    assert_eq!(loaded_count(&tree), MANY_PROJECTS);
    assert_eq!(Some(rows_of(&tree)), load.expected_tree().as_ref().map(rows_of));
    let tree_count = trees_in(&sightings.borrow()).len();
    assert!(tree_count * FAR_FEWER < MANY_PROJECTS, "{tree_count} trees for {MANY_PROJECTS} projects");
}

/// Each project is reported as soon as an observer has heard of the one before, while the first build still waits to run.
#[test]
fn open_load_when_projects_arrive_one_by_one_while_a_build_waits_should_start_no_other_build() {
    // Arrange
    let mut context = TestAppContext::single();
    let load = Rc::new(FakeSolutionLoad::new("Sample", MANY_PROJECTS));
    let service = service_following(&mut context, &load);
    let (sightings, _subscription) = record_sightings(&context, &service);
    let reported = Rc::new(Cell::new(0));
    let (feeding_load, fed) = (Rc::clone(&load), Rc::clone(&reported));
    let _feeding = context.update(|app| {
        app.observe(&service, move |_, _| {
            if fed.get() < MANY_PROJECTS {
                feeding_load.evaluate_project(fed.get());
                fed.set(fed.get() + 1);
            }
        })
    });
    context.run_until_parked();
    load.read_solution();

    // Act
    let mut most_waiting = 0;
    while tree_of(&context, &service).is_none() && context.executor().tick() {
        most_waiting = most_waiting.max(waiting_background_tasks(&context));
    }
    context.run_until_parked();

    // Assert
    let tree = tree_of(&context, &service).expect("the solution was read");
    assert_eq!(reported.get(), MANY_PROJECTS, "observers hear of every change");
    assert!(most_waiting <= 1, "{most_waiting} builds at the same time");
    let tree_count = trees_in(&sightings.borrow()).len();
    assert!(tree_count * FAR_FEWER < MANY_PROJECTS, "{tree_count} trees for {MANY_PROJECTS} projects");
    assert_eq!(Some(rows_of(&tree)), load.expected_tree().as_ref().map(rows_of));
}

/// The events arrive between the moment a build took its snapshot and the moment the UI thread gets its tree, and no event
/// comes after them to start another build.
#[test]
fn open_load_when_events_arrive_while_a_build_runs_should_cover_them_all_with_a_later_one() {
    // Arrange
    let mut context = TestAppContext::single();
    let load = FakeSolutionLoad::new("Sample", MANY_PROJECTS);
    let service = service_following(&mut context, &load);
    let (sightings, _subscription) = record_sightings(&context, &service);
    load.read_solution();
    run_ui_thread(&context);
    let was_building = waiting_background_tasks(&context) > 0;
    (0..MANY_PROJECTS).for_each(|index| load.evaluate_project(index));
    run_background(&context);

    // Act
    context.run_until_parked();

    // Assert
    assert!(was_building, "reading the solution starts a build in the background");
    let tree = tree_of(&context, &service).expect("the solution was read");
    assert_eq!(Some(rows_of(&tree)), load.expected_tree().as_ref().map(rows_of), "the last event is reflected");
    let tree_count = trees_in(&sightings.borrow()).len();
    assert!(tree_count * FAR_FEWER < MANY_PROJECTS, "{tree_count} trees for {MANY_PROJECTS} projects");
}

/// Runs a load of `project_count` projects under a random order of tasks chosen by `seed`, with events arriving at any
/// moment between them, and returns the load and everything an observer read.
fn run_interleaved(seed: u64, project_count: usize) -> (FakeSolutionLoad, Vec<Sighting>) {
    let mut context = TestAppContext::build(TestDispatcher::new(seed), None);
    let load = FakeSolutionLoad::new("Sample", project_count);
    let service = service_following(&mut context, &load);
    let (sightings, _subscription) = record_sightings(&context, &service);
    let run_some_tasks = || {
        let task_count = context.executor().rng().random_range(0..=3_usize);
        for _ in 0..task_count {
            context.executor().tick();
        }
    };
    load.read_solution();
    for index in 0..project_count {
        run_some_tasks();
        load.evaluate_project(index);
    }
    run_some_tasks();
    load.finish();
    context.run_until_parked();
    let read_by_observer = sightings.borrow().clone();
    (load, read_by_observer)
}

#[test]
fn open_load_when_events_and_builds_interleave_should_never_show_an_older_tree_after_a_newer_one() {
    for seed in 0..10 {
        // Act
        let (load, sightings) = run_interleaved(seed, 60);

        // Assert
        let trees = trees_in(&sightings);
        assert!(trees.windows(2).all(|pair| pair[0].version() <= pair[1].version()), "seed {seed}: versions go back");
        assert!(trees.windows(2).all(|pair| loaded_count(&pair[0]) <= loaded_count(&pair[1])), "seed {seed}: projects disappear");
        assert!(trees.iter().any(|tree| (1..60).contains(&loaded_count(tree))), "seed {seed}: the tree grows before the load ends");
        assert_eq!(trees.last().map(|tree| rows_of(tree)), load.expected_tree().as_ref().map(rows_of), "seed {seed}");
    }
}

/// Save asks the tree which files belong to what is selected.
#[test]
fn contains_file_when_events_and_builds_interleave_should_match_the_projects_each_tree_shows_loaded() {
    for seed in 0..10 {
        // Act
        let (load, sightings) = run_interleaved(seed, 60);

        // Assert
        for tree in trees_in(&sightings) {
            let project_nodes: Vec<_> = tree.node(tree.root()).map_or_else(Vec::new, |root| root.children().to_vec());
            let project_nodes = project_nodes.into_iter().filter(|child| tree.node(*child).is_some_and(|node| matches!(node.kind(), NodeKind::Project(_))));
            for (index, (project_node, (name, is_loaded))) in project_nodes.zip(projects_of(&tree)).enumerate() {
                let file = load.project_file(index);
                let version = tree.version();
                assert_eq!(Some(OsStr::new(&name)), load.project_path(index).file_stem());
                assert_eq!(tree.contains_file(project_node, &file), is_loaded, "seed {seed}, version {version}: {name}");
                assert_eq!(tree.contains_file(tree.root(), &file), is_loaded, "seed {seed}, version {version}: the solution and {name}");
                assert!(tree.contains_file(project_node, &load.project_path(index)), "seed {seed}, version {version}: the project file of {name}");
            }
        }
    }
}

/// Sends one event of a load.
type Step = fn(&FakeSolutionLoad);

/// An agent, like the tests that wait for a solution, takes the end of loading to mean that the tree is complete.
#[test]
fn is_loading_when_the_load_ends_while_a_build_runs_should_stay_true_until_the_tree_is_complete() {
    let endings: [(&str, Step); 2] = [("the load finishes", FakeSolutionLoad::finish), ("the host stops", FakeSolutionLoad::stop)];
    for (case, end) in endings {
        // Arrange
        let mut context = TestAppContext::single();
        let load = FakeSolutionLoad::new("Sample", 3);
        let service = service_following(&mut context, &load);
        let (sightings, _subscription) = record_sightings(&context, &service);
        load.read_solution();
        run_ui_thread(&context);
        let was_building = waiting_background_tasks(&context) > 0;
        (0..2).for_each(|index| load.evaluate_project(index));
        end(&load);
        run_background(&context);

        // Act
        context.run_until_parked();

        // Assert
        assert!(was_building, "case: {case}: reading the solution starts a build in the background");
        let expected = load.expected_tree().as_ref().map(rows_of);
        let after_the_end: Vec<_> = sightings.borrow().iter().filter(|sighting| !sighting.is_loading).cloned().collect();
        assert!(!after_the_end.is_empty(), "case: {case}: observers hear that loading ended");
        for sighting in after_the_end {
            assert_eq!(sighting.tree.as_deref().map(rows_of), expected, "case: {case}");
        }
        assert!(!context.read(|app| service.read(app).is_loading()), "case: {case}");
    }
}

#[test]
fn open_load_when_events_settle_should_show_the_tree_built_directly_from_the_same_state() {
    let cases: [(&str, &[Step]); 5] = [
        (
            "every project loads",
            &[
                |load| load.read_solution(),
                |load| load.evaluate_project(2),
                |load| load.evaluate_project(0),
                |load| load.evaluate_project(1),
                |load| load.finish(),
            ],
        ),
        (
            "a project fails, then loads",
            &[|load| load.read_solution(), |load| load.fail_project(1), |load| load.evaluate_project(0), |load| load.evaluate_project(1), |load| load.finish()],
        ),
        (
            "a project loads, then fails",
            &[|load| load.read_solution(), |load| load.evaluate_project(1), |load| load.evaluate_project(0), |load| load.fail_project(1), |load| load.finish()],
        ),
        ("the host stops before the rest", &[|load| load.read_solution(), |load| load.evaluate_project(1), |load| load.stop()]),
        ("the host stops at once", &[|load| load.read_solution(), |load| load.stop()]),
    ];

    for (case, steps) in cases {
        for settles_between in [true, false] {
            // Arrange
            let mut context = TestAppContext::single();
            let load = FakeSolutionLoad::new("Sample", 3);
            let service = service_following(&mut context, &load);
            for step in steps {
                step(&load);
                if settles_between {
                    context.run_until_parked();
                    let shown = tree_of(&context, &service).map(|tree| shown_and_known(&tree, &load));
                    assert_eq!(shown, load.expected_tree().map(|tree| shown_and_known(&tree, &load)), "case: {case}");
                }
            }

            // Act
            context.run_until_parked();

            // Assert
            let shown = tree_of(&context, &service).map(|tree| shown_and_known(&tree, &load));
            assert!(shown.is_some(), "case: {case}: the solution was read");
            assert_eq!(shown, load.expected_tree().map(|tree| shown_and_known(&tree, &load)), "case: {case}");
            assert!(!context.read(|app| service.read(app).is_loading()), "case: {case}");
        }
    }
}

/// Returns everything `tree` shows and, for each of the three projects of `load`, whether the tree knows its file.
fn shown_and_known(tree: &SolutionTree, load: &FakeSolutionLoad) -> (Vec<Row>, Vec<bool>) {
    (rows_of(tree), (0..3).map(|index| tree.contains_file(tree.root(), &load.project_file(index))).collect())
}

/// Brings a build in flight to the moment a test wants.
type ReachMoment = fn(&TestAppContext);

/// Two moments of a build in flight, each with what brings the test there after the solution was read: the build waits to
/// run, and the build is done but the UI thread does not know yet.
const BUILD_MOMENTS: [(&str, ReachMoment); 2] = [("the build waits", |_| {}), ("the build is done", run_background)];

#[test]
fn close_when_a_build_is_in_flight_should_never_show_its_tree() {
    for (case, reach_moment) in BUILD_MOMENTS {
        // Arrange
        let mut context = TestAppContext::single();
        let load = FakeSolutionLoad::new("Sample", 3);
        let service = service_following(&mut context, &load);
        load.read_solution();
        run_ui_thread(&context);
        let was_building = waiting_background_tasks(&context) > 0;
        reach_moment(&context);
        let (sightings, _subscription) = record_sightings(&context, &service);

        // Act
        service.update(&mut context, SolutionService::close);

        // Assert
        load.evaluate_project(0);
        load.finish();
        context.run_until_parked();
        assert!(was_building, "case: {case}: reading the solution starts a build in the background");
        assert_eq!(trees_in(&sightings.borrow()).len(), 0, "case: {case}");
        let is_closed = context.read(|app| service.read(app).session().is_none() && service.read(app).tree().is_none() && !service.read(app).is_loading());
        assert!(is_closed, "case: {case}");
    }
}

/// Opening the same solution again is the case where the old tree looks like it belongs.
#[test]
fn open_load_when_a_build_of_the_solution_before_is_in_flight_should_show_only_trees_of_the_new_load() {
    for (case, reach_moment) in BUILD_MOMENTS {
        for next_name in ["Other", "Sample"] {
            // Arrange
            let mut context = TestAppContext::single();
            let load = FakeSolutionLoad::new("Sample", 3);
            let next_load = FakeSolutionLoad::new(next_name, 3);
            let service = service_following(&mut context, &load);
            load.read_solution();
            context.run_until_parked();
            load.evaluate_project(0);
            run_ui_thread(&context);
            let was_building = waiting_background_tasks(&context) > 0;
            reach_moment(&context);
            let (sightings, _subscription) = record_sightings(&context, &service);

            // Act
            service.update(&mut context, |service, service_context| service.open_load(next_load.load(), service_context));

            // Assert
            load.evaluate_project(1);
            next_load.read_solution();
            context.run_until_parked();
            assert!(was_building, "case: {case}, then {next_name}: evaluating a project starts a build in the background");
            let expected = next_load.expected_tree().as_ref().map(rows_of);
            let trees = trees_in(&sightings.borrow());
            assert!(trees.iter().all(|tree| Some(rows_of(tree)) == expected), "case: {case}, then {next_name}: a tree of the load before was shown");
            assert_eq!(tree_of(&context, &service).as_deref().map(rows_of), expected, "case: {case}, then {next_name}");
        }
    }
}

#[test]
fn open_load_when_the_solution_cannot_be_read_should_end_loading_without_a_tree() {
    // Arrange
    let mut context = TestAppContext::single();
    let load = FakeSolutionLoad::new("Sample", 3);
    let service = service_following(&mut context, &load);
    load.stop();

    // Act
    context.run_until_parked();

    // Assert
    assert!(context.read(|app| service.read(app).session().is_none() && service.read(app).tree().is_none() && !service.read(app).is_loading()));
    assert!(context.read(StatusMessage::text).contains("could not be loaded"));
}

/// Covers NEWPROJ-101: why a solution could not be loaded is known until it closes, and nothing is known of one that was loaded.
#[test]
fn load_failure_when_a_solution_could_not_be_loaded_should_return_the_reason_until_it_closes() {
    for is_loaded in [true, false] {
        // Arrange
        let mut context = TestAppContext::single();
        let load = FakeSolutionLoad::new("Sample", 0);
        let service = service_following(&mut context, &load);
        if is_loaded {
            load.finish();
        } else {
            load.stop();
        }

        // Act
        context.run_until_parked();
        let after_the_load = context.read(|app| service.read(app).load_failure().map(str::to_owned));
        context.update(|app| service.update(app, SolutionService::close));

        // Assert
        let is_named = after_the_load.as_ref().map(|reason| reason.contains("could not be loaded"));
        assert_eq!(is_named, (!is_loaded).then_some(true), "loaded: {is_loaded}: {after_the_load:?}");
        assert!(context.read(|app| service.read(app).load_failure().is_none()), "loaded: {is_loaded}");
    }
}

/// Returns how many projects the session of `service` knows as loaded.
fn loaded_in_session(context: &TestAppContext, service: &Entity<SolutionService>, load: &FakeSolutionLoad, project_count: usize) -> usize {
    context.read(|app| {
        let session = service.read(app).session();
        let is_loaded = |index: &usize| matches!(session.and_then(|open| open.project_state(&load.project_path(*index))), Some(ProjectState::Loaded(_)));
        (0..project_count).filter(is_loaded).count()
    })
}

/// The UI thread handles input and paints between two tasks, never in the middle of one.
#[test]
fn open_load_when_many_projects_are_reported_at_once_should_apply_them_in_several_turns_of_the_ui_thread() {
    // Arrange
    let mut context = TestAppContext::single();
    let load = FakeSolutionLoad::new("Sample", MANY_PROJECTS);
    let service = service_following(&mut context, &load);
    load.read_solution();
    (0..MANY_PROJECTS).for_each(|index| load.evaluate_project(index));
    let mut counts = vec![0];

    // Act
    while context.executor().tick() {
        counts.push(loaded_in_session(&context, &service, &load, MANY_PROJECTS));
    }

    // Assert
    let largest_turn = counts.windows(2).map(|pair| pair[1] - pair[0]).max();
    assert_eq!(counts.last(), Some(&MANY_PROJECTS));
    assert!(largest_turn.is_some_and(|turn| turn * 2 <= MANY_PROJECTS), "one turn applied {largest_turn:?} of {MANY_PROJECTS} projects");
}

#[test]
fn open_load_when_the_load_ends_while_a_build_runs_should_tell_the_outcome_only_once_the_tree_is_complete() {
    let endings: [(&str, Step, &str); 2] =
        [("the load finishes", FakeSolutionLoad::finish, StatusMessage::READY), ("the host stops", FakeSolutionLoad::stop, "could not be loaded")];
    for (case, end, outcome) in endings {
        // Arrange
        let mut context = TestAppContext::single();
        let load = FakeSolutionLoad::new("Sample", 3);
        let service = service_following(&mut context, &load);
        let status = |status_context: &TestAppContext| {
            let is_loading = status_context.read(|app| service.read(app).is_loading());
            (is_loading, status_context.read(StatusMessage::text).contains(outcome))
        };
        let mut seen = vec![status(&context)];
        load.read_solution();
        run_ui_thread(&context);
        load.evaluate_project(0);
        end(&load);

        // Act
        while context.executor().tick() {
            seen.push(status(&context));
        }

        // Assert
        assert!(seen.iter().all(|(is_loading, tells_outcome)| is_loading != tells_outcome), "case: {case}: {seen:?}");
        assert_eq!((seen.first(), seen.last()), (Some(&(true, false)), Some(&(false, true))), "case: {case}");
    }
}

/// Makes a service let go of the tree it shows.
type Replace = fn(&mut TestAppContext, &Entity<SolutionService>, &FakeSolutionLoad);

/// Freeing the tree of a large solution takes long, so the UI thread must not be the one to do it.
#[test]
fn tree_when_it_is_replaced_or_its_solution_closes_should_be_freed_by_background_work() {
    let replacements: [(&str, Replace); 2] = [
        ("a project loads", |context, service, load| {
            let before = tree_of(context, service).map(|tree| tree.version());
            load.evaluate_project(0);
            while tree_of(context, service).map(|tree| tree.version()) == before && context.executor().tick() {}
        }),
        ("the solution closes", |context, service, _| service.update(context, SolutionService::close)),
    ];
    for (case, replace) in replacements {
        // Arrange
        let mut context = TestAppContext::single();
        let load = FakeSolutionLoad::new("Sample", 3);
        let service = service_following(&mut context, &load);
        load.read_solution();
        context.run_until_parked();
        let replaced = tree_of(&context, &service).map(|tree| Arc::downgrade(&tree)).expect("the solution was read");

        // Act
        replace(&mut context, &service, &load);

        // Assert
        assert!(replaced.upgrade().is_some(), "case: {case}: the UI thread freed the tree");
        context.run_until_parked();
        assert!(replaced.upgrade().is_none(), "case: {case}: nothing freed the tree");
    }
}

/// Covers REFHINT-015: the language services are loading from the moment the solution is opened until the host has answered, or the solution is closed.
#[test]
fn open_when_a_language_host_is_set_should_say_that_it_is_loading_until_the_host_has_answered() {
    for is_closed in [false, true] {
        // Arrange
        let mut context = TestAppContext::single();
        let fake_host = FakeLanguageHost::default();
        expect_other_threads(&context);
        context.update(|app| LanguageHost::set(app, fake_host.client()));
        let service = service(&context);
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        let path = folder.path().join("Empty.slnx");
        fs::write(&path, "<Solution />").expect("the solution file can be written");

        // Act
        service.update(&mut context, |opening, opening_context| opening.open(path.clone(), opening_context));

        // Assert
        assert!(context.read(LanguageKnowledge::is_loading), "right after opening");
        open_and_wait(&mut context, &service, path, |service| service.session().is_some() && !service.is_loading());
        let mut host = fake_host.next_start().expect("opening the solution sends the host its first message");
        host.send_ready().expect("the client reads the host's messages");
        let Some(MessageToHost::OpenWorkspaceRequest(request)) = host.receive_until(|message| matches!(message, MessageToHost::OpenWorkspaceRequest(_))) else {
            panic!("the service opens the workspace");
        };
        assert!(context.read(LanguageKnowledge::is_loading), "the host has not answered");
        if is_closed {
            service.update(&mut context, SolutionService::close);
        } else {
            let response = OpenWorkspaceResponse { request_id: request.request_id, completion: EvaluationCompletion::Completed };
            host.send(&MessageFromHost::OpenWorkspaceResponse(response)).expect("the client reads the host's messages");
        }
        let deadline = Instant::now() + Duration::from_secs(20);
        while context.read(LanguageKnowledge::is_loading) && Instant::now() < deadline {
            context.run_until_parked();
            thread::park_timeout(Duration::from_millis(5));
        }
        assert!(!context.read(LanguageKnowledge::is_loading), "closed: {is_closed}");
    }
}

/// Lets `context` work until `is_done` holds, and returns whether it does.
fn wait_until(context: &TestAppContext, is_done: impl Fn(&App) -> bool) -> bool {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !context.read(|app| is_done(app)) && Instant::now() < deadline {
        context.run_until_parked();
        thread::park_timeout(Duration::from_millis(5));
    }
    context.read(|app| is_done(app))
}

/// Covers RENAME-004: the solution is missing while it is loaded again for another configuration, though what is known from before is still shown, and also
/// while it waits for a person.
#[test]
fn lacks_solution_when_it_is_loaded_again_or_waits_should_say_so_until_the_host_has_it() {
    for waits in [false, true] {
        // Arrange
        let mut context = TestAppContext::single();
        let fake_host = FakeLanguageHost::default();
        expect_other_threads(&context);
        context.update(|app| LanguageHost::set(app, fake_host.client()));
        let service = service(&context);
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        let path = folder.path().join("Empty.slnx");
        fs::write(&path, "<Solution />").expect("the solution file can be written");
        open_and_wait(&mut context, &service, path, |service| service.session().is_some() && !service.is_loading());
        let mut host = fake_host.next_start().expect("opening the solution sends the host its first message");
        host.send_ready().expect("the client reads the host's messages");
        let mut answer_load = || {
            let Some(MessageToHost::OpenWorkspaceRequest(request)) = host.receive_until(|message| matches!(message, MessageToHost::OpenWorkspaceRequest(_)))
            else {
                panic!("the service opens the workspace");
            };
            let response = OpenWorkspaceResponse { request_id: request.request_id, completion: EvaluationCompletion::Completed };
            host.send(&MessageFromHost::OpenWorkspaceResponse(response)).expect("the client reads the host's messages");
        };
        answer_load();
        assert!(wait_until(&context, |app| !LanguageKnowledge::lacks_solution(app)), "the host has the solution");
        let gate = context.update(Evaluations::gate);
        if waits {
            drop(gate.begin_writing(AgentChange::of_files([folder.path().join("Directory.Build.props")])));
        }

        // Act
        if waits {
            service.update(&mut context, SolutionService::load_language_services_again);
        } else {
            service.update(&mut context, |loading, loading_context| loading.set_configuration_pair("Release", "Any CPU", loading_context));
        }

        // Assert
        let now = context.read(|app| (LanguageKnowledge::is_loading(app), LanguageKnowledge::lacks_solution(app), LanguageKnowledge::waits_for_person(app)));
        assert_eq!(now, (false, !waits, waits));
        if waits {
            service.update(&mut context, SolutionService::close);
        } else {
            answer_load();
        }
        assert!(wait_until(&context, |app| !LanguageKnowledge::lacks_solution(app) && !LanguageKnowledge::waits_for_person(app)), "waits: {waits}");
    }
}

/// Covers REFHINT-015: a solution that cannot be read is not being loaded for ever.
#[test]
fn open_when_the_solution_cannot_be_read_should_not_stay_loading() {
    // Arrange
    let mut context = TestAppContext::single();
    let fake_host = FakeLanguageHost::default();
    expect_other_threads(&context);
    context.update(|app| LanguageHost::set(app, fake_host.client()));
    let service = service(&context);
    let folder = tempfile::tempdir().expect("a temporary folder can be created");

    // Act
    open_and_wait(&mut context, &service, folder.path().join("Missing.slnx"), |service| !service.is_loading());

    // Assert
    assert!(!context.read(LanguageKnowledge::is_loading));
}
