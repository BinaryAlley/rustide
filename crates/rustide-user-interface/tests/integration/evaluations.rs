//! Integration tests for [`Evaluations`] and what follows it: whoever wants projects evaluated is asked about in one place, and what Rustide would read by
//! itself waits for a person once an agent has written what the projects are made from (specs/options/mcp-page.md, MCPOPTIONS-061, MCPOPTIONS-065 and
//! MCPOPTIONS-066).

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use gpui::App;
use rustide_commands::CommandOrigin;
use rustide_host_protocol::{EvaluateProjectsResponse, EvaluationCompletion, MessageFromHost, MessageToHost, ProjectEvaluatedNotification, RequestId};
use rustide_text::{ByteOffset, LineIndex, TextEncoding, TextPosition};
use rustide_user_interface::{
    CommandDispatcher, Evaluations, LanguageHost, OPEN_SOLUTIONS, OpenSolutionSaves, RUN_PROGRAMS, SolutionService, StatusMessage,
    fixtures::expect_other_threads,
};
use rustide_workspace::{
    AgentChange, EvaluationWork,
    fixtures::{FakeHostProcess, FakeLanguageHost, SampleSolutionFolder},
};

use crate::{fake_document_view::report_insertion, file_command_shell::FileCommandShell};

/// An agent without folders of its own.
const AGENT: CommandOrigin = CommandOrigin::Agent(None);

/// What the status bar says while Rustide waits for a person (MCPOPTIONS-065).
const WAITING: &str = "Rustide has not read the projects again, because an AI agent changed files that they are built from. Build the solution or open it \
                       again to go on.";

/// A project of the solution.
const LIBRARY: &str = "Sample.Library";

/// Another one.
const STANDARD: &str = "Sample.Standard";

/// A shell in which `files` are open and loaded, with a language host that the test plays.
pub(crate) struct EvaluatedSolution {
    /// The shell.
    pub(crate) shell: FileCommandShell,
    /// The files of the solution.
    pub(crate) files: SampleSolutionFolder,
    /// Starts the language host.
    pub(crate) host: FakeLanguageHost,
}

impl EvaluatedSolution {
    /// Opens the solution.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up or the files could not be written.
    pub(crate) fn new() -> Result<Self, String> {
        let shell = FileCommandShell::new()?;
        let files = SampleSolutionFolder::new(0).map_err(|error| error.to_string())?;
        let host = FakeLanguageHost::default();
        expect_other_threads(&shell.context);
        let load = files.load();
        shell.context.update(|app| {
            LanguageHost::set(app, host.client());
            shell.solution.update(app, |service, context| service.open_load(load, context));
        });
        files.finish_everything();
        shell.context.run_until_parked();
        Ok(Self { shell, files, host })
    }

    /// Notes that an agent has written the file of the library.
    fn write_library_as_an_agent(&self) {
        let path = self.files.project_path(LIBRARY);
        self.run_for(AGENT, |app| drop(Evaluations::note_writing(app, AgentChange::of_files([path]))));
    }

    /// Does `work` on behalf of `origin`, and lets what it started settle.
    pub(crate) fn run_for<T>(&self, origin: CommandOrigin, work: impl FnOnce(&mut App) -> T) -> T {
        let result = self.shell.context.update(|app| CommandDispatcher::run_for(app, origin, work));
        self.shell.context.run_until_parked();
        result
    }

    /// Adds a file to `project` on behalf of `origin`, as a file operation does.
    ///
    /// # Errors
    ///
    /// Returns why the file could not be written.
    fn add_file(&self, origin: CommandOrigin, project: &str) -> io::Result<()> {
        let path = self.files.path(&format!("{project}/Order.cs"));
        fs::write(&path, "")?;
        self.run_for(origin, |app| self.shell.solution.update(app, |service, context| service.add_items(&[path], &[], context)));
        Ok(())
    }

    /// Returns the host that was started, ready to answer.
    pub(crate) fn ready_host(&self) -> Option<FakeHostProcess> {
        let mut host = self.host.next_start()?;
        host.send_ready().ok()?;
        Some(host)
    }

    /// Returns what the status bar says.
    pub(crate) fn status(&self) -> String {
        self.shell.context.read(|app| StatusMessage::text(app).to_string())
    }

    /// Says that the last evaluation of the library read the file at `path`.
    fn note_as_input(&self, path: &Path) {
        self.shell.context.update(|app| Evaluations::gate(app).set_inputs(&self.files.project_path(LIBRARY), Some(vec![path.to_path_buf()])));
    }

    /// Waits until no project is being read any more.
    pub(crate) fn wait_for_the_end_of_reading(&self) {
        let (signal, done) = async_channel::bounded::<()>(1);
        let is_done = |service: &SolutionService| !service.is_reading_projects();
        let context = &self.shell.context;
        let _subscription = context.update(|app| {
            app.observe(&self.shell.solution, move |changed, observer_app| {
                if is_done(changed.read(observer_app)) {
                    signal.close();
                }
            })
        });
        context.executor().allow_parking();
        let _closed = context.foreground_executor().block_test(done.recv());
    }

    /// Returns the path of the file of `project` as the protocol carries it.
    pub(crate) fn project_text(&self, project: &str) -> String {
        self.files.project_path(project).to_string_lossy().into_owned()
    }
}

/// Returns the next evaluation that `host` is asked for, with the only project it names.
fn next_evaluation(host: &mut FakeHostProcess) -> Option<(RequestId, String)> {
    let message = host.receive_until(|message| matches!(message, MessageToHost::EvaluateProjectsRequest(_)))?;
    if let MessageToHost::EvaluateProjectsRequest(request) = message { Some((request.request_id, request.project_paths.concat())) } else { None }
}

/// Covers MCPOPTIONS-066: the cause is whoever is behind what runs, the reasons name what an agent lacks, and nobody in particular counts as Rustide.
#[test]
fn clear_when_an_agent_has_written_a_project_file_should_ask_who_is_behind_it() {
    // Arrange
    let solution = EvaluatedSolution::new().expect("the solution can be opened");
    solution.write_library_as_an_agent();
    let build = |names_on: &[&'static str]| {
        let names_on = names_on.iter().copied().collect();
        solution.shell.context.update(|app| {
            CommandDispatcher::run_with_permissions(app, AGENT, names_on, |agent_app| Evaluations::clear(agent_app, EvaluationWork::Build).map(drop))
        })
    };

    // Act
    let [bare, runner] = [build(&[]), build(&[RUN_PROGRAMS.name])].map(|result| result.err().unwrap_or_default());
    let trusted = build(&[RUN_PROGRAMS.name, OPEN_SOLUTIONS.name]);
    let by_nobody = solution.shell.context.update(|app| Evaluations::clear(app, EvaluationWork::Build).map(drop));
    let by_a_person = solution.run_for(CommandOrigin::User, |app| Evaluations::clear(app, EvaluationWork::Build).map(drop));
    let afterwards = solution.shell.context.update(|app| Evaluations::clear(app, EvaluationWork::Build).map(drop));

    // Assert
    assert!(bare.contains("Run Programs") && runner.contains("Open Solutions"), "{bare}\n{runner}");
    assert_eq!((trusted, by_nobody), (Ok(()), Err(WAITING.to_owned())));
    assert_eq!((by_a_person, afterwards), (Ok(()), Ok(())), "a person's build accepts what is there");
}

/// Covers MCPOPTIONS-065: Rustide reads nothing by itself, says why, and goes on after the project that a person adds to, without a question.
#[test]
fn add_items_when_an_agent_has_written_a_project_file_should_wait_until_a_person_does_something_that_evaluates() {
    // Arrange
    let solution = EvaluatedSolution::new().expect("the solution can be opened");
    solution.write_library_as_an_agent();

    // Act
    solution.add_file(CommandOrigin::Rustide, LIBRARY).expect("the file can be written");
    let waiting = solution.status();
    let has_started = solution.host.try_next_start().is_some();
    solution.add_file(CommandOrigin::User, STANDARD).expect("the file can be written");

    // Assert
    let mut host = solution.ready_host().expect("a message starts a host");
    let evaluated = [(); 2].map(|()| next_evaluation(&mut host).map(|(_, project)| project));
    assert_eq!((waiting.as_str(), has_started), (WAITING, false));
    assert_eq!(evaluated, [STANDARD, LIBRARY].map(|project| Some(solution.project_text(project))));
    assert_ne!(solution.status(), WAITING);
}

/// Covers OUTSIDE-066 and MCPOPTIONS-065: what a Git operation added shows, but nothing is read again for it until a person goes on, neither the project nor,
/// with very many files, the whole solution.
#[test]
fn follow_files_when_an_agent_has_written_a_project_file_should_show_the_files_and_wait_for_a_person() {
    for count in [1, 1_001] {
        // Arrange
        let solution = EvaluatedSolution::new().expect("the solution can be opened");
        solution.write_library_as_an_agent();
        let paths: Vec<PathBuf> = (0..count).map(|number| solution.files.path(&format!("{LIBRARY}/Many{number}.cs"))).collect();
        paths.iter().try_for_each(|path| fs::write(path, "")).expect("the files can be written");

        // Act
        solution.run_for(CommandOrigin::Rustide, |app| solution.shell.solution.update(app, |service, context| service.follow_files(paths.into(), context)));

        // Assert
        let new_file = solution.files.path(&format!("{LIBRARY}/Many0.cs"));
        let is_shown = solution.shell.context.read(|app| solution.shell.solution.read(app).tree().is_some_and(|tree| tree.project_of(&new_file).is_some()));
        assert!(is_shown, "case: {count}");
        assert_eq!(solution.status(), WAITING, "case: {count}");
        assert!(solution.host.try_next_start().is_none(), "nothing is evaluated: {count}");
        solution.run_for(CommandOrigin::User, |app| Evaluations::clear(app, EvaluationWork::Build).map(drop)).expect("a person may always");
        let mut host = solution.ready_host().expect("a message starts a host");
        assert!(next_evaluation(&mut host).is_some(), "it goes on for the person: {count}");
    }
}

/// Covers MCPOPTIONS-065: another configuration that nobody chose just then is active, but nothing is loaded for it until a person builds.
#[test]
fn set_configuration_pair_when_an_agent_has_written_a_project_file_should_load_nothing_until_a_person_builds() {
    // Arrange
    let solution = EvaluatedSolution::new().expect("the solution can be opened");
    solution.write_library_as_an_agent();
    let choose = |app: &mut App| solution.shell.solution.update(app, |service, context| service.set_configuration_pair("Release", "x64", context));

    // Act
    solution.run_for(CommandOrigin::Rustide, choose);
    let waiting = solution.status();
    let has_started = solution.host.try_next_start().is_some();
    solution.run_for(CommandOrigin::User, |app| Evaluations::clear(app, EvaluationWork::Build).map(drop)).expect("a person may always");

    // Assert
    let mut host = solution.ready_host().expect("a message starts a host");
    let opened = host.receive_until(|message| matches!(message, MessageToHost::OpenWorkspaceRequest(_)));
    let pair = solution.shell.context.read(|app| solution.shell.solution.read(app).configuration_pair().map(|(name, platform)| format!("{name}|{platform}")));
    assert_eq!((waiting.as_str(), has_started), (WAITING, false));
    assert!(matches!(opened, Some(MessageToHost::OpenWorkspaceRequest(request)) if request.configuration.as_deref() == Some("Release")));
    assert_eq!(pair.as_deref(), Some("Release|x64"));
}

/// Covers MCPOPTIONS-066, "dropped unread": what an evaluation finds that ran while an agent wrote the project file is not taken in.
#[test]
fn add_items_when_an_agent_writes_the_project_file_during_the_evaluation_should_drop_what_it_found() {
    // Arrange
    let solution = EvaluatedSolution::new().expect("the solution can be opened");
    solution.add_file(CommandOrigin::Rustide, LIBRARY).expect("the file can be written");
    let mut host = solution.ready_host().expect("a message starts a host");
    let (request_id, project_path) = next_evaluation(&mut host).expect("the project is read again");
    solution.write_library_as_an_agent();

    // Act
    let notification = ProjectEvaluatedNotification { request_id, project_path, outcome: solution.files.evaluation(LIBRARY) };
    host.send(&MessageFromHost::ProjectEvaluatedNotification(notification)).expect("the client reads the host's messages");
    let response = EvaluateProjectsResponse { request_id, completion: EvaluationCompletion::Completed };
    host.send(&MessageFromHost::EvaluateProjectsResponse(response)).expect("the client reads the host's messages");
    solution.wait_for_the_end_of_reading();

    // Assert
    assert_eq!(solution.status(), WAITING);
    solution.add_file(CommandOrigin::User, STANDARD).expect("the file can be written");
    let evaluated = [(); 2].map(|()| next_evaluation(&mut host).map(|(_, project)| project));
    assert_eq!(evaluated, [STANDARD, LIBRARY].map(|project| Some(solution.project_text(project))), "it is read again for the person");
}

/// Covers MCPOPTIONS-061: the text that an agent has put into a document counts when the document is saved, also when a person saves it, and from the moment
/// the saving begins. What a person has written does not count.
#[test]
fn save_when_an_agent_has_edited_the_document_should_count_as_written_by_it_whoever_saves() {
    for (editor, saver, is_noted) in [(AGENT, CommandOrigin::User, true), (CommandOrigin::User, AGENT, true), (CommandOrigin::User, CommandOrigin::User, false)]
    {
        // Arrange
        let solution = EvaluatedSolution::new().expect("the solution can be opened");
        let path = solution.files.path("Directory.Build.targets.txt");
        fs::write(&path, "text").expect("the file can be written");
        solution.shell.run("file.open-file", &[("path", &path.to_string_lossy())]);
        solution.note_as_input(&path);
        solution.run_for(editor, |app| report_insertion(app, &path, TextPosition::new(LineIndex::new(0), ByteOffset::new(0)), "\n"));
        solution.shell.change(&path);
        let _held = solution.shell.hold_saving(&path);

        // Act
        let entry =
            solution.shell.context.read(|app| solution.shell.documents.read(app).documents().first().map(|&open| open.clone())).expect("the document is open");
        let _saving = solution.run_for(saver, |app| entry.save(app));

        // Assert
        let is_waiting = solution.shell.context.update(|app| Evaluations::clear(app, EvaluationWork::Build).is_err());
        assert_eq!(is_waiting, is_noted, "case: edited by {editor:?}, saved by {saver:?}");
    }
}

/// Covers MCPOPTIONS-061: every file that is written for an agent through the saves of the open solution is noted, and none that is written for a person.
#[test]
fn now_when_an_agent_is_behind_it_should_note_what_is_written() {
    for (origin, is_noted) in [(AGENT, true), (CommandOrigin::User, false), (CommandOrigin::Rustide, false)] {
        // Arrange
        let solution = EvaluatedSolution::new().expect("the solution can be opened");
        let saves = solution.run_for(origin, OpenSolutionSaves::now);

        // Act
        saves.write(&solution.files.path("Shared.props"), "<Project />", TextEncoding::Utf8).expect("the file can be written");

        // Assert
        let is_waiting = solution.shell.context.update(|app| Evaluations::clear(app, EvaluationWork::Build).is_err());
        assert_eq!(is_waiting, is_noted, "case: {origin:?}");
    }
}

/// Covers RESTORE-012: two loads never run at once. The one that goes on is given up before the next one is asked for, and the host is never told that the
/// solution was closed, so it goes on answering from what it knows.
#[test]
fn load_language_services_again_when_a_load_goes_on_should_give_it_up_before_the_next() {
    // Arrange
    let solution = EvaluatedSolution::new().expect("the solution can be opened");
    let load_again = || solution.run_for(CommandOrigin::Rustide, |app| solution.shell.solution.update(app, SolutionService::load_language_services_again));
    let is_load = |message: &MessageToHost| matches!(message, MessageToHost::OpenWorkspaceRequest(_));
    load_again();
    let mut host = solution.ready_host().expect("the language host is started");
    let Some(MessageToHost::OpenWorkspaceRequest(first)) = host.receive_until(is_load) else { panic!("the solution was not loaded") };

    // Act
    load_again();

    // Assert
    let Some(MessageToHost::OpenWorkspaceRequest(second)) = host.receive_until(is_load) else { panic!("the solution was not loaded again") };
    assert_eq!(second.solution_path, first.solution_path);
    let is_end_of_first = |message: &MessageToHost| matches!(message, MessageToHost::CancelRequestNotification(ended) if ended.request_id == first.request_id);
    assert!(host.received().iter().any(is_end_of_first), "the first load went on beside the second");
    assert!(!host.received().iter().any(|message| matches!(message, MessageToHost::WorkspaceClosedNotification(_))), "the solution was closed");
}

/// Covers RESTORE-043 and MCPOPTIONS-065: new packages are no reason to read what an agent wrote. A person lets it go on.
#[test]
fn load_language_services_again_when_an_agent_has_written_a_project_file_should_wait_for_a_person() {
    // Arrange
    let solution = EvaluatedSolution::new().expect("the solution can be opened");
    solution.write_library_as_an_agent();

    // Act
    solution.run_for(CommandOrigin::Rustide, |app| solution.shell.solution.update(app, SolutionService::load_language_services_again));

    // Assert
    assert_eq!(solution.status(), WAITING);
    assert!(solution.host.try_next_start().is_none(), "the projects were read without a person");
    solution.run_for(CommandOrigin::User, |app| Evaluations::clear(app, EvaluationWork::Build).map(drop)).expect("a person may build");
    let mut host = solution.ready_host().expect("the language host is started");
    assert!(host.receive_until(|message| matches!(message, MessageToHost::OpenWorkspaceRequest(_))).is_some(), "nothing went on");
}
