//! Unit tests for reading and writing the messages of a started host.

use std::io::{self, BufReader, Cursor, Read, Write};

use rustide_host_protocol::{CancelRequestNotification, MessageFromHost, MessageToHost, PROTOCOL_VERSION, RequestId};

use crate::{HostMessageError, read_host_message, read_host_ready, write_host_message};

/// A pipe whose other end is gone.
struct BrokenPipe;

impl Read for BrokenPipe {
    fn read(&mut self, _buffer: &mut [u8]) -> io::Result<usize> {
        Err(io::ErrorKind::BrokenPipe.into())
    }
}

impl Write for BrokenPipe {
    fn write(&mut self, _bytes: &[u8]) -> io::Result<usize> {
        Err(io::ErrorKind::BrokenPipe.into())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn read_host_ready_when_the_first_message_varies_should_take_only_the_ready_notification_of_this_version() {
    // Arrange
    let ready = |version: u32| format!("{{\"type\":\"hostReadyNotification\",\"body\":{{\"protocolVersion\":{version}}}}}\n");
    let response = "{\"type\":\"openWorkspaceResponse\",\"body\":{\"requestId\":1,\"completion\":{\"kind\":\"completed\"}}}\n".to_owned();
    let cases = [
        (ready(PROTOCOL_VERSION), Ok(())),
        (response, Err(HostMessageError::NotReady)),
        (ready(99), Err(HostMessageError::OtherVersion { version: 99 })),
        (String::new(), Err(HostMessageError::Exited)),
    ];

    for (line, expected) in cases {
        // Act
        let result = read_host_ready(&mut Cursor::new(&line));

        // Assert
        assert_eq!(result, expected, "line: {line}");
    }
}

#[test]
fn read_host_message_when_the_host_cannot_be_read_should_say_why() {
    // Act
    let unreadable = read_host_message(&mut BufReader::new(BrokenPipe));
    let no_message = read_host_message(&mut Cursor::new("not json\n"));

    // Assert
    assert!(matches!(unreadable, Err(HostMessageError::Unreadable { .. })), "unexpected result: {unreadable:?}");
    assert!(matches!(no_message, Err(HostMessageError::Invalid(_))), "unexpected result: {no_message:?}");
}

#[test]
fn write_host_message_when_called_should_write_one_line_or_say_why_not() {
    // Arrange
    let message = MessageToHost::CancelRequestNotification(CancelRequestNotification { request_id: RequestId::new(7) });
    let mut written = Vec::new();

    // Act
    let result = write_host_message(&mut written, &message);
    let broken = write_host_message(&mut BrokenPipe, &message);

    // Assert
    assert_eq!(result, Ok(()));
    assert_eq!(written, b"{\"type\":\"cancelRequestNotification\",\"body\":{\"requestId\":7}}\n");
    assert!(matches!(broken, Err(HostMessageError::Unwritable { .. })), "unexpected result: {broken:?}");
}

#[test]
fn read_host_message_when_there_are_several_should_read_one_at_a_time() {
    // Arrange
    let line = format!("{{\"type\":\"hostReadyNotification\",\"body\":{{\"protocolVersion\":{PROTOCOL_VERSION}}}}}\r\n");
    let mut reader = Cursor::new(line.repeat(2));

    // Act
    let results = [(); 3].map(|()| read_host_message(&mut reader));

    // Assert
    assert!(matches!(results, [Ok(MessageFromHost::HostReadyNotification(_)), Ok(_), Err(HostMessageError::Exited)]), "unexpected results: {results:?}");
}
