//! The [`LocalListener`] type.

use std::{
    io,
    path::{Path, PathBuf},
    time::Duration,
};

use crate::LocalConnection;
#[cfg(windows)]
use crate::local_listener::named_pipe_listener::NamedPipeListener as SystemListener;
#[cfg(unix)]
use crate::local_listener::no_listener::NoListener as SystemListener;

#[cfg(windows)]
mod named_pipe_listener;
#[cfg(unix)]
mod no_listener;

/// Something that other programs on this computer connect to with a [`LocalConnection`]: a named pipe on Windows. Nothing listens on Linux and macOS so far.
///
/// Only the user has rights to it, and no other computer can reach it. Whoever connects while nobody accepts waits, one at a time.
#[derive(Debug)]
pub struct LocalListener {
    /// Where it listens.
    path: PathBuf,
    /// The listener, as the operating system has it.
    listener: SystemListener,
}

impl LocalListener {
    /// Starts to listen under `name`, which nobody may be listening under yet.
    ///
    /// # Errors
    ///
    /// Returns an error of the kind [`Unsupported`](io::ErrorKind::Unsupported) on Linux and macOS, and the operating system's error when it cannot listen, also
    /// when the name is taken.
    pub fn start(name: &str) -> io::Result<Self> {
        let path = PathBuf::from(format!(r"\\.\pipe\{name}"));
        Ok(Self { listener: SystemListener::start(&path)?, path })
    }

    /// Returns where it listens.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Waits at most for `wait` until a program has connected, and returns the connection to it. This blocks, so it belongs on a background thread.
    ///
    /// # Errors
    ///
    /// Returns an error of the kind [`TimedOut`](io::ErrorKind::TimedOut) when nobody connected in time, and the operating system's error when it cannot listen
    /// any more.
    pub fn accept(&mut self, wait: Duration) -> io::Result<LocalConnection> {
        self.listener.accept(wait).map(LocalConnection::from_system)
    }
}
