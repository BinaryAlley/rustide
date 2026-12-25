//! Integration tests for what the shell does for an agent with files in a closed folder (GITBASE-098, MCPOPTIONS-054): documents, solutions and questions.

use std::{
    cell::{Cell, RefCell},
    env, fs,
    path::PathBuf,
    rc::Rc,
};

use gpui::{AppContext as _, TestAppContext};
use rustide_commands::{AgentConnectionId, CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_user_interface::{
    ANSWER_QUESTION, AgentFolders, ClosedFolder, ClosedFolders, CommandDispatcher, DocumentEntry, FolderPlace, OPEN_FILE, OPEN_SOLUTIONS, OUTSIDE_REFUSAL,
    Question, QuestionService, SolutionService, StatusMessage, UndoDirection,
    fixtures::{switch_agent_permissions_on, switch_mcp},
};
use rustide_workspace::HostLaunchOptions;
use serde_json::json;

use crate::{
    asked_questions::{AskedQuestions, SAVE, answer_arguments, question_of},
    fake_document_view::FakeDocumentView,
    file_command_shell::FileCommandShell,
};

/// What an agent is told about the closed folder of these tests.
const REFUSAL: &str = "This did not run. The folder is closed.";

/// Who runs the commands.
const AGENT: CommandOrigin = CommandOrigin::Agent(Some(AgentConnectionId::new(4)));

/// A document in the closed folder `closed`, which need not exist.
const CLOSED: &str = "closed/a.txt";

/// Closes the folder `closed` among the files that [`FileCommandShell::open`] opens. The agent may use what is around it, since of a place outside its folders
/// it is not told that it is closed (MCPOPTIONS-062).
fn close_folder(context: &TestAppContext) {
    context.update(|app| {
        AgentFolders::give(app, AgentConnectionId::new(4), vec![FolderPlace::new(env::temp_dir()).follow()]);
        ClosedFolders::close(app, ClosedFolder::new(env::temp_dir().join("closed"), REFUSAL));
    });
}

/// Runs the command `id` with `arguments` for the agent, with all permissions on, and lets what it started settle.
fn run_as_an_agent(context: &TestAppContext, id: CommandId, arguments: &CommandArguments) -> CommandOutcome {
    let outcome = context.update(|app| {
        let all = CommandDispatcher::permissions(app).iter().map(|permission| permission.name).collect();
        CommandDispatcher::run_with_permissions(app, AGENT, all, |agent_app| CommandDispatcher::run(id, arguments, agent_app))
    });
    context.run_until_parked();
    outcome
}

/// Covers GITBASE-098 for an editor that does nothing for it: its document is closed to agents by its path, for saving and for undoing.
#[test]
fn check_access_when_an_agent_wants_a_closed_document_should_refuse_it_before_the_editor_hears_of_it() {
    // Arrange
    let context = TestAppContext::single();
    close_folder(&context);
    let entry = context.update(|app| {
        let view = app.new(|view_context| FakeDocumentView::new(&env::temp_dir().join(CLOSED), view_context));
        DocumentEntry::new(&view, app)
    });

    for (origin, expected) in [(AGENT, Err(REFUSAL.to_owned())), (CommandOrigin::User, Ok(()))] {
        // Act
        let (checked, steps, saving) = context.update(|app| {
            CommandDispatcher::run_for(app, origin, |origin_app| {
                (entry.check_access(origin_app), entry.take_steps(UndoDirection::Undo, 1, origin_app), entry.save(origin_app))
            })
        });
        let saved = context.foreground_executor().block_test(saving);

        // Assert
        assert_eq!(checked, expected, "case: {origin:?}");
        assert_eq!(steps == Err(REFUSAL.to_owned()), expected.is_err(), "case: {origin:?}, steps: {steps:?}");
        assert_eq!(saved, expected, "case: {origin:?}");
        let state = context.read(|app| entry.state(app));
        assert_eq!(state, json!({ "saves": usize::from(expected.is_ok()) }), "case: {origin:?}");
    }
}

/// Covers MCPOPTIONS-062 for a path that goes up again, of which on some systems only the disk knows where it leads: one outside the agent's folders is refused
/// at once by its name, with the sentence for every such place, whether something is there or not.
#[test]
fn open_file_when_an_agent_names_a_roundabout_path_outside_should_refuse_it_at_once() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let [folder, elsewhere] = [(); 2].map(|()| tempfile::tempdir().expect("a temporary folder can be created"));
    shell.open_solution_in(folder.path()).expect("the solution can be written");
    fs::create_dir_all(elsewhere.path().join("there")).expect("the folder can be made");

    for name in ["there", "missing"] {
        let path = elsewhere.path().join(name).join("..").join("notes.txt");

        // Act
        let outcome = run_as_an_agent(&shell.context, OPEN_FILE, &CommandArguments::default().with("path", path.to_string_lossy()));

        // Assert
        assert_eq!(outcome, CommandOutcome::Failed { message: OUTSIDE_REFUSAL.to_owned() }, "case: {name}");
    }
}

/// Covers GITBASE-098 for Save All: the result names only what had to be saved and was left out.
#[test]
fn save_all_when_an_agent_runs_it_should_name_the_changed_documents_it_left_out() {
    for is_closed_one_changed in [true, false] {
        // Arrange
        let shell = FileCommandShell::new().expect("the shell can be set up");
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        shell.open_solution_in(folder.path()).expect("the solution can be written");
        shell.context.update(|app| ClosedFolders::close(app, ClosedFolder::new(folder.path().join("closed"), REFUSAL)));
        let [closed, ordinary] = [CLOSED, "closed-not.txt"].map(|name| shell.open(&folder.path().join(name).to_string_lossy()));
        shell.change(&ordinary);
        if is_closed_one_changed {
            shell.change(&closed);
        }

        // Act
        let outcome = run_as_an_agent(&shell.context, CommandId::new("file.save-all"), &CommandArguments::default());

        // Assert
        if is_closed_one_changed {
            assert_eq!(outcome, CommandOutcome::Failed { message: format!("{} could not be saved: {REFUSAL}", closed.display()) });
        } else {
            assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
        }
        assert_eq!(shell.changes_and_saves(&ordinary), Some((false, 1)), "the closed one is changed: {is_closed_one_changed}");
        assert_eq!(shell.changes_and_saves(&closed), Some((is_closed_one_changed, 0)));
    }
}

/// Covers GITBASE-098, "when it would have been lost by going on, nothing is done at all", for an agent that answers a question of the user, with each answer
/// that goes on.
#[test]
fn answer_question_when_an_agent_would_lose_a_closed_document_should_leave_everything_as_it_is() {
    for answer in ["save", "dont-save"] {
        // Arrange
        let shell = FileCommandShell::new().expect("the shell can be set up");
        close_folder(&shell.context);
        let closed = shell.open(CLOSED);
        shell.change(&closed);
        let asked = shell.run("window.close-document", &[]);
        let CommandOutcome::Asked { question } = asked else { panic!("closing asks first: {asked:?}") };

        // Act
        run_as_an_agent(&shell.context, ANSWER_QUESTION, &answer_arguments(&question.to_string(), answer));

        // Assert
        assert_eq!(shell.changes_and_saves(&closed), Some((true, 0)), "case: {answer}");
        assert!(shell.status().contains(&closed.display().to_string()) && shell.status().contains(REFUSAL), "case: {answer}, status: {}", shell.status());
    }
}

/// Covers GITBASE-098 for every question: an agent that answers one of the user's does not get the user's rights.
#[test]
fn answer_when_an_agent_answers_a_question_that_no_agent_caused_should_go_on_for_the_agent() {
    let other_agent = CommandOrigin::Agent(None);
    for (asking, expected) in [(CommandOrigin::User, AGENT), (CommandOrigin::Rustide, AGENT), (other_agent, other_agent)] {
        // Arrange
        let context = TestAppContext::single();
        let _asked = AskedQuestions::register(&context).expect("nothing is registered yet");
        let seen: Rc<RefCell<Option<CommandOrigin>>> = Rc::default();
        let seen_by_answer = Rc::clone(&seen);
        let question = Question { origin: asking, ..question_of(&SAVE) };
        let id = context
            .update(|app| QuestionService::ask(app, question, move |_, answer_app| *seen_by_answer.borrow_mut() = Some(CommandDispatcher::origin(answer_app))))
            .expect("no question is open");

        // Act
        run_as_an_agent(&context, ANSWER_QUESTION, &answer_arguments(&id.to_string(), "save"));

        // Assert
        assert_eq!(*seen.borrow(), Some(expected), "case: {asking:?}");
    }
}

/// Covers GITBASE-098 and MCPOPTIONS-054 for a solution, where only the disk can tell, so the service looks first: it is busy meanwhile, and a refused solution
/// changes nothing but the status bar.
#[test]
fn open_when_an_agent_opens_a_solution_should_look_first_whether_it_is_closed() {
    for is_closed in [true, false] {
        // Arrange
        let shell = FileCommandShell::new().expect("the shell can be set up");
        let context = &shell.context;
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        context.update(|app| {
            switch_mcp(app, true);
            switch_agent_permissions_on(app, &[OPEN_SOLUTIONS.name]);
        });
        // The solution that the person opened lets the agent use the folder (MCPOPTIONS-059). The agent opens the other one in a service of its own.
        shell.open_solution_in(folder.path()).expect("the solution can be written");
        let path = folder.path().join("Other.slnx");
        fs::write(&path, "<Solution />").expect("the folder is writable");
        if is_closed {
            context.update(|app| ClosedFolders::close(app, ClosedFolder::new(folder.path(), REFUSAL)));
        }
        let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
        let service = context.update(|app| app.new(|_| SolutionService::new(options)));
        let (signal, ended) = async_channel::bounded::<()>(1);
        let sessions_seen: Rc<Cell<usize>> = Rc::default();
        let counted_sessions = Rc::clone(&sessions_seen);
        let _subscription = context.update(|app| {
            app.observe(&service, move |observed, observer_app| {
                counted_sessions.set(counted_sessions.get() + usize::from(observed.read(observer_app).session().is_some()));
                if !observed.read(observer_app).is_loading() {
                    signal.close();
                }
            })
        });

        // Act
        let is_busy_at_once = context.update(|app| {
            CommandDispatcher::run_for(app, AGENT, |agent_app| service.update(agent_app, |this, service_context| this.open(path, service_context)));
            service.read(app).is_loading()
        });
        context.executor().allow_parking();
        let _closed = context.foreground_executor().block_test(ended.recv());

        // Assert
        assert!(is_busy_at_once, "closed: {is_closed}");
        assert_eq!(sessions_seen.get() == 0, is_closed);
        assert_eq!(context.read(StatusMessage::text).as_ref(), if is_closed { REFUSAL } else { StatusMessage::READY });
    }
}
