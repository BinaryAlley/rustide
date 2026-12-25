//! Integration tests for answers of agents that the feature that asked refuses, as they come in through an agent's connection (QUESTION-070).

use std::{cell::RefCell, collections::BTreeMap, rc::Rc, thread};

use gpui::{App, TestAppContext};
use rustide_automation::{AutomationClient, AutomationRequest, AutomationResponse, ChannelAutomationClient, RunOutcome, start_automation};
use rustide_commands::{Command, CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_user_interface::{
    ANSWER_QUESTION, CommandDispatcher, CommandHandler, Question, QuestionAnswer, QuestionError, QuestionKind, QuestionService, RegistrationError,
    fixtures::with_mcp_on, register_question_commands,
};
use serde_json::{Value, json};

/// The command of these tests that asks a question.
const ASKING: CommandId = CommandId::new("test.ask-checked");

/// The kind of question that [`ASKING`] asks.
const KIND: QuestionKind = QuestionKind {
    id: "test.checked",
    description: "Asks whether to go on.",
    answers: &[
        QuestionAnswer { id: "go-on", permissions: &[], is_default: true, is_way_out: false },
        QuestionAnswer { id: "cancel", permissions: &[], is_default: false, is_way_out: true },
    ],
    user_only: None,
};

/// Why the feature of these tests refuses an agent's answer.
const REASON: &str = "The file \"notes.txt\" is outside the folders that this agent may use.";

/// Answers with the one on whose behalf the feature was called, in order.
type Calls = Rc<RefCell<Vec<(&'static str, CommandOrigin)>>>;

/// A Rustide with the command [`ASKING`], whose feature refuses what an agent would be responsible for.
struct RefusingRustide {
    /// The app.
    context: TestAppContext,
    /// The client that the app was started with.
    client: ChannelAutomationClient,
    /// The answers that the feature was asked about.
    checks: Calls,
    /// The answers that the feature got.
    answers: Calls,
}

impl RefusingRustide {
    /// Starts the app with the command and the kind of question.
    ///
    /// # Errors
    ///
    /// Returns why one of them could not be registered.
    fn start() -> Result<Self, RegistrationError> {
        let context = TestAppContext::single();
        let (checks, answers) = (Calls::default(), Calls::default());
        let (seen_checks, seen_answers) = (Rc::clone(&checks), Rc::clone(&answers));
        context.update(|app| -> Result<(), RegistrationError> {
            register_question_commands(app)?;
            QuestionService::register(app, KIND)?;
            let handler: CommandHandler =
                Rc::new(move |_, handler_app| ask(handler_app, Rc::clone(&seen_checks), Rc::clone(&seen_answers)).map_err(|error| error.to_string()));
            CommandDispatcher::register(app, Command::new(ASKING, "Ask"), Some(handler))?;
            Ok(())
        })?;
        let (client, answering) = context.update(with_mcp_on(start_automation));
        answering.detach();
        Ok(Self { context, client, checks, answers })
    }

    /// Sends `request` through a clone of `client` on another thread and returns the response.
    fn send(&self, client: &ChannelAutomationClient, request: AutomationRequest) -> Option<AutomationResponse> {
        let (sender, receiver) = async_channel::bounded(1);
        let agent = client.clone();
        self.context.executor().allow_parking();
        let worker = thread::spawn(move || {
            let _sent = sender.send_blocking(agent.send(request));
        });
        let response = self.context.foreground_executor().block_test(receiver.recv()).ok()?;
        worker.join().ok()?;
        response.ok()
    }

    /// Lets `client` run `command` with `arguments` and returns the outcome.
    fn run(&self, client: &ChannelAutomationClient, command: CommandId, arguments: &[(&str, &str)]) -> Option<RunOutcome> {
        let arguments: BTreeMap<String, String> = arguments.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect();
        let request = AutomationRequest::RunCommand { command: command.as_str().to_owned(), arguments };
        let AutomationResponse::CommandRun { outcome } = self.send(client, request)? else { return None };
        Some(outcome)
    }

    /// Returns the state `shell.question` as `client` reads it.
    fn question(&self, client: &ChannelAutomationClient) -> Option<Value> {
        let request = AutomationRequest::ReadState { state: "shell.question".to_owned(), start: None, count: None };
        let AutomationResponse::State { value, .. } = self.send(client, request)? else { return None };
        Some(value)
    }

    /// Lets the user run `command` with `arguments`.
    fn run_as_user(&self, command: CommandId, arguments: &CommandArguments) -> CommandOutcome {
        let outcome = self.context.update(|app| CommandDispatcher::run(command, arguments, app));
        self.context.run_until_parked();
        outcome
    }
}

/// Asks the question of these tests for whoever runs the command now, and notes in `checks` and `answers` what the feature is asked and told.
///
/// # Errors
///
/// Returns why it is not asked.
fn ask(app: &mut App, checks: Calls, answers: Calls) -> Result<(), QuestionError> {
    let labels = vec![("go-on", "Go On".into()), ("cancel", "Cancel".into())];
    let origin = CommandDispatcher::origin(app);
    let question = Question { kind: KIND.id, origin, title: "Go On".into(), text: "Go on?".into(), items: Vec::new(), note: None, labels };
    let check = move |answer: &'static str, check_app: &mut App| {
        let responsible = CommandDispatcher::origin(check_app);
        checks.borrow_mut().push((answer, responsible));
        if matches!(responsible, CommandOrigin::Agent(_)) { Err(REASON.to_owned()) } else { Ok(()) }
    };
    let answered = move |answer: &'static str, answer_app: &mut App| answers.borrow_mut().push((answer, CommandDispatcher::origin(answer_app)));
    QuestionService::ask_with_check(app, question, check, answered).map(drop)
}

/// Covers QUESTION-070: the agent gets the feature's reason and sees the same question as before, and the person can still give that answer.
#[test]
fn send_when_an_agents_answer_to_a_persons_question_is_refused_should_return_the_reason_and_leave_the_question_to_the_person() {
    // Arrange
    let rustide = RefusingRustide::start().expect("nothing is registered yet");
    let agent = rustide.client.new_connection();
    let CommandOutcome::Asked { question } = rustide.run_as_user(ASKING, &CommandArguments::default()) else { panic!("the command asks") };
    let number = question.to_string();
    let before = rustide.question(&agent).expect("the state can be read");

    // Act
    let outcome = rustide.run(&agent, ANSWER_QUESTION, &[("question", &number), ("answer", "go-on")]);

    // Assert
    assert_eq!(outcome, Some(RunOutcome::Failed { message: REASON.to_owned() }));
    assert_eq!(before.get("id"), Some(&json!(question)));
    assert_eq!(rustide.question(&agent), Some(before));
    assert!(matches!(rustide.checks.borrow().as_slice(), [("go-on", CommandOrigin::Agent(Some(_)))]), "{:?}", rustide.checks.borrow());
    assert_eq!(*rustide.answers.borrow(), []);
    let by_the_person = rustide.run_as_user(ANSWER_QUESTION, &CommandArguments::default().with("question", number.as_str()).with("answer", "go-on"));
    assert_eq!(by_the_person, CommandOutcome::Completed);
    assert_eq!(*rustide.answers.borrow(), [("go-on", CommandOrigin::User)]);
}

/// Covers QUESTION-070: after a refusal the agent can still give the way out, which is not checked.
#[test]
fn send_when_the_agent_gives_the_way_out_after_a_refusal_should_close_the_question() {
    // Arrange
    let rustide = RefusingRustide::start().expect("nothing is registered yet");
    let agent = rustide.client.new_connection();
    let Some(RunOutcome::Asked { question, .. }) = rustide.run(&agent, ASKING, &[]) else { panic!("the command asks") };
    let number = question.to_string();
    let refused = rustide.run(&agent, ANSWER_QUESTION, &[("question", &number), ("answer", "go-on")]);

    // Act
    let outcome = rustide.run(&agent, ANSWER_QUESTION, &[("question", &number), ("answer", "cancel")]);

    // Assert
    assert_eq!(refused, Some(RunOutcome::Failed { message: REASON.to_owned() }));
    assert!(matches!(outcome, Some(RunOutcome::Completed { .. })), "{outcome:?}");
    assert_eq!(rustide.checks.borrow().len(), 1);
    assert!(matches!(rustide.answers.borrow().as_slice(), [("cancel", CommandOrigin::Agent(Some(_)))]), "{:?}", rustide.answers.borrow());
    assert_eq!(rustide.question(&agent).as_ref().and_then(|state| state.get("id")), Some(&Value::Null));
}

/// Covers QUESTION-070 and QUESTION-065: a question whose answer was refused still ends with the connection of the agent that caused it.
#[test]
fn drop_when_the_agents_answer_was_refused_should_give_its_question_the_way_out() {
    // Arrange
    let rustide = RefusingRustide::start().expect("nothing is registered yet");
    let agent = rustide.client.new_connection();
    let Some(RunOutcome::Asked { question, .. }) = rustide.run(&agent, ASKING, &[]) else { panic!("the command asks") };
    let refused = rustide.run(&agent, ANSWER_QUESTION, &[("question", &question.to_string()), ("answer", "go-on")]);
    let answers_before = rustide.answers.borrow().clone();

    // Act
    drop(agent);
    rustide.context.run_until_parked();

    // Assert
    assert_eq!((refused, answers_before), (Some(RunOutcome::Failed { message: REASON.to_owned() }), vec![]));
    assert_eq!(rustide.checks.borrow().len(), 1, "the way out is not checked");
    assert!(matches!(rustide.answers.borrow().as_slice(), [("cancel", CommandOrigin::Agent(Some(_)))]), "{:?}", rustide.answers.borrow());
    assert_eq!(rustide.context.read(QuestionService::check_none_open), Ok(()));
}
