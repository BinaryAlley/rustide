//! The [`NoListener`] type.

use std::{io, path::Path, time::Duration};

use crate::local_connection::SystemConnection;

/// The listener of a system on which nothing listens. There is none.
#[derive(Debug)]
pub(crate) enum NoListener {}

impl NoListener {
    /// Does not start to listen.
    ///
    /// # Errors
    ///
    /// Returns an error of the kind [`Unsupported`](io::ErrorKind::Unsupported), always.
    pub(crate) fn start(_path: &Path) -> io::Result<Self> {
        Err(io::ErrorKind::Unsupported.into())
    }

    /// Is never called, because there is no listener.
    pub(crate) const fn accept(&mut self, _wait: Duration) -> io::Result<SystemConnection> {
        match *self {}
    }
}
