//! Integration tests for states that need something done in the background before an agent reads them (COMPARE-105), as the readings come in through its
//! connection.

use std::{
    cell::RefCell,
    rc::Rc,
    thread,
    time::{Duration, Instant},
};

use gpui::{App, Task, TestAppContext};
use rustide_automation::{AutomationClient, AutomationRequest, AutomationResponse, ChannelAutomationClient, start_automation};
use rustide_commands::CommandOrigin;
use rustide_user_interface::{AgentConnections, CommandDispatcher, StateRegistry, fixtures::with_mcp_on};
use serde_json::json;

/// The state of these tests.
const PREPARED: &str = "test.prepared";

/// A state that needs nothing done before it is read.
const PLAIN: &str = "test.plain";

/// The time after which an agent that got no answer gives up. It only keeps a test from hanging: an answer takes a moment.
const PATIENCE: Duration = Duration::from_secs(60);

/// A Rustide with MCP on in which an agent waits for [`PREPARED`], because the disk that has to be asked first does not answer.
struct WaitingRustide {
    /// The application.
    context: TestAppContext,
    /// The agent that waits.
    client: ChannelAutomationClient,
    /// What answers the agents.
    answering: Task<()>,
    /// Lets the disk answer.
    disk: async_channel::Sender<()>,
    /// Where the answer to the agent that waits arrives.
    waiting: async_channel::Receiver<bool>,
}

impl WaitingRustide {
    /// Starts the app and lets the agent ask, until the disk is asked for it.
    fn new() -> Result<Self, &'static str> {
        let context = TestAppContext::single();
        let (disk, answer) = async_channel::unbounded::<()>();
        let (asked_sender, asked) = async_channel::unbounded();
        context.update(|app| {
            StateRegistry::register(app, PREPARED, "Waits for the disk.", Rc::new(|_| json!("prepared")))?;
            StateRegistry::register(app, PLAIN, "Waits for nothing.", Rc::new(|_| json!("plain")))?;
            let preparation = move |prepare_app: &mut App| {
                let (disk_answer, asked_now) = (answer.clone(), asked_sender.clone());
                prepare_app.spawn(async move |_| {
                    let _is_noted = asked_now.send(()).await.is_ok();
                    let _has_answered = disk_answer.recv().await.is_ok();
                })
            };
            StateRegistry::set_preparation(app, PREPARED, Rc::new(preparation));
            Ok::<(), &'static str>(())
        })?;
        let (client, answering) = context.update(with_mcp_on(start_automation));
        context.executor().allow_parking();
        let (sender, waiting) = async_channel::bounded(1);
        let reader = client.clone();
        thread::spawn(move || sender.send_blocking(reader.send(read(PREPARED)).is_ok()));
        context.foreground_executor().block_test(asked.recv()).map_err(|_| "the disk is never asked")?;
        Ok(Self { context, client, answering, disk, waiting })
    }

    /// Returns what another agent is answered to `requests` while the first one waits, or `None` when it is not answered.
    fn ask_as_another_agent(&self, requests: Vec<AutomationRequest>) -> Option<Vec<AutomationResponse>> {
        let other = self.client.new_connection();
        let (sender, answers) = async_channel::bounded(1);
        thread::spawn(move || sender.send_blocking(requests.into_iter().map(|request| other.send(request)).collect::<Result<Vec<_>, _>>().ok()));
        // The scheduler of the tests panics when nothing happens for some seconds, so it is not the one that waits here.
        let deadline = Instant::now() + PATIENCE;
        while Instant::now() < deadline {
            self.context.run_until_parked();
            if let Ok(told) = answers.try_recv() {
                return told;
            }
            thread::park_timeout(Duration::from_millis(10));
        }
        None
    }

    /// Lets the app do what it can until the agent that waits has got its answer, and returns whether that was one, or `None` when nothing came. The clock of
    /// the app stands still meanwhile.
    fn answer_without_time(&self) -> Option<bool> {
        let deadline = Instant::now() + PATIENCE;
        while Instant::now() < deadline {
            self.context.run_until_parked();
            if let Ok(is_answered) = self.waiting.try_recv() {
                return Some(is_answered);
            }
            thread::park_timeout(Duration::from_millis(10));
        }
        None
    }
}

/// Returns the request to read `state`.
fn read(state: &str) -> AutomationRequest {
    AutomationRequest::ReadState { state: state.to_owned(), start: None, count: None }
}

#[test]
fn send_when_a_state_is_prepared_should_read_it_after_each_preparation_for_that_agent() {
    // Arrange
    let context = TestAppContext::single();
    let origins = Rc::new(RefCell::new(Vec::new()));
    let (prepared, read) = (Rc::clone(&origins), Rc::clone(&origins));
    context.update(|app| {
        StateRegistry::register(app, PREPARED, "How often it was prepared.", Rc::new(move |_| json!(read.borrow().len()))).expect("the id is new");
        StateRegistry::set_preparation(
            app,
            PREPARED,
            Rc::new(move |prepare_app: &mut App| {
                let (origin, noted) = (CommandDispatcher::origin(prepare_app), Rc::clone(&prepared));
                prepare_app.spawn(async move |_| noted.borrow_mut().push(origin))
            }),
        );
    });
    let (client, answering) = context.update(with_mcp_on(start_automation));
    answering.detach();
    context.executor().allow_parking();
    let (sender, receiver) = async_channel::bounded(1);

    // Act
    let worker = thread::spawn(move || {
        let request = AutomationRequest::ReadState { state: PREPARED.to_owned(), start: None, count: None };
        let _sent = sender.send_blocking([client.send(request.clone()), client.send(request)]);
    });
    let answers = context.foreground_executor().block_test(receiver.recv()).expect("both readings are answered");

    // Assert
    worker.join().expect("the agent does not panic");
    let values = answers.map(|answer| match answer {
        Ok(AutomationResponse::State { value, .. }) => value,
        other => panic!("the state is there: {other:?}"),
    });
    assert_eq!(values, [json!(1), json!(2)]);
    assert!(origins.borrow().iter().all(|origin| matches!(origin, CommandOrigin::Agent(Some(_)))), "{origins:?}");
}

/// Covers COMPARE-105 with AGENTS.md rules 24 and 63: a disk that does not answer holds up only the agent whose reading needs it.
#[test]
fn send_when_the_reading_of_one_agent_waits_for_the_disk_should_answer_another_agent() {
    // Arrange
    let rustide = WaitingRustide::new().expect("an agent waits for the disk");

    // Act
    let told = rustide.ask_as_another_agent(vec![AutomationRequest::ListStates, AutomationRequest::ListCommands, read(PLAIN)]);

    // Assert
    let is_first_waiting = rustide.waiting.is_empty() && !rustide.waiting.is_closed();
    drop(rustide.answering);
    assert!(is_first_waiting, "the first agent still waits for the disk");
    let values = told.map(|answers| {
        answers.into_iter().filter_map(|answer| if let AutomationResponse::State { value, .. } = answer { Some(value) } else { None }).collect()
    });
    assert_eq!(values, Some(vec![json!("plain")]), "what the other agent is told while the first one waits, None when it is not answered at all");
}

/// Covers COMPARE-105 with AGENTS.md rule 24: the window goes on while an agent's reading waits for a disk that does not answer, and once it does the agent is
/// answered.
#[test]
fn send_when_the_reading_of_an_agent_waits_for_the_disk_should_let_the_window_go_on() {
    // Arrange
    let rustide = WaitingRustide::new().expect("an agent waits for the disk");
    let (sender, has_gone_on) = async_channel::bounded(1);

    // Act
    rustide.context.update(|app| app.spawn(async move |_| sender.send(()).await.is_ok())).detach();
    let went_on = rustide.context.foreground_executor().block_test(has_gone_on.recv());
    let seen_by_a_person = rustide.context.read(|app| StateRegistry::read(app, PREPARED));
    let is_waiting = rustide.waiting.is_empty() && !rustide.waiting.is_closed();
    rustide.disk.try_send(()).expect("the disk can answer");
    let is_answered = rustide.context.foreground_executor().block_test(rustide.waiting.recv());

    // Assert
    assert_eq!((went_on.is_ok(), seen_by_a_person), (true, Some(json!("prepared"))));
    assert!(is_waiting, "the agent waits meanwhile");
    assert_eq!(is_answered, Ok(true));
}

/// Covers COMPARE-105: a disk that does not answer within ten seconds is waited for no longer, and the state is read as one that nothing was prepared for.
#[test]
fn send_when_the_disk_has_not_answered_for_ten_seconds_should_read_the_state_without_it() {
    // Arrange
    let rustide = WaitingRustide::new().expect("an agent waits for the disk");
    rustide.context.executor().advance_clock(Duration::from_secs(9));
    rustide.context.run_until_parked();
    let is_waiting = rustide.waiting.is_empty() && !rustide.waiting.is_closed();

    // Act
    rustide.context.executor().advance_clock(Duration::from_secs(1));
    let is_answered = rustide.answer_without_time();

    // Assert
    assert!(is_waiting, "the agent waits for some seconds");
    assert_eq!(is_answered, Some(true));
}

/// Covers COMPARE-105 and MCPOPTIONS-012: a reading that waits for the disk ends with its connection.
#[test]
fn send_when_the_connection_ends_while_its_reading_waits_should_end_the_reading() {
    // Arrange
    let rustide = WaitingRustide::new().expect("an agent waits for the disk");
    rustide.client.begin_session();
    rustide.context.run_until_parked();

    // Act
    rustide.context.update(AgentConnections::end_all);
    let is_answered = rustide.answer_without_time();

    // Assert
    assert_eq!(is_answered, Some(false), "the agent learns that its connection has ended");
}

/// Covers MCPOPTIONS-059: what an agent asks for after a reading that waits is answered after it.
#[test]
fn send_when_an_earlier_reading_of_the_same_agent_waits_should_answer_after_it() {
    // Arrange
    let rustide = WaitingRustide::new().expect("an agent waits for the disk");
    let (sender, later) = async_channel::bounded(1);
    let same_agent = rustide.client.clone();

    // Act
    thread::spawn(move || sender.send_blocking(same_agent.send(read(PLAIN)).is_ok()));
    let other_agent = rustide.ask_as_another_agent(vec![AutomationRequest::ListStates; 20]);
    let is_later_waiting = later.is_empty() && !later.is_closed();
    rustide.disk.try_send(()).expect("the disk can answer");
    let answers = (rustide.answer_without_time(), rustide.context.foreground_executor().block_test(later.recv()));

    // Assert
    assert!(other_agent.is_some(), "another agent is answered meanwhile");
    assert!(is_later_waiting, "the later request waits for the earlier one");
    assert_eq!(answers, (Some(true), Ok(true)));
}
