//! Integration tests for the clients that reach a running Rustide: in process, and over the loopback interface.

use std::{
    io::{BufRead as _, BufReader, Read as _, Write as _},
    net::{Ipv4Addr, TcpListener, TcpStream},
    rc::Rc,
    thread,
};

use gpui::{App, TestAppContext};
use rustide_automation::{
    AutomationClient as _, AutomationEndpoint, AutomationError, AutomationListener, AutomationRequest, AutomationResponse, TcpAutomationClient,
    listen_for_automation, start_automation,
};
use rustide_user_interface::{StatePart, StateRegistry, fixtures::with_mcp_on};
use serde_json::json;

/// Runs `work` on another thread while `context` answers automation requests, and returns what `work` returned.
pub(crate) fn on_another_thread<T: Send + 'static>(context: &TestAppContext, work: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (sender, receiver) = async_channel::bounded(1);
    context.executor().allow_parking();
    let worker = thread::spawn(move || {
        let result = work();
        let _sent = sender.send_blocking(result);
    });
    let result = context.foreground_executor().block_test(receiver.recv()).ok();
    worker.join().ok()?;
    result
}

#[test]
fn send_when_clients_ask_from_other_threads_should_get_answers_from_the_user_interface_thread() {
    // Arrange
    let context = TestAppContext::single();
    context.update(|app| StateRegistry::register(app, "test.state", "A state.", Rc::new(|_| json!("value")))).expect("the id is new");
    let (client, task) = context.update(with_mcp_on(start_automation));
    task.detach();
    let tcp_endpoint = listen_for_automation(client.clone()).expect("a loopback port can be opened");

    // Act
    let answers = on_another_thread(&context, move || {
        let in_process = client.send(AutomationRequest::ReadState { state: "test.state".to_owned(), start: None, count: None });
        let tcp_client = TcpAutomationClient::connect(&tcp_endpoint)?;
        let over_tcp = tcp_client.send(AutomationRequest::ListStates);
        Ok::<_, AutomationError>((in_process, over_tcp))
    });

    // Assert
    let (in_process, over_tcp) = answers.and_then(Result::ok).expect("both clients get answers");
    assert_eq!(in_process, Ok(AutomationResponse::State { state: "test.state".to_owned(), value: json!("value") }));
    assert!(matches!(over_tcp, Ok(AutomationResponse::States { states }) if states.len() == 1));
}

#[test]
fn listen_for_automation_when_a_client_is_hostile_should_refuse_it() {
    // Arrange
    let context = TestAppContext::single();
    let (client, task) = context.update(with_mcp_on(start_automation));
    task.detach();
    let endpoint = listen_for_automation(client).expect("a loopback port can be opened");
    let wrong_token = AutomationEndpoint { port: endpoint.port, token: "wrong".to_owned() };
    let good_endpoint = endpoint;

    // Act
    let answers = on_another_thread(&context, move || {
        let refused = TcpAutomationClient::connect(&wrong_token).and_then(|tcp_client| tcp_client.send(AutomationRequest::ListStates));
        let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, good_endpoint.port)).ok()?;
        stream.write_all(format!("{}\nnot json\n", good_endpoint.token).as_bytes()).ok()?;
        let mut line = String::new();
        BufReader::new(stream).read_line(&mut line).ok()?;
        Some((refused, line))
    });

    // Assert
    let (refused, line) = answers.flatten().expect("the listener answers");
    assert!(matches!(refused, Err(AutomationError::Disconnected { .. })), "refused: {refused:?}");
    assert!(matches!(serde_json::from_str::<AutomationResponse>(&line), Ok(AutomationResponse::Error { .. })), "line: {line}");
}

#[test]
fn send_when_rustide_has_stopped_should_fail() {
    // Arrange
    let context = TestAppContext::single();
    let (client, task) = context.update(with_mcp_on(start_automation));
    drop(task);
    context.run_until_parked();

    // Act
    let answer = client.send(AutomationRequest::ListCommands);

    // Assert
    assert!(matches!(answer, Err(AutomationError::Disconnected { .. })));
}

#[test]
fn connect_when_nothing_listens_should_fail() {
    // Arrange
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a loopback port can be opened");
    let port = listener.local_addr().expect("the port is known").port();
    drop(listener);

    // Act
    let client = TcpAutomationClient::connect(&AutomationEndpoint { port, token: "token".to_owned() });

    // Assert
    assert!(matches!(client, Err(AutomationError::ConnectionFailed { .. })));
}

#[test]
fn send_when_the_server_misbehaves_should_fail_without_hanging() {
    // Arrange
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a loopback port can be opened");
    let port = listener.local_addr().expect("the port is known").port();
    let server = thread::spawn(move || -> Option<()> {
        let answers = ["", "not json\n"];
        for answer in answers {
            let (stream, _) = listener.accept().ok()?;
            let mut reader = BufReader::new(stream.try_clone().ok()?.take(1024));
            let mut token = String::new();
            let mut request = String::new();
            reader.read_line(&mut token).ok()?;
            reader.read_line(&mut request).ok()?;
            let mut writer = stream;
            writer.write_all(answer.as_bytes()).ok()?;
        }
        Some(())
    });
    let endpoint = AutomationEndpoint { port, token: "token".to_owned() };

    // Act
    let closed = TcpAutomationClient::connect(&endpoint).and_then(|client| client.send(AutomationRequest::ListStates));
    let garbage = TcpAutomationClient::connect(&endpoint).and_then(|client| client.send(AutomationRequest::ListStates));
    let _joined = server.join();

    // Assert
    assert!(matches!(closed, Err(AutomationError::Disconnected { .. })), "closed: {closed:?}");
    assert!(matches!(garbage, Err(AutomationError::InvalidMessage { .. })), "garbage: {garbage:?}");
}

#[test]
fn listen_for_automation_when_rustide_has_stopped_should_answer_with_an_error() {
    // Arrange
    let context = TestAppContext::single();
    let (client, answering) = context.update(with_mcp_on(start_automation));
    drop(answering);
    context.run_until_parked();
    let endpoint = listen_for_automation(client).expect("a loopback port can be opened");

    // Act
    let answer = TcpAutomationClient::connect(&endpoint).and_then(|tcp_client| tcp_client.send(AutomationRequest::ListCommands));

    // Assert
    assert!(matches!(answer, Ok(AutomationResponse::Error { .. })), "answer: {answer:?}");
}

/// Covers LONGSTATE-010 to LONGSTATE-012: a list that is longer than the longest answer another process accepts, 16 MiB, can be read in parts.
#[test]
fn send_when_a_long_state_is_too_large_for_one_answer_should_return_the_part_asked_for() {
    // Arrange
    let context = TestAppContext::single();
    let (item_count, item) = (20_000_usize, "x".repeat(1_000));
    let reader = Rc::new(move |_: &App, part: StatePart| {
        let items = vec![item.as_str(); part.count().min(item_count.saturating_sub(part.start()))];
        json!({ "items": items, "itemCount": item_count, "firstItem": part.start() })
    });
    context.update(|app| StateRegistry::register_long(app, "test.long", "A long state.", reader)).expect("the id is new");
    let (client, task) = context.update(with_mcp_on(start_automation));
    task.detach();
    let endpoint = listen_for_automation(client).expect("a loopback port can be opened");
    let parts = [(None, None), (Some(19_500), Some(1_000)), (Some(10_000), Some(20_000))];

    // Act
    let answers = on_another_thread(&context, move || {
        let tcp_client = TcpAutomationClient::connect(&endpoint)?;
        Ok::<_, AutomationError>(parts.map(|(start, count)| tcp_client.send(AutomationRequest::ReadState { state: "test.long".to_owned(), start, count })))
    });

    // Assert
    let answers = answers.and_then(Result::ok).expect("the client connects");
    let shown = answers.map(|answer| match answer {
        Ok(AutomationResponse::State { value, .. }) => {
            (value.get("items").and_then(|items| items.as_array()).map(Vec::len), value.get("firstItem").and_then(serde_json::Value::as_u64))
        }
        _ => (None, None),
    });
    assert_eq!(shown, [(Some(200), Some(0)), (Some(500), Some(19_500)), (Some(1_000), Some(10_000))]);
}

/// Covers MCPOPTIONS-012: closing the port ends the connections that are there and lets nobody in any more, whether an agent was connected or not.
#[test]
fn close_when_an_agent_is_connected_should_end_its_connection_and_the_port() {
    for has_agent in [true, false] {
        // Arrange
        let context = TestAppContext::single();
        let (client, task) = context.update(with_mcp_on(start_automation));
        task.detach();
        let listener = AutomationListener::start(client).expect("a loopback port can be opened");
        let endpoint = listener.endpoint().clone();

        // Act
        let answers = on_another_thread(&context, move || {
            let agent = has_agent.then(|| TcpAutomationClient::connect(&endpoint)).transpose()?;
            let before = agent.as_ref().map(|connected| connected.send(AutomationRequest::ListStates).is_ok());
            listener.close();
            let after = agent.as_ref().map(|connected| connected.send(AutomationRequest::ListStates).is_ok());
            Ok::<_, AutomationError>((before, after, TcpStream::connect((Ipv4Addr::LOCALHOST, endpoint.port)).is_ok()))
        });

        // Assert
        assert_eq!(answers, Some(Ok((has_agent.then_some(true), has_agent.then_some(false), false))), "agent: {has_agent}");
    }
}
