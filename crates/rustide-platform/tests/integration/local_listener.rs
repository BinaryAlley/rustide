//! Integration tests for [`LocalListener`] and for what [`LocalConnection`] offers the side that listens.

#[cfg(windows)]
use std::{io, process, thread, time::Duration};
use std::{io::ErrorKind, path::Path};

use rustide_platform::LocalListener;
#[cfg(windows)]
use rustide_platform::{LocalConnection, fixtures::pipe_rights};

/// How long a call may wait for something that comes for sure. It only keeps a broken test from hanging.
#[cfg(windows)]
const PATIENCE: Duration = Duration::from_secs(60);

/// How long a call waits for something that never comes.
#[cfg(windows)]
const SHORT_WAIT: Duration = Duration::from_millis(20);

/// Starts to listen under a name that no other test uses, because it has `purpose` in it.
///
/// # Errors
///
/// Returns the operating system's error when that is not possible.
#[cfg(windows)]
fn listener_for(purpose: &str) -> io::Result<LocalListener> {
    LocalListener::start(&format!("rustide-test-listener-{purpose}-{}", process::id()))
}

#[cfg(windows)]
#[test]
fn accept_when_a_program_connects_should_return_a_connection_in_both_directions() {
    // Arrange
    let mut listener = listener_for("both").expect("the pipe can be created");
    let mut client = LocalConnection::open(listener.path()).expect("the listener is there");
    client.write_all(b"question", PATIENCE).expect("the bytes fit into the connection");

    // Act
    let mut server = listener.accept(PATIENCE).expect("the client has connected");
    let mut question = [0; 8];
    let count = server.read(&mut question, PATIENCE).expect("the bytes arrive");
    server.write_all(b"answer", PATIENCE).expect("the bytes fit into the connection");
    let mut answer = [0; 6];
    client.read(&mut answer, PATIENCE).expect("the bytes arrive");

    // Assert
    assert_eq!((count, &question), (8, b"question"));
    assert_eq!(&answer, b"answer");
    assert_eq!(server.client_process_id().ok(), Some(process::id()));
}

#[cfg(windows)]
#[test]
fn accept_when_nobody_connects_should_time_out_and_take_who_comes_later() {
    // Arrange
    let mut listener = listener_for("late").expect("the pipe can be created");

    // Act
    let nobody = listener.accept(SHORT_WAIT).map(drop).map_err(|error| error.kind());
    let _client = LocalConnection::open(listener.path()).expect("the listener is still there");
    let somebody = listener.accept(PATIENCE);

    // Assert
    assert_eq!(nobody, Err(ErrorKind::TimedOut));
    assert!(somebody.is_ok(), "{somebody:?}");
}

/// Whoever connects and goes at once has still been there, and what it wrote is not lost.
#[cfg(windows)]
#[test]
fn accept_when_the_program_has_gone_again_should_return_what_it_wrote_and_then_the_end() {
    // Arrange
    let mut listener = listener_for("gone").expect("the pipe can be created");
    let mut client = LocalConnection::open(listener.path()).expect("the listener is there");
    client.write_all(b"last words", PATIENCE).expect("the bytes fit into the connection");
    drop(client);

    // Act
    let mut server = listener.accept(PATIENCE).expect("the client was there");
    let mut words = [0; 64];
    let counts = [server.read(&mut words, PATIENCE).ok(), server.read(&mut [0; 8], PATIENCE).ok()];

    // Assert
    assert_eq!(counts, [Some(10), Some(0)]);
    assert!(words.starts_with(b"last words"));
}

#[cfg(windows)]
#[test]
fn accept_when_many_connect_should_return_a_connection_for_each() {
    // Arrange
    let mut listener = listener_for("many").expect("the pipe can be created");
    let mut pairs = Vec::new();

    // Act
    for number in 0..5_u8 {
        let mut client = LocalConnection::open(listener.path()).expect("the listener has room for the next");
        client.write_all(&[number], PATIENCE).expect("the byte fits into the connection");
        pairs.push((client, listener.accept(PATIENCE).expect("the client has connected")));
    }

    // Assert
    for (number, (_, server)) in (0..5_u8).zip(&mut pairs) {
        let mut byte = [0];
        assert_eq!((server.read(&mut byte, PATIENCE).ok(), byte), (Some(1), [number]));
    }
}

#[cfg(windows)]
#[test]
fn start_when_the_name_is_taken_should_fail() {
    // Arrange
    let _first = listener_for("taken").expect("the pipe can be created");

    // Act
    let second = listener_for("taken");

    // Assert
    assert!(second.is_err(), "two listeners share a name");
}

/// Covers DEBUGRUN-146: one entry alone, for the user.
#[cfg(windows)]
#[test]
fn start_when_called_should_give_rights_to_the_user_alone() {
    // Arrange
    let listener = listener_for("rights").expect("the pipe can be created");

    // Act
    let rights = pipe_rights(listener.path()).expect("the user can read the rights");

    // Assert
    assert_eq!(rights.matches("(A;").count(), 1, "the rights are {rights}");
    assert!(rights.starts_with("D:P(A;;"), "the rights are {rights}");
}

#[cfg(windows)]
#[test]
fn end_when_another_thread_reads_should_end_the_connection_for_everybody() {
    // Arrange
    let mut listener = listener_for("end").expect("the pipe can be created");
    let mut client = LocalConnection::open(listener.path()).expect("the listener is there");
    let mut reading = listener.accept(PATIENCE).expect("the client has connected");
    let writing = reading.try_clone().expect("a connection can be had twice");
    let reader = thread::spawn(move || reading.read(&mut [0; 8], PATIENCE));

    // Act
    writing.end().expect("the connection can be ended");

    // Assert
    assert_eq!(reader.join().expect("the reader does not panic").ok(), Some(0));
    assert_eq!(client.read(&mut [0; 8], PATIENCE).ok(), Some(0));
    assert!(client.write_all(b"late", PATIENCE).is_err());
}

/// Nothing but the console window of a debugged program listens, and only Windows has one (DEBUGRUN-140).
#[test]
fn start_when_the_system_has_no_named_pipes_should_say_that_it_is_unsupported() {
    // Act
    let result = LocalListener::start("rustide-test-listener-unsupported").map(|listener| listener.path().starts_with(Path::new(r"\\.\pipe")));

    // Assert
    let expected = if cfg!(windows) { Ok(true) } else { Err(ErrorKind::Unsupported) };
    assert_eq!(result.map_err(|error| error.kind()), expected);
}
