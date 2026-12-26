//! Integration tests for [`ConsoleServer`], with real named pipes and this process in the place of the console host. No window opens.

use std::{
    io::{self, ErrorKind},
    iter,
    path::{Path, PathBuf},
    process, thread,
    time::{Duration, Instant},
};

use rustide_debug_console::{ConsoleError, ConsoleEvent, ConsoleScreen, ConsoleSecret, ConsoleServer, ConsoleWindow, MessageToConsoleHost};
use rustide_platform::{LocalConnection, fixtures::pipe_rights};

/// How long a test waits for the other side. It only guards against a test hanging.
const PATIENCE: Duration = Duration::from_secs(60);

/// How many strangers connect at the same time.
const STRANGER_COUNT: usize = 8;

/// How many screens a program that writes without end shows here.
const SCREEN_COUNT: usize = 2_000;

/// Returns the greeting with `secret`.
fn greeting(secret: &ConsoleSecret) -> Vec<u8> {
    format!("{{\"type\":\"hello\",\"version\":1,\"secret\":\"{}\"}}\n", secret.expose()).into_bytes()
}

/// Connects to `server`, also when it has no room at the moment, as the host and the hook do.
fn connect(path: &Path) -> io::Result<LocalConnection> {
    let begin = Instant::now();
    loop {
        match LocalConnection::open(path) {
            Err(error) if error.kind() != ErrorKind::NotFound && begin.elapsed() < PATIENCE => thread::yield_now(),
            connected => return connected,
        }
    }
}

/// Reads from `connection` until a line has ended or the connection has, and returns what was read.
fn read_line(connection: &mut LocalConnection) -> String {
    let mut read = Vec::new();
    let mut piece = [0; 512];
    while !read.ends_with(b"\n") {
        match connection.read(&mut piece, PATIENCE) {
            Ok(count) if count > 0 => read.extend(piece.iter().take(count)),
            Ok(_) | Err(_) => break,
        }
    }
    String::from_utf8_lossy(&read).into_owned()
}

/// Starts a server and lets this process greet as its host. Returns the window with the host's side of the connection and the secret of the hook.
fn served() -> Result<(ConsoleWindow, LocalConnection, ConsoleSecret, PathBuf), ConsoleError> {
    let failed = |error: io::Error| ConsoleError::ConnectionFailed { reason: error.to_string() };
    let server = ConsoleServer::start()?;
    let (path, hook_secret) = (server.path().to_path_buf(), server.hook_secret().clone());
    let mut host = connect(&path).map_err(failed)?;
    host.write_all(&greeting(server.host_secret()), PATIENCE).map_err(failed)?;
    let window = server.serve(process::id(), "Shop.exe", PATIENCE)?;
    Ok((window, host, hook_secret, path))
}

/// Covers DEBUGRUN-146 and DEBUGRUN-147: the process that Rustide started, with its secret, is welcomed and told the title and the end.
#[test]
fn serve_when_the_host_greets_should_welcome_it_and_pass_on_what_it_is_told() {
    // Arrange
    let (window, mut host, ..) = served().expect("the host is let in");

    // Act
    let welcome = read_line(&mut host);
    window.messages.try_send(MessageToConsoleHost::Ended { exit_code: Some(3), closes: false }).expect("the window is open");
    let ended = read_line(&mut host);

    // Assert
    assert_eq!(welcome, "{\"type\":\"welcome\",\"version\":1,\"title\":\"Shop.exe\"}\n");
    assert_eq!(ended, "{\"type\":\"ended\",\"exitCode\":3,\"closes\":false}\n");
}

/// Covers DEBUGRUN-147: the host hears of the process after its welcome and before the end, each as a line of its own, also when both are told at once.
#[test]
fn serve_when_the_process_and_the_end_are_told_should_pass_them_on_in_order() {
    // Arrange
    let (window, mut host, ..) = served().expect("the host is let in");

    // Act
    for message in [MessageToConsoleHost::Running { process_id: 4711 }, MessageToConsoleHost::Ended { exit_code: None, closes: true }] {
        window.messages.try_send(message).expect("the window is open");
    }
    let mut told = String::new();
    while told.lines().count() < 3 {
        let read = read_line(&mut host);
        if read.is_empty() {
            break;
        }
        told.push_str(&read);
    }

    // Assert
    let lines: Vec<&str> = told.lines().collect();
    assert_eq!(
        lines,
        [
            "{\"type\":\"welcome\",\"version\":1,\"title\":\"Shop.exe\"}",
            "{\"type\":\"running\",\"processId\":4711}",
            "{\"type\":\"ended\",\"exitCode\":null,\"closes\":true}",
        ]
    );
}

/// Covers DEBUGRUN-146: the secret of the host is not enough. Another process than the one that Rustide started gets no answer, and is no host.
#[test]
fn serve_when_another_process_shows_the_secret_of_the_host_should_not_let_it_in() {
    // Arrange
    let server = ConsoleServer::start().expect("the pipe can be created");
    let mut stranger = connect(server.path()).expect("the pipe is there");
    stranger.write_all(&greeting(server.host_secret()), PATIENCE).expect("the pipe takes a line");
    let other_process = process::id().wrapping_add(4);

    // Act
    let result = server.serve(other_process, "Shop.exe", Duration::from_secs(2));
    let answer = read_line(&mut stranger);

    // Assert
    assert_eq!(result.map(|_| ()), Err(ConsoleError::NoGreeting));
    assert_eq!(answer, "", "the stranger got an answer");
}

/// Covers DEBUGRUN-146: strangers that connect and say nothing, or something wrong, take the place of nobody. The host and the hook still come through.
#[test]
fn serve_when_strangers_hold_connections_should_still_let_the_host_and_the_hook_in() {
    // Arrange
    let server = ConsoleServer::start().expect("the pipe can be created");
    let path = server.path().to_path_buf();
    let (host_greeting, hook_greeting) = (greeting(server.host_secret()), greeting(server.hook_secret()));
    let serving = thread::spawn(move || server.serve(process::id(), "Shop.exe", PATIENCE));

    // Act
    let mut strangers: Vec<LocalConnection> = (0..STRANGER_COUNT).filter_map(|_| connect(&path).ok()).collect();
    let guess = strangers.first_mut().map(|stranger| stranger.write_all(b"{\"type\":\"hello\",\"version\":1,\"secret\":\"guess\"}\n", PATIENCE));
    let mut host = connect(&path).expect("the pipe is there for the host");
    host.write_all(&host_greeting, PATIENCE).expect("the pipe takes a line");
    let window = serving.join().expect("the server does not panic").expect("the host is let in");
    let mut hook = connect(&path).expect("the pipe is there for the hook");
    hook.write_all(&hook_greeting, PATIENCE).and_then(|()| hook.write_all(b"{\"type\":\"moved\"}\n", PATIENCE)).expect("the pipe takes two lines");
    let moved = iter::from_fn(|| window.events.recv_blocking().ok()).find(|event| *event == ConsoleEvent::ProgramMoved);

    // Assert
    assert_eq!(strangers.len(), STRANGER_COUNT);
    assert!(guess.is_some_and(|written| written.is_ok()));
    assert_eq!(moved, Some(ConsoleEvent::ProgramMoved));
}

/// Covers DEBUGRUN-145 and DEBUGRUN-146: a host that never greets is given up, and nobody can connect for its window afterwards.
#[test]
fn serve_when_nobody_greets_in_time_should_give_up_and_take_the_pipe_away() {
    // Arrange
    let server = ConsoleServer::start().expect("the pipe can be created");
    let path = server.path().to_path_buf();

    // Act
    let result = server.serve(process::id(), "Shop.exe", Duration::ZERO);

    // Assert
    assert_eq!(result.map(|_| ()), Err(ConsoleError::NoGreeting));
    assert!(LocalConnection::open(&path).is_err(), "the pipe is still there");
}

/// Covers DEBUGRUN-143 and DEBUGRUN-147: the window closes when its connection ends, so Rustide ends the connection as soon as it lets go of the window.
#[test]
fn window_when_it_is_let_go_should_end_the_connection_of_the_host() {
    // Arrange
    let (window, mut host, _, path) = served().expect("the host is let in");
    let welcome = read_line(&mut host);

    // Act
    drop(window);
    let rest = read_line(&mut host);
    // A pipe that is only busy with the last one who tried cannot be opened either, so only the error says that it is gone.
    let is_gone = || LocalConnection::open(&path).is_err_and(|error| error.kind() == ErrorKind::NotFound);
    let begin = Instant::now();
    while !is_gone() && begin.elapsed() < PATIENCE {
        thread::yield_now();
    }

    // Assert
    assert!(welcome.contains("welcome"), "no welcome: {welcome}");
    assert_eq!(rest, "", "something came instead of the end");
    assert!(host.write_all(b"{\"type\":\"screen\",\"lines\":[]}\n", PATIENCE).is_err(), "the connection is still there");
    assert!(is_gone(), "the pipe is still there");
}

/// Covers DEBUGRUN-148: a program that writes without end while Rustide has no time to look fills nothing: the newest screen is there, and besides it at most
/// the one that was already on its way.
#[test]
fn window_when_nobody_looks_at_its_screens_should_keep_the_newest_and_not_all() {
    // Arrange
    let (window, mut host, ..) = served().expect("the host is let in");

    // Act
    for number in 0..SCREEN_COUNT {
        host.write_all(format!("{{\"type\":\"screen\",\"lines\":[\"{number}\"]}}\n").as_bytes(), PATIENCE).expect("the screens are read all the time");
    }
    drop(host);
    let begin = Instant::now();
    while !window.events.is_closed() && begin.elapsed() < PATIENCE {
        thread::yield_now();
    }
    let events: Vec<ConsoleEvent> = iter::from_fn(|| window.events.try_recv().ok()).collect();

    // Assert
    let screens: Vec<&ConsoleEvent> = events.iter().filter(|event| matches!(event, ConsoleEvent::ScreenChanged(_))).collect();
    let newest = ConsoleEvent::ScreenChanged(ConsoleScreen::from_lines(vec![(SCREEN_COUNT - 1).to_string()]));
    assert_eq!(screens.last(), Some(&&newest));
    assert!(screens.len() <= 2, "{} screens are kept", screens.len());
}

/// Covers DEBUGRUN-146: each window has a pipe and secrets of its own, and nobody but the user has rights to the pipe. Without rights of its own a pipe can be
/// read by everybody.
#[test]
fn start_when_called_twice_should_make_two_pipes_that_are_the_users_alone() {
    // Arrange
    let everybody = [";;;WD)", ";;;AN)", ";;;AU)", ";;;BU)", ";;;BG)", ";;;IU)", ";;;NU)"];

    // Act
    let servers = [ConsoleServer::start(), ConsoleServer::start()].map(|server| server.expect("the pipe can be created"));

    // Assert
    let [first, second] = &servers;
    assert_ne!(first.path(), second.path());
    let secrets = [first.host_secret(), first.hook_secret(), second.host_secret(), second.hook_secret()];
    assert!(secrets.iter().enumerate().all(|(index, secret)| secrets.iter().skip(index + 1).all(|other| other != secret)), "a secret is there twice");
    for server in &servers {
        let rights = pipe_rights(server.path()).expect("the user can read the rights");
        assert!(rights.contains("(A;"), "nobody has rights, or everybody has: {rights}");
        assert!(!everybody.iter().any(|group| rights.contains(group)), "others have rights: {rights}");
    }
}
