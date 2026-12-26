//! Integration tests for [`SolutionService::follow_files`] with files that projects or the solution are made from: how what a Git operation changed in them
//! gets into the open solution, its tree and the language host (specs/shell/changes-outside.md, "Project and solution files").

use std::{cell::RefCell, fs, path::PathBuf, rc::Rc, sync::Arc, time::Duration};

use gpui::{AppContext as _, Entity, TestAppContext};
use rustide_commands::CommandOrigin;
use rustide_host_protocol::{EvaluateProjectsResponse, EvaluationCompletion, MessageFromHost, MessageToHost, ProjectEvaluationOutcome};
use rustide_user_interface::{
    CommandDispatcher, DocumentWell, Evaluations, LanguageHost, SolutionEvent, SolutionService, StatusMessage, fixtures::expect_other_threads,
    register_shell_commands,
};
use rustide_workspace::{
    AgentChange, EvaluationWork, HostLaunchOptions, LanguageHostClient, NodeKey, NodeKind, ProjectState, SolutionSession,
    fixtures::{FakeHostProcess, FakeLanguageHost, SampleSolutionFolder},
};

use crate::solution_service_added_items::{answer_evaluation_of, loaded_project, next_evaluation, wait_until};

/// The projects of the solution that hold files.
const PROJECTS: [&str; 3] = ["Sample.Library", "Sample.Listing", "Sample.Standard"];

/// The project whose files most tests change.
const LIBRARY: &str = "Sample.Library";

/// The name of the solution file.
const SOLUTION: &str = "SampleSolution.slnx";

/// How long the changes that make one evaluation can lie apart, and a little more (OUTSIDE-070).
const PAUSE: Duration = Duration::from_millis(600);

/// An open solution with a language host that the test plays.
struct Opened {
    /// The application.
    context: TestAppContext,
    /// The files of the solution.
    files: Rc<SampleSolutionFolder>,
    /// The service that has it open.
    service: Entity<SolutionService>,
    /// The language host.
    host: FakeHostProcess,
    /// The client of the language host, which keeps it running.
    _client: LanguageHostClient,
    /// What the service has told so far.
    heard: Rc<RefCell<Vec<SolutionEvent>>>,
}

impl Opened {
    /// Opens the solution with `further_project_count` projects beside [`PROJECTS`]. Each of [`PROJECTS`] was made from its own file and from those that
    /// `inputs` names for it, relative to the solution's folder; of the others nobody knows it.
    #[expect(clippy::expect_used, reason = "the files must be written and the stand-in for the host must start, or the test that asks for it fails")]
    fn new(further_project_count: usize, inputs: &[(&str, &str)]) -> Self {
        let mut context = TestAppContext::single();
        let files = Rc::new(SampleSolutionFolder::new(further_project_count).expect("the files can be written"));
        for project in PROJECTS {
            fs::create_dir_all(files.path(project)).expect("the folder can be made");
            fs::write(files.project_path(project), "<Project />").expect("the project file can be written");
        }
        let fake_host = FakeLanguageHost::default();
        expect_other_threads(&context);
        let client = fake_host.client();
        let host = fake_host.start_with_workspace(&client).expect("the host starts");
        context.update(|app| LanguageHost::set(app, client.clone()));
        let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
        let service = context.update(|app| app.new(|_| SolutionService::new(options)));
        let load = files.load();
        service.update(&mut context, |opened, service_context| opened.open_load(load, service_context));
        files.read_solution();
        for project in PROJECTS {
            files.report(project, evaluation(&files, project, inputs));
        }
        (0..further_project_count).for_each(|index| files.evaluate_project(&format!("Further{index:04}")));
        files.finish();
        context.run_until_parked();
        let heard: Rc<RefCell<Vec<SolutionEvent>>> = Rc::default();
        let hearing = Rc::clone(&heard);
        context.update(|app| app.subscribe(&service, move |_, event, _| hearing.borrow_mut().push(event.clone())).detach());
        Self { context, files, service, host, _client: client, heard }
    }

    /// Hands over the files `names`, relative to the solution's folder, as a Git operation that has changed them does.
    fn follow(&mut self, names: &[&str]) {
        let paths: Vec<PathBuf> = names.iter().map(|name| self.files.path(name)).collect();
        self.service.update(&mut self.context, |opened, service_context| opened.follow_files(paths.into(), service_context));
        self.context.run_until_parked();
    }

    /// Lets the time pass in which further changes would count for the same evaluation.
    fn pause(&self) {
        self.context.executor().advance_clock(PAUSE);
        self.context.run_until_parked();
    }

    /// Answers the next evaluation, which is for one project, with `outcome` of that project, and returns its name.
    fn answer(&mut self, outcome: impl Fn(&SampleSolutionFolder, &str) -> ProjectEvaluationOutcome) -> Option<String> {
        let (request_id, projects) = next_evaluation(&mut self.host)?;
        let [path] = projects.as_slice() else { return None };
        let path = PathBuf::from(path);
        let name = path.file_stem()?.to_string_lossy().into_owned();
        answer_evaluation_of(&mut self.host, request_id, &path, outcome(&self.files, &name)).ok()?;
        Some(name)
    }

    /// Closes the solution and returns how many evaluations and how many loads of the solution the language host was asked for until then.
    fn count_requests(&mut self) -> Option<(usize, usize)> {
        self.service.update(&mut self.context, SolutionService::close);
        self.host.receive_until(|message| matches!(message, MessageToHost::WorkspaceClosedNotification(_)))?;
        let count = |is_wanted: fn(&MessageToHost) -> bool| self.host.received().iter().filter(|message| is_wanted(message)).count();
        Some((
            count(|message| matches!(message, MessageToHost::EvaluateProjectsRequest(_))),
            count(|message| matches!(message, MessageToHost::OpenWorkspaceRequest(_))),
        ))
    }

    /// Returns the kind and the text of the node of `project`, and the texts of the rows below it, as the tree has them.
    fn node(&self, project: &str) -> Option<(NodeKind, String, Vec<String>)> {
        self.context.read(|app| {
            let tree = self.service.read(app).tree()?;
            let node = tree.node(tree.find(&NodeKey::of_project(&self.files.project_path(project)))?)?;
            let below = node.children().iter().filter_map(|child| tree.node(*child)).map(|child| child.text().to_owned()).collect();
            Some((node.kind(), node.text().to_owned(), below))
        })
    }

    /// Returns the texts of the nodes directly under the solution.
    fn first_rows(&self) -> Vec<String> {
        self.context.read(|app| {
            let tree = self.service.read(app).tree();
            let rows = tree.as_ref().and_then(|shown| Some((shown, shown.node(shown.root())?)));
            rows.map_or_else(Vec::new, |(shown, root)| {
                root.children().iter().filter_map(|child| shown.node(*child)).map(|child| child.text().to_owned()).collect()
            })
        })
    }

    /// Returns what the status bar says.
    fn status(&self) -> String {
        self.context.read(StatusMessage::text).to_string()
    }

    /// Waits until no project is being read any more and the tree has what was found.
    fn wait_until_read(&self) {
        wait_until(&self.context, &self.service, |opened| {
            !opened.is_reading_projects() && opened.tree().map(|tree| tree.version()) == opened.session().map(SolutionSession::version)
        });
    }
}

/// Returns what evaluating `project` gives now, made from its own file and from those that `inputs` names for it.
fn evaluation(files: &SampleSolutionFolder, project: &str, inputs: &[(&str, &str)]) -> ProjectEvaluationOutcome {
    match files.evaluation(project) {
        ProjectEvaluationOutcome::Evaluated { project: mut evaluated } => {
            let imported = inputs.iter().filter(|(name, _)| *name == project).map(|(_, input)| files.path(input));
            let paths = [files.project_path(project)].into_iter().chain(imported);
            evaluated.input_files = Some(paths.map(|path| path.to_string_lossy().into_owned()).collect());
            ProjectEvaluationOutcome::Evaluated { project: evaluated }
        }
        failed @ ProjectEvaluationOutcome::Failed { .. } => failed,
    }
}

/// Returns the outcome of a project that is broken.
fn broken(_: &SampleSolutionFolder, _: &str) -> ProjectEvaluationOutcome {
    ProjectEvaluationOutcome::Failed { message: "the end tag is missing".to_owned() }
}

/// Covers OUTSIDE-070 and OUTSIDE-071: only the changed project is read again, once, however often it changed within half a second, also among a thousand; its
/// old contents stay until then, and the language services load the solution again.
#[test]
fn follow_files_when_a_project_file_changed_should_read_that_project_again_once() {
    // Arrange
    let mut opened = Opened::new(1_000, &[]);
    let name = "Sample.Library/Sample.Library.csproj";
    let standard = opened.context.read(|app| loaded_project(opened.service.read(app), &opened.files, "Sample.Standard"));
    let before = opened.node(LIBRARY);
    fs::write(opened.files.path("Sample.Library/Later.cs"), "").expect("the file can be written");

    // Act
    opened.follow(&[name]);
    opened.follow(&[name, "readme.md"]);
    let is_reading = opened.context.read(|app| opened.service.read(app).is_reading_projects());
    opened.pause();
    let meanwhile = opened.node(LIBRARY);
    let read = opened.answer(|files, project| evaluation(files, project, &[]));
    opened.wait_until_read();

    // Assert
    let after = opened.node(LIBRARY).map_or_else(Vec::new, |(_, _, below)| below);
    let standard_after = opened.context.read(|app| loaded_project(opened.service.read(app), &opened.files, "Sample.Standard"));
    assert!(is_reading, "a project that is about to be read again counts as being read");
    assert_eq!(meanwhile, before);
    assert_eq!(read.as_deref(), Some(LIBRARY));
    assert!(after.contains(&"Later.cs".to_owned()), "{after:?}");
    assert!(standard.zip(standard_after).is_some_and(|(earlier, later)| Arc::ptr_eq(&earlier, &later)));
    assert_eq!(opened.count_requests(), Some((1, 2)));
}

/// Covers OUTSIDE-070: a file that projects import counts for each of them, also when it was not there before or is gone, and for no other project.
#[test]
fn follow_files_when_an_imported_file_changed_should_read_every_project_that_uses_it() {
    for (case, is_there) in [("it is there", true), ("it is gone", false)] {
        // Arrange
        let inputs = [(LIBRARY, "Directory.Build.props"), ("Sample.Standard", "Directory.Build.props"), ("Sample.Listing", "Other/Directory.Build.props")];
        let mut opened = Opened::new(0, &inputs);
        if is_there {
            fs::write(opened.files.path("Directory.Build.props"), "<Project />").expect("the file can be written");
        }

        // Act
        opened.follow(&["Directory.Build.props"]);
        opened.pause();
        let mut read = [(); 2].map(|()| opened.answer(|files, project| evaluation(files, project, &inputs)));
        opened.wait_until_read();

        // Assert
        read.sort();
        assert_eq!(read, [Some(LIBRARY.to_owned()), Some("Sample.Standard".to_owned())], "case: {case}");
        assert_eq!(opened.count_requests(), Some((2, 2)), "case: {case}");
    }
}

/// Covers OUTSIDE-070: files that no project is made from cause no evaluation, whatever their names.
#[test]
fn follow_files_when_no_project_is_made_from_the_file_should_read_nothing() {
    // Arrange
    let mut opened = Opened::new(0, &[]);

    // Act
    opened.follow(&["Elsewhere/Directory.Build.props", "Elsewhere/Other.csproj", "readme.md"]);
    opened.pause();

    // Assert
    assert_eq!(opened.count_requests(), Some((0, 1)));
}

/// Covers OUTSIDE-072 and OUTSIDE-074: a project that cannot be evaluated any more keeps its rows and its place, is marked, and is said in the status bar; it
/// is read again at the next change, and nothing of this is left then.
#[test]
fn follow_files_when_a_project_cannot_be_evaluated_should_keep_its_contents_and_try_again() {
    // Arrange
    let mut opened = Opened::new(0, &[]);
    let name = "Sample.Library/Sample.Library.csproj";
    let (rows_before, before) = (opened.first_rows(), opened.node(LIBRARY).expect("the tree has the project"));
    fs::remove_file(opened.files.path(name)).expect("the file can be deleted");

    // Act
    opened.follow(&[name]);
    opened.pause();
    opened.answer(broken).expect("the project is read again");
    opened.wait_until_read();
    let (while_broken, rows_while_broken, status) = (opened.node(LIBRARY), opened.first_rows(), opened.status());
    fs::write(opened.files.path(name), "<Project />").expect("the file can be written");
    opened.follow(&["Directory.Build.props"]);
    opened.pause();
    let read = opened.answer(|files, project| evaluation(files, project, &[]));
    opened.wait_until_read();

    // Assert
    let marked = format!("{LIBRARY} (unloaded)");
    assert_eq!(while_broken, Some((NodeKind::FailedProject, marked.clone(), before.2.clone())));
    assert_eq!(rows_while_broken.iter().position(|row| *row == marked), rows_before.iter().position(|row| row == LIBRARY));
    assert!(status.contains("Sample.Library.csproj") && status.contains("the end tag is missing"), "{status}");
    assert_eq!(read.as_deref(), Some(LIBRARY));
    assert_eq!(opened.node(LIBRARY), Some(before));
    assert!(!opened.status().contains("the end tag is missing"), "{}", opened.status());
}

/// Covers OUTSIDE-073: projects come and go with the solution file, the others and the active pair stay as they are, only the new one is read, and nobody
/// hears of a project that Rustide itself has added, which would be selected.
#[test]
fn follow_files_when_the_solution_file_changed_should_take_in_what_it_names_now() {
    // Arrange
    let mut opened = Opened::new(0, &[]);
    let path = opened.files.path(SOLUTION);
    let text = fs::read_to_string(&path).expect("the solution file can be read");
    let listing = "<Project Path=\"Sample.Listing/Sample.Listing.csproj\" />";
    let changed = text.replace(listing, "<Folder Name=\"/new/\"><Project Path=\"Sample.Added/Sample.Added.csproj\" /></Folder>");
    fs::write(&path, &changed).expect("the solution file can be written");
    let library = opened.context.read(|app| loaded_project(opened.service.read(app), &opened.files, LIBRARY));
    opened.service.update(&mut opened.context, |service, context| service.set_configuration_pair("Debug", "Any CPU", context));
    let pair = opened.context.read(|app| opened.service.read(app).configuration_pair().map(|(name, platform)| (name.to_owned(), platform.to_owned())));

    // Act
    opened.follow(&[SOLUTION]);
    let at_once = opened.first_rows();
    opened.pause();
    let read = opened.answer(|files, project| evaluation(files, project, &[]));
    opened.wait_until_read();

    // Assert
    let library_after = opened.context.read(|app| loaded_project(opened.service.read(app), &opened.files, LIBRARY));
    let pair_after = opened.context.read(|app| opened.service.read(app).configuration_pair().map(|(name, platform)| (name.to_owned(), platform.to_owned())));
    assert!(changed != text, "the solution file names the project that goes");
    assert!(at_once.contains(&"new".to_owned()) && !at_once.contains(&"Sample.Listing".to_owned()), "{at_once:?}");
    assert_eq!(read.as_deref(), Some("Sample.Added"));
    assert!(opened.node("Sample.Added").is_some());
    assert!(library.zip(library_after).is_some_and(|(before, after)| Arc::ptr_eq(&before, &after)));
    assert_eq!(pair_after, pair);
    assert!(!opened.heard.borrow().iter().any(|event| matches!(event, SolutionEvent::ProjectAdded { .. })));
    assert_eq!(opened.count_requests(), Some((1, 2)));
}

/// Covers OUTSIDE-073 and BUILDCONFIG-024: a project that the solution file builds as something else in the active pair now is read again, and no other.
#[test]
fn follow_files_when_the_solution_file_gives_a_project_another_pair_should_read_that_project_again() {
    // Arrange
    let mut opened = Opened::new(0, &[]);
    let path = opened.files.path(SOLUTION);
    let text = fs::read_to_string(&path).expect("the solution file can be read");
    let listing = "<Project Path=\"Sample.Listing/Sample.Listing.csproj\" />";
    let mapped = "<Project Path=\"Sample.Listing/Sample.Listing.csproj\"><Platform Solution=\"*|Any CPU\" Project=\"x64\" /></Project>";
    let changed = text.replace(listing, mapped);
    fs::write(&path, &changed).expect("the solution file can be written");

    // Act
    opened.follow(&[SOLUTION]);
    opened.pause();
    let read = opened.answer(|files, project| evaluation(files, project, &[]));
    opened.wait_until_read();

    // Assert
    assert!(changed != text, "the solution file names the project");
    assert_eq!(read.as_deref(), Some("Sample.Listing"));
    assert_eq!(opened.count_requests(), Some((1, 2)));
}

/// Covers OUTSIDE-073: a solution file that is as it was causes no reading.
#[test]
fn follow_files_when_the_solution_file_says_the_same_should_read_nothing() {
    // Arrange
    let mut opened = Opened::new(0, &[]);

    // Act
    opened.follow(&[SOLUTION]);
    opened.pause();

    // Assert
    assert_eq!(opened.count_requests(), Some((0, 1)));
}

/// Covers OUTSIDE-073 and OUTSIDE-074: a solution file that cannot be read, or is gone, leaves everything as it is, and the status bar says so.
#[test]
fn follow_files_when_the_solution_file_cannot_be_read_should_keep_the_solution() {
    for (case, text) in [("it is broken", Some("<Solution><Folder")), ("it is gone", None)] {
        // Arrange
        let mut opened = Opened::new(0, &[]);
        let path = opened.files.path(SOLUTION);
        text.map_or_else(|| fs::remove_file(&path), |broken_text| fs::write(&path, broken_text)).expect("the solution file can be changed");
        let before = opened.first_rows();

        // Act
        opened.follow(&[SOLUTION]);
        opened.pause();

        // Assert
        assert_eq!(opened.first_rows(), before, "case: {case}");
        assert!(opened.status().contains(SOLUTION), "case: {case}: {}", opened.status());
        assert_eq!(opened.count_requests(), Some((0, 1)), "case: {case}");
    }
}

/// Covers MCPOPTIONS-065 and OUTSIDE-070: when an agent has written what the projects are made from, nothing is read until a person goes on.
#[test]
fn follow_files_when_an_agent_has_written_a_project_file_should_wait_for_a_person() {
    // Arrange
    let mut opened = Opened::new(0, &[]);
    let service = opened.service.clone();
    opened.context.update(|app| {
        let documents = app.new(|_| DocumentWell::new());
        register_shell_commands(app, &service, &documents).expect("the shell commands register");
    });
    let path = opened.files.project_path(LIBRARY);
    opened.context.update(|app| drop(Evaluations::gate(app).begin_writing(AgentChange::of_files([path]))));

    // Act
    opened.follow(&["Sample.Library/Sample.Library.csproj"]);
    opened.pause();
    let is_reading_before = opened.context.read(|app| opened.service.read(app).is_reading_projects());
    let status = opened.status();
    let person =
        opened.context.update(|app| CommandDispatcher::run_for(app, CommandOrigin::User, |user_app| Evaluations::clear(user_app, EvaluationWork::Load)));
    opened.context.run_until_parked();

    // Assert
    assert!(!is_reading_before);
    assert!(status.contains("an AI agent changed files"), "{status}");
    assert!(person.is_ok() && opened.context.read(|app| opened.service.read(app).is_reading_projects()));
}

/// Covers OUTSIDE-070: while the solution loads the change waits, and closing the solution forgets it.
#[test]
fn follow_files_when_the_solution_is_closed_meanwhile_should_read_nothing() {
    // Arrange
    let mut opened = Opened::new(0, &[]);

    // Act
    opened.follow(&["Sample.Library/Sample.Library.csproj"]);
    let requests = opened.count_requests();
    opened.pause();

    // Assert
    assert_eq!(requests, Some((0, 1)));
    assert!(!opened.context.read(|app| opened.service.read(app).is_reading_projects()));
    assert!(opened.context.read(|app| opened.service.read(app).session().is_none()));
}

/// Covers OUTSIDE-072: a language host that gives no answer leaves the project as it was.
#[test]
fn follow_files_when_the_host_gives_no_answer_should_leave_the_project_as_it_was() {
    // Arrange
    let mut opened = Opened::new(0, &[]);
    let before = opened.node(LIBRARY);
    opened.follow(&["Sample.Library/Sample.Library.csproj"]);
    opened.pause();
    let (request_id, _) = next_evaluation(&mut opened.host).expect("the project is read again");
    let completion = EvaluationCompletion::Failed { message: "no SDK was found".to_owned() };
    let response = EvaluateProjectsResponse { request_id, completion };

    // Act
    opened.host.send(&MessageFromHost::EvaluateProjectsResponse(response)).expect("the client reads the host's messages");
    opened.wait_until_read();

    // Assert
    let path = opened.files.project_path(LIBRARY);
    assert_eq!(opened.node(LIBRARY), before);
    assert!(
        opened.context.read(|app| matches!(opened.service.read(app).session().and_then(|session| session.project_state(&path)), Some(ProjectState::Loaded(_))))
    );
}
