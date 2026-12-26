//! Integration tests for states that need something done in the background before an agent reads them (COMPARE-105), as the readings come in through its
//! connection.

use std::{cell::RefCell, rc::Rc, thread};

use gpui::{App, TestAppContext};
use rustide_automation::{AutomationClient, AutomationRequest, AutomationResponse, start_automation};
use rustide_commands::CommandOrigin;
use rustide_user_interface::{CommandDispatcher, StateRegistry, fixtures::with_mcp_on};
use serde_json::json;

/// The state of these tests.
const PREPARED: &str = "test.prepared";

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
