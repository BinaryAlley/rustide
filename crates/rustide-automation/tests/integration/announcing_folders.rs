//! Integration tests for saying which folders an agent was given, in process and over the loopback interface.

use std::{
    cell::RefCell,
    collections::BTreeMap,
    fs,
    io::{BufRead as _, BufReader, Write as _},
    net::{Ipv4Addr, TcpListener},
    path::PathBuf,
    rc::Rc,
    slice, thread,
};

use gpui::TestAppContext;
use rustide_automation::{
    AutomationClient, AutomationEndpoint, AutomationError, AutomationRequest, TcpAutomationClient, fixtures::FakeAutomationClient, listen_for_automation,
    start_automation,
};
use rustide_commands::{Command, CommandId, CommandOrigin};
use rustide_user_interface::{CommandDispatcher, CommandHandler, FileAccess, fixtures::with_mcp_on};

use crate::remote_clients::on_another_thread;

/// A command that asks whether whoever runs it may use a file.
const ASKING: CommandId = CommandId::new("test.ask-for-file");

/// Covers MCPOPTIONS-059, "says once": the same folders can be named again, but no others, whatever became of the first time.
#[test]
fn announce_folders_when_called_again_should_accept_only_what_was_named_before() {
    // Arrange
    let context = TestAppContext::single();
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let (first, second, missing) = (folder.path().to_path_buf(), folder.path().join(".."), folder.path().join("missing"));
    let (client, _answering) = context.update(with_mcp_on(start_automation));
    let late_client = client.new_connection();

    // Act
    let accepted = [vec![first.clone()], vec![first.clone()], vec![]].map(|folders| client.announce_folders(&folders));
    let other = client.announce_folders(&[first.clone(), second]);
    let refused = late_client.announce_folders(slice::from_ref(&missing));
    let after_refused = late_client.announce_folders(&[first]);

    // Assert
    assert_eq!(accepted, [Ok(()), Ok(()), Ok(())]);
    assert!(matches!(other, Err(AutomationError::FoldersRefused { .. })), "other: {other:?}");
    assert!(matches!(&refused, Err(AutomationError::FoldersRefused { reason }) if reason.contains(&missing.display().to_string())), "refused: {refused:?}");
    assert!(matches!(after_refused, Err(AutomationError::FoldersRefused { .. })), "after: {after_refused:?}");
}

#[test]
fn announce_folders_when_one_is_no_folder_should_name_it() {
    // Arrange
    let context = TestAppContext::single();
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let file = folder.path().join("file.txt");
    fs::write(&file, "text").expect("the file can be written");
    let (client, _answering) = context.update(with_mcp_on(start_automation));

    for refused in [PathBuf::from("relative"), PathBuf::new(), file] {
        // Act
        let answer = client.new_connection().announce_folders(&[folder.path().to_path_buf(), refused.clone()]);

        // Assert
        let message = answer.expect_err("an agent cannot be given it").to_string();
        assert!(message.contains(&refused.display().to_string()), "case: {refused:?}, {message}");
        assert!(!message.contains(&format!("{}:", folder.path().display())), "the other one can be used: {message}");
    }
}

/// Covers MCPOPTIONS-059 over the wire, for a connection that has asked for something before.
#[test]
fn announce_folders_when_sent_over_tcp_should_be_accepted_only_as_the_first_line() {
    // Arrange
    let context = TestAppContext::single();
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let folders = vec![folder.path().to_path_buf()];
    let (client, task) = context.update(with_mcp_on(start_automation));
    task.detach();
    let endpoint = listen_for_automation(client).expect("a loopback port can be opened");

    // Act
    let answers = on_another_thread(&context, move || {
        let [first_client, late_client] = [TcpAutomationClient::connect(&endpoint)?, TcpAutomationClient::connect(&endpoint)?];
        let first = first_client.announce_folders(&folders);
        let second = first_client.announce_folders(&folders);
        let request = late_client.send(AutomationRequest::ListStates);
        Ok::<_, AutomationError>((first, second, request, late_client.announce_folders(&folders)))
    });

    // Assert
    let (first, second, request, late) = answers.and_then(Result::ok).expect("the clients connect");
    assert_eq!(first, Ok(()));
    assert!(matches!(second, Err(AutomationError::FoldersRefused { .. })), "second: {second:?}");
    assert!(request.is_ok(), "request: {request:?}");
    assert!(matches!(late, Err(AutomationError::FoldersRefused { .. })), "late: {late:?}");
}

#[test]
fn announce_folders_when_the_server_misbehaves_should_fail_without_hanging() {
    // Arrange
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a loopback port can be opened");
    let port = listener.local_addr().expect("the port is known").port();
    let server = thread::spawn(move || -> Option<()> {
        for answer in ["", "not json\n", "{\"type\":\"states\",\"body\":{\"states\":[]}}\n"] {
            let (mut stream, _) = listener.accept().ok()?;
            let mut lines = BufReader::new(stream.try_clone().ok()?).lines();
            let _token_and_folders = (lines.next(), lines.next());
            stream.write_all(answer.as_bytes()).ok()?;
        }
        Some(())
    });
    let endpoint = AutomationEndpoint { port, token: "token".to_owned() };

    // Act
    let [closed, garbage, other] = [(); 3].map(|()| TcpAutomationClient::connect(&endpoint).and_then(|client| client.announce_folders(&[])));
    let _joined = server.join();

    // Assert
    assert!(matches!(closed, Err(AutomationError::Disconnected { .. })), "closed: {closed:?}");
    assert!(matches!(garbage, Err(AutomationError::InvalidMessage { .. })), "garbage: {garbage:?}");
    assert!(matches!(other, Err(AutomationError::InvalidMessage { .. })), "other: {other:?}");
}

#[test]
fn announce_folders_when_rustide_has_stopped_should_fail() {
    // Arrange
    let context = TestAppContext::single();
    let (client, answering) = context.update(with_mcp_on(start_automation));
    drop(answering);
    context.run_until_parked();

    // Act
    let answer = client.announce_folders(&[]);

    // Assert
    assert!(matches!(answer, Err(AutomationError::Disconnected { .. })), "answer: {answer:?}");
}

#[test]
fn announce_folders_when_a_client_does_not_implement_it_should_send_nothing() {
    // Arrange
    let client = FakeAutomationClient::default();

    // Act
    let answer = client.announce_folders(&[PathBuf::from("anything")]);

    // Assert
    assert_eq!(answer, Ok(()));
    assert_eq!(client.requests(), Vec::new());
}

/// Covers MCPOPTIONS-059, "belong to its connection": while two agents are connected neither gets the folders of the other, and when a connection ends its
/// folders end with it, so that neither a later agent nor what the first one left behind may use them.
#[test]
fn announce_folders_when_a_connection_ends_should_end_with_it() {
    // Arrange
    let context = TestAppContext::single();
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let file = folder.path().join("file.txt");
    let asked: Rc<RefCell<Vec<(CommandOrigin, bool)>>> = Rc::default();
    let answers = Rc::clone(&asked);
    let asked_file = file.clone();
    let ask: CommandHandler = Rc::new(move |_, app| {
        answers.borrow_mut().push((CommandDispatcher::origin(app), FileAccess::now(app).check(&asked_file, None).is_ok()));
        Ok(())
    });
    context.update(|app| CommandDispatcher::register(app, Command::new(ASKING, "Ask"), Some(ask))).expect("the id is new");
    let (client, task) = context.update(with_mcp_on(start_automation));
    task.detach();
    let [first, second, later] = [(); 3].map(|()| client.new_connection());
    let folders = vec![folder.path().to_path_buf()];
    let request = || AutomationRequest::RunCommand { command: ASKING.as_str().to_owned(), arguments: BTreeMap::new() };

    // Act
    let sent = on_another_thread(&context, move || {
        first.announce_folders(&folders)?;
        first.send(request())?;
        second.send(request())?;
        drop(first);
        later.send(request())
    });
    context.run_until_parked();

    // Assert
    assert!(matches!(sent, Some(Ok(_))), "sent: {sent:?}");
    let asked = asked.take();
    assert_eq!(asked.iter().map(|(_, is_allowed)| *is_allowed).collect::<Vec<_>>(), [true, false, false], "the first, the second and the later agent");
    let ended = asked.first().map(|(origin, _)| *origin).expect("the first agent asked");
    let left_behind = context.update(|app| CommandDispatcher::run_for(app, ended, |ended_app| FileAccess::now(ended_app).check(&file, None)));
    assert!(left_behind.is_err(), "nobody is there any more to whom the folder was given");
}
