//! Integration tests for [`LocalConnection`].

use std::{
    io::{ErrorKind, Read as _, Write as _},
    time::Duration,
};

use rustide_platform::{LocalConnection, fixtures::LocalServer};

/// How long a call may wait for something that comes for sure. It only keeps a broken test from hanging.
const PATIENCE: Duration = Duration::from_secs(60);

/// How long a call waits for something that never comes.
const SHORT_WAIT: Duration = Duration::from_millis(20);

#[test]
fn open_when_nobody_listens_should_return_not_found() {
    // Arrange
    let server = LocalServer::start().expect("a server starts");
    let missing = server.path().with_file_name("rustide-test-nobody-listens-here");

    // Act
    let result = LocalConnection::open(&missing);

    // Assert
    assert_eq!(result.map(drop).map_err(|error| error.kind()), Err(ErrorKind::NotFound));
}

#[test]
fn read_when_the_other_side_wrote_should_return_its_bytes() {
    // Arrange
    let server = LocalServer::start().expect("a server starts");
    let mut connection = LocalConnection::open(server.path()).expect("the server listens");
    let mut other_side = server.accept().expect("the client has connected");
    other_side.write_all(b"numbers").expect("the bytes fit into the connection");
    let mut buffer = [0; 64];

    // Act
    let count = connection.read(&mut buffer, PATIENCE).expect("the bytes arrive");

    // Assert
    assert_eq!(&buffer[..count], b"numbers");
}

#[test]
fn read_when_nothing_comes_should_time_out_and_lose_nothing_that_comes_later() {
    // Arrange
    let server = LocalServer::start().expect("a server starts");
    let mut connection = LocalConnection::open(server.path()).expect("the server listens");
    let mut other_side = server.accept().expect("the client has connected");
    let mut buffer = [0; 64];

    // Act
    let first = connection.read(&mut buffer, SHORT_WAIT).map_err(|error| error.kind());
    other_side.write_all(b"late").expect("the bytes fit into the connection");
    let count = connection.read(&mut buffer, PATIENCE).expect("the bytes arrive");

    // Assert
    assert_eq!(first, Err(ErrorKind::TimedOut));
    assert_eq!(&buffer[..count], b"late");
}

#[test]
fn read_when_the_other_side_has_closed_should_return_zero() {
    // Arrange
    let server = LocalServer::start().expect("a server starts");
    let mut connection = LocalConnection::open(server.path()).expect("the server listens");
    drop(server.accept().expect("the client has connected"));
    drop(server);

    // Act
    let count = connection.read(&mut [0; 8], PATIENCE).expect("the end is no failure");

    // Assert
    assert_eq!(count, 0);
}

#[test]
fn write_all_when_the_other_side_reads_should_bring_every_byte() {
    // Arrange
    let server = LocalServer::start().expect("a server starts");
    let mut connection = LocalConnection::open(server.path()).expect("the server listens");
    let mut other_side = server.accept().expect("the client has connected");

    // Act
    connection.write_all(b"request", PATIENCE).expect("the bytes fit into the connection");

    // Assert
    let mut received = [0; 7];
    other_side.read_exact(&mut received).expect("the bytes arrive");
    assert_eq!(&received, b"request");
}

#[test]
fn write_all_when_the_other_side_never_reads_should_time_out() {
    // Arrange
    let server = LocalServer::start().expect("a server starts");
    let mut connection = LocalConnection::open(server.path()).expect("the server listens");
    let _other_side = server.accept().expect("the client has connected");

    // Act
    let result = connection.write_all(&vec![0; 16 * 1024 * 1024], SHORT_WAIT);

    // Assert
    assert_eq!(result.map_err(|error| error.kind()), Err(ErrorKind::TimedOut));
}
