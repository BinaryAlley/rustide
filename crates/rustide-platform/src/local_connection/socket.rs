//! The [`Socket`] type.

use std::{
    io::{self, Read as _, Write as _},
    net::Shutdown,
    os::unix::net::UnixStream,
    path::Path,
    time::{Duration, Instant},
};

use rustix::{
    io::{FdFlags, fcntl_setfd, ioctl_fionbio},
    net::{AddressFamily, SocketAddrUnix, SocketType, connect, socket},
};

/// The shortest time that a call waits. The operating system takes no time at all as waiting without end.
const SHORTEST_WAIT: Duration = Duration::from_millis(1);

/// The client's side of a Unix domain socket.
#[derive(Debug)]
pub(crate) struct Socket {
    /// The socket.
    stream: UnixStream,
}

impl Socket {
    /// Connects to the socket at `path`.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when it cannot connect.
    pub(crate) fn open(path: &Path) -> io::Result<Self> {
        let address = SocketAddrUnix::new(path)?;
        let socket = socket(AddressFamily::UNIX, SocketType::STREAM, None)?;
        fcntl_setfd(&socket, FdFlags::CLOEXEC)?;
        // A program that takes no connections would let an ordinary call wait without end once its queue is full.
        ioctl_fionbio(&socket, true)?;
        connect(&socket, &address)?;
        ioctl_fionbio(&socket, false)?;
        Ok(Self { stream: UnixStream::from(socket) })
    }

    /// Returns the same socket a second time.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when it cannot share the socket.
    pub(crate) fn try_clone(&self) -> io::Result<Self> {
        self.stream.try_clone().map(|stream| Self { stream })
    }

    /// Ends the connection for both sides.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when it cannot end the connection.
    pub(crate) fn end(&self) -> io::Result<()> {
        self.stream.shutdown(Shutdown::Both)
    }

    /// Does not tell who has connected, because nothing listens on these systems.
    ///
    /// # Errors
    ///
    /// Returns an error of the kind [`Unsupported`](io::ErrorKind::Unsupported), always.
    #[expect(clippy::unused_self, reason = "the connection of Windows needs it, and both have the same functions")]
    pub(crate) fn client_process_id(&self) -> io::Result<u32> {
        Err(io::ErrorKind::Unsupported.into())
    }

    /// Reads what has arrived into `buffer`, as [`LocalConnection::read`](crate::LocalConnection::read) describes.
    ///
    /// # Errors
    ///
    /// Returns an error of the kind [`TimedOut`](io::ErrorKind::TimedOut) when nothing arrived in time, and the operating system's error when it cannot read.
    pub(crate) fn read(&mut self, buffer: &mut [u8], wait: Duration) -> io::Result<usize> {
        self.stream.set_read_timeout(Some(wait.max(SHORTEST_WAIT)))?;
        match self.stream.read(buffer) {
            Err(error) if error.kind() == io::ErrorKind::ConnectionReset => Ok(0),
            other => other.map_err(or_timed_out),
        }
    }

    /// Writes all of `bytes`, as [`LocalConnection::write_all`](crate::LocalConnection::write_all) describes.
    ///
    /// # Errors
    ///
    /// Returns an error of the kind [`TimedOut`](io::ErrorKind::TimedOut) when the bytes were not taken in time, and the operating system's error when it cannot
    /// write.
    pub(crate) fn write_all(&mut self, bytes: &[u8], wait: Duration) -> io::Result<()> {
        let begin = Instant::now();
        let mut rest = bytes;
        while !rest.is_empty() {
            self.stream.set_write_timeout(Some(wait.saturating_sub(begin.elapsed()).max(SHORTEST_WAIT)))?;
            let count = self.stream.write(rest).map_err(or_timed_out)?;
            rest = rest.get(count..).filter(|_| count > 0).ok_or(io::ErrorKind::WriteZero)?;
            if begin.elapsed() > wait && !rest.is_empty() {
                return Err(io::ErrorKind::TimedOut.into());
            }
        }
        Ok(())
    }
}

/// Returns `error`, or one of the kind [`TimedOut`](io::ErrorKind::TimedOut) when it says that a call was given up: systems name that in different ways, and a
/// signal can cut a call short.
fn or_timed_out(error: io::Error) -> io::Error {
    match error.kind() {
        io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted => io::ErrorKind::TimedOut.into(),
        _ => error,
    }
}
