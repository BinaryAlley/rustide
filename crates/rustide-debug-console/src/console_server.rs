//! The [`ConsoleServer`] type.

use std::{
    path::{Path, PathBuf},
    time::Duration,
};

use crate::{ConsoleError, ConsoleSecret, ConsoleWindow};

/// The named pipe at which the console host and the startup hook of one window reach Rustide (DEBUGRUN-146).
#[derive(Debug)]
pub struct ConsoleServer {
    /// Where it listens.
    path: PathBuf,
    /// What the host shows.
    host_secret: ConsoleSecret,
    /// What the startup hook shows.
    hook_secret: ConsoleSecret,
}

impl ConsoleServer {
    /// Starts to listen under a new random name, with two new secrets. The host may connect and greet from now on, also before [`Self::serve`] is called.
    ///
    /// # Errors
    ///
    /// Returns [`ConsoleError::Unsupported`] where no console window can be opened, and [`ConsoleError::ConnectionFailed`] when there is no such pipe.
    pub const fn start() -> Result<Self, ConsoleError> {
        Err(ConsoleError::Unsupported)
    }

    /// Returns where it listens.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Returns what the host has to show.
    pub const fn host_secret(&self) -> &ConsoleSecret {
        &self.host_secret
    }

    /// Returns what the startup hook has to show.
    pub const fn hook_secret(&self) -> &ConsoleSecret {
        &self.hook_secret
    }

    /// Waits until the host, which is the process `host_process_id`, has greeted, answers it with `title`, and returns the window, whose `environment` is still
    /// empty. From then on it follows the connections on threads of its own. This waits, so it is not called on the user interface thread.
    ///
    /// # Errors
    ///
    /// Returns [`ConsoleError::NoGreeting`] when the host has not greeted within `limit`. Nobody can connect any more then.
    pub fn serve(self, host_process_id: u32, title: &str, limit: Duration) -> Result<ConsoleWindow, ConsoleError> {
        let _: (u32, &str, Duration) = (host_process_id, title, limit);
        drop(self);
        Err(ConsoleError::Unsupported)
    }
}
