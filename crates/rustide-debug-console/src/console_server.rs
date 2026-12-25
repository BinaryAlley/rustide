//! The [`ConsoleServer`] type.

use std::{
    collections::BTreeMap,
    io,
    path::Path,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

use rustide_platform::LocalListener;

use crate::{ConsoleError, ConsoleGate, ConsoleSecret, ConsoleWindow, console_link::ConsoleLink};

/// How long the server waits for the next connection before it looks whether the host has greeted.
const OPENING_TURN: Duration = Duration::from_millis(20);

/// How long the server waits for the startup hook before it looks whether the window is still there.
const HOOK_TURN: Duration = Duration::from_millis(100);

/// The named pipe at which the console host and the startup hook of one window reach Rustide (DEBUGRUN-146).
#[derive(Debug)]
pub struct ConsoleServer {
    /// What listens.
    listener: LocalListener,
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
    pub fn start() -> Result<Self, ConsoleError> {
        let name = format!("rustide-console-{}", ConsoleSecret::random()?.expose());
        let listener = LocalListener::start(&name).map_err(|error| failure_of(&error))?;
        Ok(Self { listener, host_secret: ConsoleSecret::random()?, hook_secret: ConsoleSecret::random()? })
    }

    /// Returns where it listens.
    pub fn path(&self) -> &Path {
        self.listener.path()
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
        let Self { mut listener, host_secret, hook_secret } = self;
        let (event_sender, events) = async_channel::unbounded();
        let (messages, message_receiver) = async_channel::unbounded();
        let gate = ConsoleGate::new(host_secret, hook_secret);
        let link = Arc::new(ConsoleLink::new(gate, host_process_id, title.to_owned(), event_sender, message_receiver));
        let begin = Instant::now();
        while !link.is_open() {
            let rest = limit.saturating_sub(begin.elapsed());
            if rest.is_zero() || link.has_ended() {
                link.end();
                return Err(ConsoleError::NoGreeting);
            }
            accept_one(&mut listener, &link, rest.min(OPENING_TURN)).inspect_err(|_| link.end())?;
        }
        let hook_link = Arc::clone(&link);
        let is_started = thread::Builder::new().name("console hook listener".to_owned()).spawn(move || listen_for_hook(listener, &hook_link));
        is_started.map_err(|error| failure_of(&error)).inspect_err(|_| link.end())?;
        Ok(ConsoleWindow { events, messages, environment: BTreeMap::new() })
    }
}

/// Takes connections until the startup hook has greeted or cannot come any more. Then the pipe is gone.
fn listen_for_hook(mut listener: LocalListener, link: &Arc<ConsoleLink>) {
    while link.expects_hook() {
        if let Err(error) = accept_one(&mut listener, link, HOOK_TURN) {
            tracing::warn!(%error, "nobody can connect for a console window any more");
            return;
        }
    }
}

/// Waits at most for `wait` for one connection, and lets `link` follow it.
fn accept_one(listener: &mut LocalListener, link: &Arc<ConsoleLink>, wait: Duration) -> Result<(), ConsoleError> {
    match listener.accept(wait) {
        Ok(connection) => link.follow(connection).map_err(|error| failure_of(&error)),
        Err(error) if error.kind() == io::ErrorKind::TimedOut => Ok(()),
        Err(error) => Err(failure_of(&error)),
    }
}

/// Returns `error` of the operating system as one of this crate.
fn failure_of(error: &io::Error) -> ConsoleError {
    if error.kind() == io::ErrorKind::Unsupported { ConsoleError::Unsupported } else { ConsoleError::ConnectionFailed { reason: error.to_string() } }
}
