//! The [`LocalConnection`] type.

use std::{io, path::Path, time::Duration};

#[cfg(windows)]
pub(crate) use crate::local_connection::named_pipe::NamedPipe as SystemConnection;
#[cfg(unix)]
pub(crate) use crate::local_connection::socket::Socket as SystemConnection;

#[cfg(windows)]
pub(crate) mod named_pipe;
#[cfg(unix)]
mod socket;

/// A connection to another program on this computer: a named pipe on Windows, a Unix domain socket elsewhere.
///
/// No call waits longer than it is told, whatever the other program does. The calls still block, so they MUST NOT be made on the user interface thread
/// (AGENTS.md rule 24).
#[derive(Debug)]
pub struct LocalConnection {
    /// The connection, as the operating system has it.
    connection: SystemConnection,
}

impl LocalConnection {
    /// Connects to the program that listens at `path`. Never waits: a program that has no room for another connection right now is an error.
    ///
    /// # Errors
    ///
    /// Returns an error of the kind [`NotFound`](io::ErrorKind::NotFound) when there is nothing at `path`, and the operating system's error when it cannot
    /// connect.
    pub fn open(path: &Path) -> io::Result<Self> {
        SystemConnection::open(path).map(Self::from_system)
    }

    /// Returns the same connection a second time, so that one thread can read while another one writes.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when it cannot share the connection.
    pub fn try_clone(&self) -> io::Result<Self> {
        self.connection.try_clone().map(Self::from_system)
    }

    /// Reads what has arrived into `buffer`, waits at most for `wait` until there is something, and returns how many bytes that were, or 0 when the other
    /// program has closed the connection.
    ///
    /// # Errors
    ///
    /// Returns an error of the kind [`TimedOut`](io::ErrorKind::TimedOut) when nothing arrived in time, which loses nothing that arrives later, and the operating
    /// system's error when it cannot read.
    pub fn read(&mut self, buffer: &mut [u8], wait: Duration) -> io::Result<usize> {
        self.connection.read(buffer, wait)
    }

    /// Writes all of `bytes`, which takes at most about `wait`.
    ///
    /// # Errors
    ///
    /// Returns an error of the kind [`TimedOut`](io::ErrorKind::TimedOut) when the other program did not take them in time, and the operating system's error when
    /// it cannot write. Some of the bytes may have been written then, so the connection is of no more use.
    pub fn write_all(&mut self, bytes: &[u8], wait: Duration) -> io::Result<()> {
        self.connection.write_all(bytes, wait)
    }

    /// Ends the connection for both sides and for every thread that uses it. What the other side has not read yet is lost. Only the side that listened can do
    /// this on Windows.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when it cannot end the connection.
    pub fn end(&self) -> io::Result<()> {
        self.connection.end()
    }

    /// Returns the number of the process that has connected to the [`LocalListener`](crate::LocalListener) from which this connection comes.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when it does not tell, and an error of the kind [`Unsupported`](io::ErrorKind::Unsupported) on Linux and macOS.
    pub fn client_process_id(&self) -> io::Result<u32> {
        self.connection.client_process_id()
    }

    /// Returns the connection that the operating system has as `connection`.
    pub(crate) const fn from_system(connection: SystemConnection) -> Self {
        Self { connection }
    }

    /// Returns the number of the process that has made the other side of the connection.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when it does not tell.
    #[cfg(windows)]
    pub(crate) fn server_process_id(&self) -> io::Result<u32> {
        self.connection.server_process_id()
    }
}
