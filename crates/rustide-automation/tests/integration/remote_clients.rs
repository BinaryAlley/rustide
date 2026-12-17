//! Integration tests for the clients that reach a running Rustide: in process, and over the loopback interface.

use std::{
    io::{BufRead as _, BufReader, Read as _, Write as _},
    net::{Ipv4Addr, TcpListener, TcpStream},
    rc::Rc,
    thread,
};

use gpui::TestAppContext;
use rustide_automation::{
    AutomationClient as _, AutomationEndpoint, AutomationError, AutomationRequest, AutomationResponse, TcpAutomationClient, listen_for_automation,
    start_automation,
};
use rustide_user_interface::StateRegistry;
use serde_json::json;

/// Runs `work` on another thread while `context` answers automation requests, and returns what `work` returned.
fn on_another_thread<T: Send + 'static>(context: &TestAppContext, work: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (sender, receiver) = async_channel::bounded(1);
    let worker = thread::spawn(move || {
        let result = work();
        let _sent = sender.send_blocking(result);
    });
    context.executor().allow_parking();
    let result = context.foreground_executor().block_test(receiver.recv()).ok();
    worker.join().ok()?;
    result
}

#[test]
fn send_when_clients_ask_from_other_threads_should_get_answers_from_the_user_interface_thread() {
    // Arrange
    let context = TestAppContext::single();
    context.update(|app| StateRegistry::register(app, "test.state", "A state.", Rc::new(|_| json!("value")))).expect("the id is new");
    let (client, task) = context.update(start_automation);
    task.detach();
    let tcp_endpoint = listen_for_automation(client.clone()).expect("a loopback port can be opened");

    // Act
    let answers = on_another_thread(&context, move || {
        let in_process = client.send(AutomationRequest::ReadState { state: "test.state".to_owned() });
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
    let (client, task) = context.update(start_automation);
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
    let (client, task) = context.update(start_automation);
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
    let (client, answering) = context.update(start_automation);
    drop(answering);
    context.run_until_parked();
    let endpoint = listen_for_automation(client).expect("a loopback port can be opened");

    // Act
    let answer = TcpAutomationClient::connect(&endpoint).and_then(|tcp_client| tcp_client.send(AutomationRequest::ListCommands));

    // Assert
    assert!(matches!(answer, Ok(AutomationResponse::Error { .. })), "answer: {answer:?}");
}
