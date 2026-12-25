//! The [`ConsoleLink`] type.

use std::{
    io,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use async_channel::{Receiver, Sender};
use parking_lot::Mutex;
use rustide_platform::LocalConnection;

use crate::{CONSOLE_PROTOCOL_VERSION, ConsoleConversation, ConsoleError, ConsoleEvent, ConsoleGate, ConsoleScreen, HookStep, MessageToConsoleHost};

/// How long a connection may take until it has greeted, and the startup hook until it has said everything (DEBUGRUN-146).
const GREETING_LIMIT: Duration = Duration::from_secs(10);

/// How long a thread reads before it looks whether the window is still there.
const READING_TURN: Duration = Duration::from_millis(500);

/// How long a thread reads before it looks whether a screen that waits can go on.
const SCREEN_TURN: Duration = Duration::from_millis(50);

/// How long the host may take to take one message.
const WRITING_LIMIT: Duration = Duration::from_secs(5);

/// How many bytes are read at once.
const PIECE_LENGTH: usize = 65_536;

/// All connections of one window: what they share, and the threads that follow them.
///
/// The connection of the host has two threads, one that reads and one that writes. The window is over when the host is gone or nobody holds it any more, and
/// then all of them end.
#[derive(Debug)]
pub(crate) struct ConsoleLink {
    /// Who may still connect.
    gate: ConsoleGate,
    /// The number of the process that Rustide started as the host.
    host_process_id: u32,
    /// The title that the window has at first.
    title: String,
    /// Where the events go, until the window is over.
    events: Mutex<Option<Sender<ConsoleEvent>>>,
    /// What the host is to be told.
    messages: Receiver<MessageToConsoleHost>,
    /// Whether the host has greeted and was welcomed.
    is_open: AtomicBool,
}

impl ConsoleLink {
    /// Creates the link of a window to which nobody has connected yet.
    pub(crate) const fn new(
        gate: ConsoleGate,
        host_process_id: u32,
        title: String,
        events: Sender<ConsoleEvent>,
        messages: Receiver<MessageToConsoleHost>,
    ) -> Self {
        Self { gate, host_process_id, title, events: Mutex::new(Some(events)), messages, is_open: AtomicBool::new(false) }
    }

    /// Returns whether the host has greeted and was welcomed.
    pub(crate) fn is_open(&self) -> bool {
        self.is_open.load(Ordering::Acquire)
    }

    /// Returns whether the window is over.
    pub(crate) fn has_ended(&self) -> bool {
        self.events.lock().is_none()
    }

    /// Returns whether the startup hook can still come.
    pub(crate) fn expects_hook(&self) -> bool {
        !self.has_ended() && self.gate.expects_hook()
    }

    /// Ends the window: nobody is let in, told anything or listened to any more.
    pub(crate) fn end(&self) {
        self.gate.close_to_hook();
        self.messages.close();
        *self.events.lock() = None;
    }

    /// Follows `connection`, which was just made, on a thread of its own.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when it gives no thread.
    pub(crate) fn follow(self: &Arc<Self>, connection: LocalConnection) -> io::Result<()> {
        let link = Arc::clone(self);
        thread::Builder::new().name("console connection".to_owned()).spawn(move || link.listen_to(connection)).map(drop)
    }

    /// Reads from `connection` until it ends, breaks a rule or is not wanted any more.
    fn listen_to(self: &Arc<Self>, mut connection: LocalConnection) {
        let is_host = connection.client_process_id().ok() == Some(self.host_process_id);
        let conversation = if is_host { self.gate.connect() } else { self.gate.connect_other_process() };
        let mut listening = Listening { conversation, speaker: None, has_told: false, waiting_screen: None };
        let result = self.read_all(&mut connection, &mut listening);
        if let Err(error) = &result {
            tracing::debug!(%error, "a connection of a console window was closed");
        }
        match listening.speaker {
            Some(ConsoleEvent::HostGreeted) => {
                if let Some(screen) = listening.waiting_screen {
                    self.tell(ConsoleEvent::ScreenChanged(screen));
                }
                self.end();
            }
            Some(_) if !listening.has_told => self.tell(ConsoleEvent::ProgramNotMoved { step: HookStep::Other, system_error: None }),
            Some(_) | None => {}
        }
    }

    /// Does the reading of [`Self::listen_to`], and returns why it stopped when the other side did something wrong.
    fn read_all(self: &Arc<Self>, connection: &mut LocalConnection, listening: &mut Listening) -> Result<(), ConsoleError> {
        let begin = Instant::now();
        let mut piece = vec![0; PIECE_LENGTH];
        loop {
            let is_host = listening.speaker == Some(ConsoleEvent::HostGreeted);
            let rest = GREETING_LIMIT.saturating_sub(begin.elapsed());
            if self.has_ended() || (!is_host && rest.is_zero()) {
                return Ok(());
            }
            let turn = if listening.waiting_screen.is_some() { SCREEN_TURN } else { READING_TURN };
            match connection.read(&mut piece, if is_host { turn } else { turn.min(rest) }) {
                Ok(0) => return Ok(()),
                Ok(count) => {
                    for event in listening.conversation.receive(piece.get(..count).unwrap_or_default())? {
                        self.take(event, connection, listening)?;
                    }
                }
                Err(error) if error.kind() == io::ErrorKind::TimedOut => {}
                Err(error) => return Err(ConsoleError::ConnectionFailed { reason: error.to_string() }),
            }
            self.pass_on_screen(&mut listening.waiting_screen);
        }
    }

    /// Takes `event`, which came through `connection`.
    fn take(self: &Arc<Self>, event: ConsoleEvent, connection: &mut LocalConnection, listening: &mut Listening) -> Result<(), ConsoleError> {
        match event {
            ConsoleEvent::ScreenChanged(screen) => {
                listening.waiting_screen = Some(screen);
                return Ok(());
            }
            ConsoleEvent::HostGreeted => {
                listening.speaker = Some(ConsoleEvent::HostGreeted);
                self.welcome(connection).map_err(|error| ConsoleError::ConnectionFailed { reason: error.to_string() })?;
            }
            ConsoleEvent::HookGreeted => listening.speaker = Some(ConsoleEvent::HookGreeted),
            ConsoleEvent::ProgramMoved | ConsoleEvent::ProgramNotMoved { .. } => listening.has_told = true,
        }
        self.tell(event);
        Ok(())
    }

    /// Answers the greeting of the host at `connection`, and starts the thread that tells it the rest.
    fn welcome(self: &Arc<Self>, connection: &mut LocalConnection) -> io::Result<()> {
        write_message(connection, &MessageToConsoleHost::Welcome { version: CONSOLE_PROTOCOL_VERSION, title: self.title.clone() })?;
        let writing = connection.try_clone()?;
        let link = Arc::clone(self);
        thread::Builder::new().name("console messages".to_owned()).spawn(move || link.tell_host(writing))?;
        self.is_open.store(true, Ordering::Release);
        Ok(())
    }

    /// Tells the host at `connection` everything that it is to be told, until nobody holds the window any more or the host is gone. Then the connection ends,
    /// on which the host closes its window.
    fn tell_host(&self, mut connection: LocalConnection) {
        while let Ok(message) = self.messages.recv_blocking() {
            if matches!(message, MessageToConsoleHost::Ended { .. }) {
                self.gate.close_to_hook();
            }
            if let Err(error) = write_message(&mut connection, &message) {
                tracing::debug!(%error, "the console host takes no messages any more");
                break;
            }
        }
        if let Err(error) = connection.end() {
            tracing::debug!(%error, "the connection of a console host had ended already");
        }
        self.end();
    }

    /// Passes `event` on to whoever holds the window.
    fn tell(&self, event: ConsoleEvent) {
        let is_told = self.events.lock().as_ref().is_some_and(|events| events.try_send(event).is_ok());
        if !is_told {
            tracing::trace!("nobody listens to a console window any more");
        }
    }

    /// Passes `waiting` on when nothing else waits, so that at most one screen waits besides it (DEBUGRUN-148).
    fn pass_on_screen(&self, waiting: &mut Option<ConsoleScreen>) {
        let has_room = self.events.lock().as_ref().is_some_and(Sender::is_empty);
        if has_room && let Some(screen) = waiting.take() {
            self.tell(ConsoleEvent::ScreenChanged(screen));
        }
    }
}

/// What a thread knows of the connection that it reads from.
struct Listening {
    /// What was said so far.
    conversation: ConsoleConversation,
    /// The greeting of the other side, once it was let in.
    speaker: Option<ConsoleEvent>,
    /// Whether the startup hook has said what became of the program.
    has_told: bool,
    /// The newest screen, while an older one was not looked at yet.
    waiting_screen: Option<ConsoleScreen>,
}

/// Writes `message` to `connection` as one line.
fn write_message(connection: &mut LocalConnection, message: &MessageToConsoleHost) -> io::Result<()> {
    let mut line = serde_json::to_vec(message)?;
    line.push(b'\n');
    connection.write_all(&line, WRITING_LIMIT)
}
