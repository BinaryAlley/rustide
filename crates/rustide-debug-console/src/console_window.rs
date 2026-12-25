//! The [`ConsoleWindow`] type.

use std::collections::BTreeMap;

use async_channel::{Receiver, Sender};

use crate::{ConsoleEvent, MessageToConsoleHost};

/// The open console window of one debugged program, as whoever runs the session has it.
///
/// Its contract: the window is there as long as `messages` is not dropped, and closes at once when it is, also when it waits for Enter (DEBUGRUN-143). When
/// `events` ends, the host is gone. However much the program writes, at most two screens wait in `events`, and the last is the newest (DEBUGRUN-148).
#[derive(Debug)]
pub struct ConsoleWindow {
    /// What the host and the startup hook tell.
    pub events: Receiver<ConsoleEvent>,
    /// What the host is told. Sending never waits.
    pub messages: Sender<MessageToConsoleHost>,
    /// The variables that the program gets so that its hook finds the window (DEBUGRUN-144).
    pub environment: BTreeMap<String, String>,
}
