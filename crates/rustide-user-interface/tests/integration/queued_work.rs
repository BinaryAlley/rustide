//! Integration tests for [`CommandDispatcher`] and [`FileAccess`] with what a command leaves for later (MCPOPTIONS-055): work that it defers, an event that
//! a subscriber answers and a change that an observer answers. All of them run at the end of the update, after the command, and still belong to whoever ran
//! the command.

use std::{cell::RefCell, path::PathBuf, rc::Rc};

use gpui::{App, AppContext as _, EventEmitter, TestAppContext};
use rustide_commands::{
    AgentAccess, AgentConnectionId, Command, CommandArguments, CommandId, CommandOrigin, CommandOutcome, CommandParameter, ParameterKind, PermissionNeed,
};
use rustide_user_interface::{AgentFolders, AgentPermissions, CommandDispatcher, CommandHandler, DELETE_FILES, FileAccess, FolderPlace, PUSH, StatusMessage};
use serde_json::json;

use crate::options_shell::OptionsShell;

/// An agent with a connection of its own.
const AGENT: CommandOrigin = CommandOrigin::Agent(Some(AgentConnectionId::new(7)));

/// Who runs a command in the tests of what is for the user only: an agent with a connection of its own, and one whose connection is not known.
const AGENTS: [CommandOrigin; 2] = [AGENT, CommandOrigin::Agent(None)];

/// Why no agent may run [`PROTECTED`].
const USER_ONLY_REASON: &str = "Only the user can do this.";

/// A command that agents may run. It does nothing itself and leaves work for the end of the update.
const QUEUEING: CommandId = CommandId::new("test.queueing");

/// A command for the user only.
const PROTECTED: CommandId = CommandId::new("test.protected");

/// A command that needs the permission Push when an agent runs it.
const PUSHING: CommandId = CommandId::new("test.pushing");

/// A command that needs the permission Delete Files when an agent runs it.
const DELETING: CommandId = CommandId::new("test.deleting");

/// The input of the commands of these tests: a word for whoever ran the command, which the work that it leaves takes along.
const PARAMETERS: &[CommandParameter] = &[CommandParameter { name: "by", description: "Who ran it.", kind: ParameterKind::Text, is_required: false }];

/// What an agent is told about a file outside its folders (MCPOPTIONS-059).
const OUTSIDE_REFUSAL: &str = "This did not run. The file is outside the folders AI agents may use.";

/// Every way of leaving work.
const QUEUES: [Queue; 3] = [Queue::Deferred, Queue::Event, Queue::Change];

/// The ways of leaving work that keep the work of two commands in one update apart. Something that changed twice says so once, so its observer cannot.
const QUEUES_THAT_KEEP_COMMANDS_APART: [Queue; 2] = [Queue::Deferred, Queue::Event];

/// How a command leaves work for the end of the update in which it runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Queue {
    /// It defers the work.
    Deferred,
    /// It makes something emit an event, and a subscriber does the work.
    Event,
    /// It changes something that then says so, and an observer does the work.
    Change,
}

/// Something that a command changes, as a text box of a feature is.
struct Source {
    /// The word for whoever ran the command that changed it last.
    by: String,
}

impl EventEmitter<SourceEvent> for Source {}

/// What a [`Source`] tells its subscribers: the word for whoever ran the command that made it emit this.
struct SourceEvent(String);

/// What a command leaves for later. It gets the word for whoever ran the command.
type LaterWork = Rc<dyn Fn(&str, &mut App)>;

/// The words that the runs of a command were given, in order.
type Runs = Rc<RefCell<Vec<String>>>;

/// What somebody is told who asks which files may be used: whether all of them, and about each of two files.
type FileAnswers = (bool, Result<(), String>, Result<(), String>);

/// What the work that commands left was told about files, in order, each with the word for whoever ran the command.
type NotedFileAnswers = Rc<RefCell<Vec<(String, FileAnswers)>>>;

/// Registers [`QUEUEING`]. Its handler leaves `work` for the end of the update, in the way `queue` says. A subscriber or an observer starts to listen only
/// when the update ends in which it was set up, so the command is run in a later one.
#[expect(clippy::expect_used, reason = "a test setup that fails must fail the test")]
fn register_queueing(app: &mut App, queue: Queue, work: LaterWork) {
    let source = app.new(|_| Source { by: String::new() });
    match queue {
        Queue::Deferred => {}
        Queue::Event => {
            let answering = Rc::clone(&work);
            app.subscribe(&source, move |_, event: &SourceEvent, subscriber_app| answering(&event.0, subscriber_app)).detach();
        }
        Queue::Change => {
            let answering = Rc::clone(&work);
            app.observe(&source, move |changed, observer_app| {
                let by = changed.read(observer_app).by.clone();
                answering(&by, observer_app);
            })
            .detach();
        }
    }
    let handler: CommandHandler = Rc::new(move |arguments, handler_app| {
        let by = arguments.get("by").unwrap_or_default().to_owned();
        match queue {
            Queue::Deferred => {
                let deferred = Rc::clone(&work);
                handler_app.defer(move |later_app| deferred(&by, later_app));
            }
            Queue::Event => source.update(handler_app, |_, context| context.emit(SourceEvent(by))),
            Queue::Change => source.update(handler_app, |changed, context| {
                changed.by = by;
                context.notify();
            }),
        }
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(QUEUEING, "Queueing").with_parameters(PARAMETERS), Some(handler)).expect("the id is new");
}

/// Registers the command `id`, for which an agent needs what `access` says, and returns its runs.
#[expect(clippy::expect_used, reason = "a test setup that fails must fail the test")]
fn register_recording(app: &mut App, id: CommandId, label: &'static str, access: AgentAccess) -> Runs {
    let runs = Runs::default();
    let recorded = Rc::clone(&runs);
    let handler: CommandHandler = Rc::new(move |arguments, _| {
        recorded.borrow_mut().push(arguments.get("by").unwrap_or_default().to_owned());
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(id, label).with_agent_access(access).with_parameters(PARAMETERS), Some(handler)).expect("the id is new");
    runs
}

/// Returns work that runs the command `id` with the word it gets, as a feature does that answers a change with a command.
fn running(id: CommandId) -> LaterWork {
    Rc::new(move |by, app| {
        CommandDispatcher::run(id, &CommandArguments::default().with("by", by), app);
    })
}

/// Returns work that only defers `work`, so that it runs one step later.
fn deferring(work: LaterWork) -> LaterWork {
    Rc::new(move |by, app| {
        let (deferred, by) = (Rc::clone(&work), by.to_owned());
        app.defer(move |later_app| deferred(&by, later_app));
    })
}

/// Returns work that asks which files may be used, and about `files`, and notes the answers in `answers` with the word it gets.
fn asking_about(files: [PathBuf; 2], answers: &NotedFileAnswers) -> LaterWork {
    let noted = Rc::clone(answers);
    Rc::new(move |by, app| noted.borrow_mut().push((by.to_owned(), file_answers(app, &files))))
}

/// Returns what whoever is behind what runs now is told about the files that may be used, and about `files`.
fn file_answers(app: &App, files: &[PathBuf; 2]) -> FileAnswers {
    let access = FileAccess::now(app);
    let [first, second] = files;
    (access.is_unrestricted(), access.check(first, None), access.check(second, None))
}

/// Runs [`QUEUEING`] with the word `by`: for `origin`, or as a person does when there is none. What it leaves runs when the update ends.
fn run_queueing(app: &mut App, origin: Option<CommandOrigin>, by: &str) -> CommandOutcome {
    let arguments = CommandArguments::default().with("by", by);
    match origin {
        Some(origin) => CommandDispatcher::run_for(app, origin, |origin_app| CommandDispatcher::run(QUEUEING, &arguments, origin_app)),
        None => CommandDispatcher::run(QUEUEING, &arguments, app),
    }
}

/// Returns an application in which [`QUEUEING`] leaves, in the way `queue` says, work that runs [`PROTECTED`], with the runs of [`PROTECTED`].
fn with_protected_behind(queue: Queue) -> (TestAppContext, Runs) {
    let context = TestAppContext::single();
    let runs = context.update(|app| {
        StatusMessage::set(app, "untouched");
        register_queueing(app, queue, running(PROTECTED));
        register_recording(app, PROTECTED, "Protected", AgentAccess::UserOnly { reason: USER_ONLY_REASON })
    });
    (context, runs)
}

/// Returns the shell with MCP on, the permission Push on or off as `is_push_on` says, and Delete Files off, as the user's settings file has them. In it
/// [`QUEUEING`] leaves, in the way `queue` says, work that runs [`PUSHING`] and then [`DELETING`]. With it come the runs of the two.
#[expect(clippy::expect_used, reason = "a test setup that fails must fail the test")]
fn with_dangerous_behind(queue: Queue, is_push_on: bool) -> (OptionsShell, [Runs; 2]) {
    let settings = json!({ "mcp.enabled": true, "mcp.allow-push": is_push_on, "mcp.allow-delete-files-and-snapshots": false });
    let shell = OptionsShell::with_settings(&settings).expect("the shell can be set up");
    let runs = shell.shell.context.update(|app| {
        let work: LaterWork = Rc::new(|by, later_app| {
            for id in [PUSHING, DELETING] {
                CommandDispatcher::run(id, &CommandArguments::default().with("by", by), later_app);
            }
        });
        register_queueing(app, queue, work);
        [
            register_recording(app, PUSHING, "Pushing", AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&PUSH)])),
            register_recording(app, DELETING, "Deleting", AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&DELETE_FILES)])),
        ]
    });
    (shell, runs)
}

/// Returns which of the permissions Push and Delete Files are in force.
fn permissions_in_force(shell: &OptionsShell) -> [bool; 2] {
    shell.shell.context.read(|app| [&PUSH, &DELETE_FILES].map(|permission| AgentPermissions::is_on(app, permission)))
}

/// Covers MCPOPTIONS-055 for work that a command defers: it runs after the agent's command has ended, and a command in it is still the agent's.
#[test]
fn run_when_work_that_an_agents_command_deferred_runs_what_is_for_the_user_only_should_refuse_it() {
    for agent in AGENTS {
        // Arrange
        let (context, runs) = with_protected_behind(Queue::Deferred);

        // Act
        let outcome = context.update(|app| run_queueing(app, Some(agent), "agent"));

        // Assert
        assert_eq!(*runs.borrow(), Vec::<String>::new(), "{agent:?}: what is for the user only ran behind a command that ended with {outcome:?}");
        assert_eq!(context.read(StatusMessage::text).as_ref(), "untouched", "{agent:?}");
    }
}

/// Covers MCPOPTIONS-055 for an event that a subscriber answers with a command, as a text box's change is answered: the command is still the agent's.
#[test]
fn run_when_a_subscriber_answers_an_event_of_an_agents_command_with_what_is_for_the_user_only_should_refuse_it() {
    for agent in AGENTS {
        // Arrange
        let (context, runs) = with_protected_behind(Queue::Event);

        // Act
        let outcome = context.update(|app| run_queueing(app, Some(agent), "agent"));

        // Assert
        assert_eq!(*runs.borrow(), Vec::<String>::new(), "{agent:?}: what is for the user only ran behind a command that ended with {outcome:?}");
        assert_eq!(context.read(StatusMessage::text).as_ref(), "untouched", "{agent:?}");
    }
}

/// Covers MCPOPTIONS-055 for a change that an observer answers with a command: the command is still the agent's.
#[test]
fn run_when_an_observer_answers_a_change_of_an_agents_command_with_what_is_for_the_user_only_should_refuse_it() {
    for agent in AGENTS {
        // Arrange
        let (context, runs) = with_protected_behind(Queue::Change);

        // Act
        let outcome = context.update(|app| run_queueing(app, Some(agent), "agent"));

        // Assert
        assert_eq!(*runs.borrow(), Vec::<String>::new(), "{agent:?}: what is for the user only ran behind a command that ended with {outcome:?}");
        assert_eq!(context.read(StatusMessage::text).as_ref(), "untouched", "{agent:?}");
    }
}

/// Covers MCPOPTIONS-055 and ADR 0006, point 2, for the other side: what a person's command leaves for later is the person's, so everything in it runs.
#[test]
fn run_when_a_persons_command_left_work_that_runs_what_is_for_the_user_only_should_run_it() {
    for queue in QUEUES {
        // Arrange
        let (context, runs) = with_protected_behind(queue);

        // Act
        let outcome = context.update(|app| run_queueing(app, None, "person"));

        // Assert
        assert_eq!((outcome, &*runs.borrow()), (CommandOutcome::Completed, &vec!["person".to_owned()]), "case: {queue:?}");
    }
}

/// Covers MCPOPTIONS-055 with MCPOPTIONS-041 and ADR 0006, point 3: a command that an agent's command left for later is checked when its turn comes, and
/// does not run while its permission is off.
#[test]
fn run_when_work_that_an_agents_command_left_runs_a_command_whose_permission_is_off_should_refuse_it() {
    for queue in QUEUES {
        // Arrange
        let (shell, [pushing, deleting]) = with_dangerous_behind(queue, false);
        let in_force = permissions_in_force(&shell);

        // Act
        let outcome = shell.shell.context.update(|app| run_queueing(app, Some(AGENT), "agent"));

        // Assert
        assert_eq!(in_force, [false, false], "case: {queue:?}: the settings were read");
        assert_eq!(*pushing.borrow(), Vec::<String>::new(), "case: {queue:?}: it ran without Push behind a command that ended with {outcome:?}");
        assert_eq!(*deleting.borrow(), Vec::<String>::new(), "case: {queue:?}: it ran without Delete Files");
    }
}

/// Covers MCPOPTIONS-055 with ADR 0006, points 2 and 3: a command that an agent's command left for later runs while its permission is on, and that is the
/// agent's own permission and not the user's rights: another command in the same work, whose permission is off, does not run.
#[test]
fn run_when_work_that_an_agents_command_left_runs_a_command_whose_permission_is_on_should_run_that_one_only() {
    for queue in QUEUES {
        // Arrange
        let (shell, [pushing, deleting]) = with_dangerous_behind(queue, true);
        let in_force = permissions_in_force(&shell);

        // Act
        let outcome = shell.shell.context.update(|app| run_queueing(app, Some(AGENT), "agent"));

        // Assert
        assert_eq!(in_force, [true, false], "case: {queue:?}: the settings were read");
        assert_eq!((outcome, &*pushing.borrow()), (CommandOutcome::Completed, &vec!["agent".to_owned()]), "case: {queue:?}: Push is on");
        assert_eq!(*deleting.borrow(), Vec::<String>::new(), "case: {queue:?}: it ran without Delete Files");
    }
}

/// Covers MCPOPTIONS-055 with MCPOPTIONS-059: work that an agent's command left for later may use the files that the agent may use, as the command itself,
/// and no others.
#[test]
fn now_when_work_that_an_agents_command_left_asks_which_files_may_be_used_should_answer_as_for_the_agent() {
    for queue in QUEUES {
        // Arrange
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        let files = ["given", "other"].map(|name| folder.path().join(name).join("notes.txt"));
        let answers = NotedFileAnswers::default();
        let context = TestAppContext::single();
        context.update(|app| {
            AgentFolders::give(app, AgentConnectionId::new(7), vec![FolderPlace::new(folder.path().join("given"))]);
            register_queueing(app, queue, asking_about(files.clone(), &answers));
        });
        let in_the_command = context.update(|app| CommandDispatcher::run_for(app, AGENT, |agent_app| file_answers(agent_app, &files)));

        // Act
        context.update(|app| run_queueing(app, Some(AGENT), "agent"));

        // Assert
        assert_eq!(in_the_command, (false, Ok(()), Err(OUTSIDE_REFUSAL.to_owned())), "case: {queue:?}: what the agent's command itself is told");
        assert_eq!(*answers.borrow(), [("agent".to_owned(), in_the_command)], "case: {queue:?}");
    }
}

/// Covers MCPOPTIONS-055 for work that leaves work again: however many steps lie between an agent's command and a command that runs for it in the same
/// update, that one is the agent's.
#[test]
fn run_when_work_that_an_agents_command_left_leaves_work_again_should_still_refuse_what_is_for_the_user_only() {
    let cases = [
        ("deferred, then deferred again", Queue::Deferred, 1),
        ("an event, then deferred", Queue::Event, 1),
        ("a change, then deferred", Queue::Change, 1),
        ("deferred, then deferred four more times", Queue::Deferred, 4),
    ];
    for (case, queue, more_steps) in cases {
        // Arrange
        let context = TestAppContext::single();
        let runs = context.update(|app| {
            let work = (0..more_steps).fold(running(PROTECTED), |work, _| deferring(work));
            register_queueing(app, queue, work);
            register_recording(app, PROTECTED, "Protected", AgentAccess::UserOnly { reason: USER_ONLY_REASON })
        });

        // Act
        let outcome = context.update(|app| run_queueing(app, Some(AGENT), "agent"));

        // Assert
        assert_eq!(*runs.borrow(), Vec::<String>::new(), "case: {case}: what is for the user only ran behind a command that ended with {outcome:?}");
    }
}

/// Covers MCPOPTIONS-055 and ADR 0006, point 2, over several updates: when an agent's command and what it left are over, nothing of the agent is left
/// behind, so a person's command is the user's again; and nothing of the user's rights is left for the agent's next command.
#[test]
fn run_when_an_agent_and_a_person_take_turns_should_check_what_each_command_left_for_the_one_who_ran_it() {
    for queue in QUEUES {
        // Arrange
        let (context, runs) = with_protected_behind(queue);
        let turns = [(Some(AGENT), "agent"), (None, "person"), (Some(AGENT), "agent again"), (None, "person again")];

        // Act
        for (origin, by) in turns {
            context.update(|app| run_queueing(app, origin, by));
        }

        // Assert
        assert_eq!(*runs.borrow(), ["person", "person again"], "case: {queue:?}");
        let afterwards = context.read(|app| (CommandDispatcher::origin(app), FileAccess::now(app).is_unrestricted()));
        assert_eq!(afterwards, (CommandOrigin::Rustide, true), "case: {queue:?}: nobody is behind what happens when all of it is over");
    }
}

/// Covers MCPOPTIONS-055 and ADR 0006, point 2, inside one update: what the agent's command left is the agent's and what the person's command left is the
/// person's, whichever of the two ran first.
#[test]
fn run_when_an_agent_and_a_person_run_commands_in_the_same_update_should_check_what_each_left_for_the_one_who_ran_it() {
    let orders = [("the agent first", [(Some(AGENT), "agent"), (None, "person")]), ("the person first", [(None, "person"), (Some(AGENT), "agent")])];
    for queue in QUEUES_THAT_KEEP_COMMANDS_APART {
        for (order, turns) in orders {
            // Arrange
            let (context, runs) = with_protected_behind(queue);

            // Act
            context.update(|app| {
                for (origin, by) in turns {
                    run_queueing(app, origin, by);
                }
            });

            // Assert
            assert_eq!(*runs.borrow(), ["person"], "case: {queue:?}, {order}");
        }
    }
}

/// Covers MCPOPTIONS-055 with MCPOPTIONS-059: the folders belong to the connection, so when two agents run commands in the same update, what each command
/// left may use the files of its own agent and not those of the other.
#[test]
fn now_when_two_agents_run_commands_in_the_same_update_should_answer_what_each_left_as_for_its_own_agent() {
    for queue in QUEUES_THAT_KEEP_COMMANDS_APART {
        // Arrange
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        let files = ["first", "second"].map(|name| folder.path().join(name).join("notes.txt"));
        let connections = [1, 2].map(AgentConnectionId::new);
        let answers = NotedFileAnswers::default();
        let context = TestAppContext::single();
        context.update(|app| {
            for (connection, name) in connections.into_iter().zip(["first", "second"]) {
                AgentFolders::give(app, connection, vec![FolderPlace::new(folder.path().join(name))]);
            }
            register_queueing(app, queue, asking_about(files.clone(), &answers));
        });

        // Act
        context.update(|app| {
            for (connection, by) in connections.into_iter().zip(["first", "second"]) {
                run_queueing(app, Some(CommandOrigin::Agent(Some(connection))), by);
            }
        });

        // Assert
        let refused = || Err(OUTSIDE_REFUSAL.to_owned());
        let expected = [("first".to_owned(), (false, Ok(()), refused())), ("second".to_owned(), (false, refused(), Ok(())))];
        assert_eq!(*answers.borrow(), expected, "case: {queue:?}");
    }
}
