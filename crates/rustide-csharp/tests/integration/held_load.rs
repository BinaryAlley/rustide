//! [`HeldLoad`]: keeps the language host from loading the solution until the test lets it, so that "the solution is still loading" depends on no time.

use std::{
    io::{self, Write},
    mem,
    sync::Arc,
};

use parking_lot::Mutex;
use rustide_host_protocol::MessageToHost;
use rustide_workspace::HostConnection;

/// Holds back the requests to load a solution on their way to a language host. Everything else goes through at once and in order, so for the rest of the
/// application the load just takes long. Clones hold back and let go together.
#[derive(Clone, Default)]
pub(crate) struct HeldLoad {
    /// What is held back, and where it goes.
    state: Arc<Mutex<HeldLoadState>>,
}

/// What a [`HeldLoad`] shares with the writers of its hosts.
#[derive(Default)]
struct HeldLoadState {
    /// Where the messages to the newest host go.
    writer: Option<Box<dyn Write + Send>>,
    /// The requests that are held back, each with the end of its line.
    held: Vec<u8>,
    /// Whether requests go through.
    is_released: bool,
}

impl HeldLoad {
    /// Returns `connection` with its requests to load a solution held back.
    pub(crate) fn hold(&self, connection: HostConnection) -> HostConnection {
        self.state.lock().writer = Some(connection.writer);
        let writer = HoldingWriter { state: Arc::clone(&self.state), line: Vec::new() };
        HostConnection { writer: Box::new(writer), ..connection }
    }

    /// Returns whether a request to load a solution is being held back.
    pub(crate) fn is_holding(&self) -> bool {
        !self.state.lock().held.is_empty()
    }

    /// Lets the requests go to the host, also those that come later.
    ///
    /// # Errors
    ///
    /// Returns the error of the write when the host no longer reads.
    pub(crate) fn release(&self) -> io::Result<()> {
        let mut state = self.state.lock();
        state.is_released = true;
        let held = mem::take(&mut state.held);
        state.write(&held)
    }
}

impl HeldLoadState {
    /// Writes `bytes` to the host.
    fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
        let writer = self.writer.as_mut().ok_or_else(|| io::Error::other("no host was started"))?;
        writer.write_all(bytes)?;
        writer.flush()
    }
}

/// Takes the messages to a host, and passes whole lines on.
struct HoldingWriter {
    /// What is shared with the test.
    state: Arc<Mutex<HeldLoadState>>,
    /// The line that has not ended yet.
    line: Vec<u8>,
}

impl Write for HoldingWriter {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        for byte in bytes {
            self.line.push(*byte);
            if *byte == b'\n' {
                let line = mem::take(&mut self.line);
                let is_load = matches!(serde_json::from_slice(&line), Ok(MessageToHost::OpenWorkspaceRequest(_)));
                let mut state = self.state.lock();
                if is_load && !state.is_released {
                    state.held.extend(line);
                } else {
                    state.write(&line)?;
                }
            }
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
