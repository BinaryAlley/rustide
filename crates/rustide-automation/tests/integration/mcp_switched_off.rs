//! Integration tests for what agents get while MCP is off (specs/options/mcp-page.md, MCPOPTIONS-011 and MCPOPTIONS-012): nothing at all, whenever their
//! request comes.

use std::{cell::Cell, rc::Rc};

use gpui::TestAppContext;
use rustide_automation::{AutomationClient as _, AutomationError, AutomationRequest, AutomationResponse, ChannelAutomationClient, start_automation};
use rustide_commands::{Command, CommandId};
use rustide_user_interface::{CommandDispatcher, StateRegistry, fixtures::switch_mcp};
use serde_json::json;

use crate::remote_clients::on_another_thread;

/// A harmless command, which every agent may run while MCP is on.
const COUNT: CommandId = CommandId::new("test.count");

/// The state of these tests.
const STATE: &str = "test.state";

/// Creates an application with [`COUNT`] and [`STATE`] and MCP on or off, and returns it with a client and the number of runs of the command.
#[expect(clippy::expect_used, reason = "a test setup that fails must fail the test")]
fn shell_with_mcp(is_on: bool) -> (TestAppContext, ChannelAutomationClient, Rc<Cell<usize>>) {
    let context = TestAppContext::single();
    let runs = Rc::new(Cell::new(0));
    let counted = Rc::clone(&runs);
    let (client, answering) = context.update(|app| {
        StateRegistry::register(app, STATE, "A state.", Rc::new(|_| json!("value"))).expect("the id is new");
        let handler = Rc::new(move |_: &_, _: &mut _| {
            counted.set(counted.get() + 1);
            Ok(())
        });
        CommandDispatcher::register(app, Command::new(COUNT, "Count"), Some(handler)).expect("the id is new");
        switch_mcp(app, is_on);
        start_automation(app)
    });
    answering.detach();
    (context, client, runs)
}

/// Returns one request of each kind.
fn requests() -> [AutomationRequest; 4] {
    [
        AutomationRequest::ListCommands,
        AutomationRequest::ListStates,
        AutomationRequest::ReadState { state: STATE.to_owned(), start: None, count: None },
        AutomationRequest::RunCommand { command: COUNT.as_str().to_owned(), arguments: [].into() },
    ]
}

/// Sends every request of [`requests`] through `client` and returns the answers.
fn answers(context: &TestAppContext, client: ChannelAutomationClient) -> Vec<Result<AutomationResponse, AutomationError>> {
    on_another_thread(context, move || requests().map(|request| client.send(request)).into_iter().collect()).unwrap_or_default()
}

/// Covers MCPOPTIONS-011 and MCPOPTIONS-012: a request that comes when MCP is off already is not answered, whatever it asks for, and runs nothing.
#[test]
fn send_when_mcp_is_off_before_the_request_comes_should_answer_nothing() {
    // Arrange
    let (context, client, runs) = shell_with_mcp(false);

    // Act
    let answers = answers(&context, client);

    // Assert
    let answered: Vec<_> = answers.iter().filter(|answer| !matches!(answer, Err(AutomationError::Disconnected { .. }))).collect();
    assert_eq!(answers.len(), requests().len());
    assert!(answered.is_empty(), "{answered:?}");
    assert_eq!(runs.get(), 0, "the command ran");
}

/// Covers MCPOPTIONS-011 from its other side: the same requests are answered while MCP is on.
#[test]
fn send_when_mcp_is_on_should_answer_every_request() {
    // Arrange
    let (context, client, runs) = shell_with_mcp(true);

    // Act
    let answers = answers(&context, client);

    // Assert
    assert!(answers.len() == requests().len() && answers.iter().all(Result::is_ok), "{answers:?}");
    assert_eq!(runs.get(), 1);
}
