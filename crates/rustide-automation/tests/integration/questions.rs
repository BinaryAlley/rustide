//! Integration tests for questions that agents cause: what becomes of them when the agent goes away (QUESTION-065).

use std::{cell::RefCell, collections::BTreeMap, rc::Rc, thread};

use gpui::{App, TestAppContext};
use rustide_automation::{
    AutomationClient, AutomationRequest, AutomationResponse, ChannelAutomationClient, RunOutcome, TcpAutomationClient, listen_for_automation, start_automation,
};
use rustide_commands::{Command, CommandArguments, CommandId, CommandOrigin};
use rustide_user_interface::{
    CommandDispatcher, CommandHandler, Question, QuestionAnswer, QuestionError, QuestionKind, QuestionService, RegistrationError, fixtures::with_mcp_on,
    register_question_commands,
};

/// The command of these tests that asks a question.
const ASKING: CommandId = CommandId::new("test.ask");

/// The kind of question that [`ASKING`] asks.
const KIND: QuestionKind = QuestionKind {
    id: "test.kind",
    description: "Asks whether to go on.",
    answers: &[
        QuestionAnswer { id: "go-on", permissions: &[], is_default: true, is_way_out: false },
        QuestionAnswer { id: "cancel", permissions: &[], is_default: false, is_way_out: true },
    ],
    user_only: None,
};

/// A Rustide with the command [`ASKING`], and the answers its questions got.
struct AskingRustide {
    /// The app.
    context: TestAppContext,
    /// The client that the app was started with.
    client: ChannelAutomationClient,
    /// The answers, in the order they were given.
    answers: async_channel::Receiver<&'static str>,
    /// Who ran [`ASKING`], in order.
    origins: Rc<RefCell<Vec<CommandOrigin>>>,
}

impl AskingRustide {
    /// Starts the app with the command and the kind of question.
    ///
    /// # Errors
    ///
    /// Returns why one of them could not be registered.
    fn start() -> Result<Self, RegistrationError> {
        let context = TestAppContext::single();
        let (sender, answers) = async_channel::unbounded();
        let origins: Rc<RefCell<Vec<CommandOrigin>>> = Rc::default();
        let seen = Rc::clone(&origins);
        context.update(|app| -> Result<(), RegistrationError> {
            register_question_commands(app)?;
            QuestionService::register(app, KIND)?;
            let handler: CommandHandler = Rc::new(move |_, handler_app| {
                let origin = CommandDispatcher::origin(handler_app);
                seen.borrow_mut().push(origin);
                ask(handler_app, origin, sender.clone()).map_err(|error| error.to_string())
            });
            CommandDispatcher::register(app, Command::new(ASKING, "Ask"), Some(handler))?;
            Ok(())
        })?;
        let (client, answering) = context.update(with_mcp_on(start_automation));
        answering.detach();
        Ok(Self { context, client, answers, origins })
    }

    /// Lets `client` run [`ASKING`] on another thread and returns the outcome. The client is dropped after that, as when an agent ends.
    fn ask_through(&self, client: impl AutomationClient + 'static) -> Option<RunOutcome> {
        let (sender, receiver) = async_channel::bounded(1);
        self.context.executor().allow_parking();
        let worker = thread::spawn(move || {
            let request = AutomationRequest::RunCommand { command: ASKING.as_str().to_owned(), arguments: BTreeMap::new() };
            let _sent = sender.send_blocking(client.send(request));
        });
        let response = self.context.foreground_executor().block_test(receiver.recv()).ok()?;
        worker.join().ok()?;
        match response {
            Ok(AutomationResponse::CommandRun { outcome }) => Some(outcome),
            _ => None,
        }
    }

    /// Returns whether a question is open.
    fn is_question_open(&self) -> bool {
        self.context.read(|app| QuestionService::check_none_open(app).is_err())
    }
}

/// Asks the question of these tests for `origin`, and sends its answer to `answers`.
///
/// # Errors
///
/// Returns why it is not asked.
fn ask(app: &mut App, origin: CommandOrigin, answers: async_channel::Sender<&'static str>) -> Result<(), QuestionError> {
    let labels = vec![("go-on", "Go On".into()), ("cancel", "Cancel".into())];
    let question = Question { kind: KIND.id, origin, title: "Go On".into(), text: "Go on?".into(), items: Vec::new(), note: None, labels };
    QuestionService::ask(app, question, move |answer, _| {
        let _sent = answers.send_blocking(answer);
    })
    .map(drop)
}

/// Covers QUESTION-065: the question lives as long as the connection that caused it, however many clones use it, and whatever other connections do.
#[test]
fn drop_when_the_last_client_of_a_connection_is_dropped_should_give_its_question_the_way_out() {
    // Arrange
    let rustide = AskingRustide::start().expect("nothing is registered yet");
    let agent = rustide.client.new_connection();
    let other_agent = rustide.client.new_connection();

    // Act
    let outcome = rustide.ask_through(agent.clone());
    rustide.context.run_until_parked();
    let after_a_clone_ended = rustide.is_question_open();
    drop(other_agent);
    rustide.context.run_until_parked();
    let after_another_agent_ended = rustide.is_question_open();
    drop(agent);
    rustide.context.run_until_parked();

    // Assert
    assert!(matches!(outcome, Some(RunOutcome::Asked { .. })), "{outcome:?}");
    assert!(after_a_clone_ended && after_another_agent_ended);
    assert!(!rustide.is_question_open());
    assert_eq!((rustide.answers.try_recv().ok(), rustide.answers.try_recv().ok()), (Some("cancel"), None));
}

/// Covers QUESTION-065 for an agent in another process: each connection over the loopback interface is an agent of its own, and its end is noticed.
#[test]
fn drop_when_a_tcp_client_goes_away_should_give_its_question_the_way_out() {
    // Arrange
    let rustide = AskingRustide::start().expect("nothing is registered yet");
    let endpoint = listen_for_automation(rustide.client.clone()).expect("a loopback port can be opened");

    for _ in 0..2 {
        let agent = TcpAutomationClient::connect(&endpoint).expect("Rustide listens");

        // Act
        let outcome = rustide.ask_through(agent);
        let answer = rustide.context.foreground_executor().block_test(rustide.answers.recv()).ok();

        // Assert
        assert!(matches!(outcome, Some(RunOutcome::Asked { .. })), "{outcome:?}");
        assert_eq!(answer, Some("cancel"));
        assert!(!rustide.is_question_open());
    }
    let origins = rustide.origins.borrow();
    assert!(matches!(origins.as_slice(), [CommandOrigin::Agent(Some(first)), CommandOrigin::Agent(Some(second))] if first != second), "{origins:?}");
}

/// Covers QUESTION-065: the question of a person stays when an agent goes away, also when the agent asks while it is open and is refused.
#[test]
fn drop_when_a_person_caused_the_question_should_leave_it_open() {
    // Arrange
    let rustide = AskingRustide::start().expect("nothing is registered yet");
    let agent = rustide.client.new_connection();
    rustide.context.update(|app| CommandDispatcher::run(ASKING, &CommandArguments::default(), app));

    // Act
    let refused = rustide.ask_through(agent);
    rustide.context.run_until_parked();

    // Assert
    assert!(matches!(refused, Some(RunOutcome::Failed { .. })), "{refused:?}");
    assert!(rustide.is_question_open());
    assert_eq!(rustide.answers.try_recv().ok(), None);
}

/// Covers QUESTION-065: a command that asks only after its agent has gone does not leave a question that nobody waits for.
#[test]
fn ask_when_the_agents_connection_has_already_ended_should_give_the_way_out_without_asking() {
    // Arrange
    let rustide = AskingRustide::start().expect("nothing is registered yet");
    let agent = rustide.client.new_connection();
    let outcome = rustide.ask_through(agent);
    rustide.context.run_until_parked();
    let first_answer = rustide.answers.try_recv().ok();
    let origin = rustide.origins.borrow().first().copied().expect("the command ran");
    let (sender, later) = async_channel::unbounded();

    // Act
    let asked = rustide.context.update(|app| ask(app, origin, sender));
    let is_open = rustide.is_question_open();
    rustide.context.run_until_parked();

    // Assert
    assert!(matches!(outcome, Some(RunOutcome::Asked { .. })), "{outcome:?}");
    assert_eq!((first_answer, asked, is_open), (Some("cancel"), Ok(()), false));
    assert_eq!((later.try_recv().ok(), later.try_recv().ok()), (Some("cancel"), None));
}
