//! The [`FakeConsoleWindows`] and [`FakeConsoleWindow`] types.

use std::{collections::BTreeMap, sync::Arc};

use async_channel::{Receiver, Sender};
use parking_lot::Mutex;

use crate::{ConsoleEvent, ConsoleScreen, ConsoleWindow, MessageToConsoleHost};

/// The variable that every program gets whose window a [`FakeConsoleWindows`] opened.
const VARIABLE: &str = "FAKE_CONSOLE_WINDOW";

/// Takes the place of what opens console windows, so that no test opens one. Each window that was asked for arrives as a [`FakeConsoleWindow`].
#[derive(Debug, Clone)]
pub struct FakeConsoleWindows {
    /// The titles of the windows that were asked for, in order.
    asked: Arc<Mutex<Vec<String>>>,
    /// Why the next windows cannot be opened, if they cannot.
    failure: Arc<Mutex<Option<String>>>,
    /// Where the opened windows are delivered to the test.
    opened: (Sender<FakeConsoleWindow>, Receiver<FakeConsoleWindow>),
    /// What an opening window waits for while the windows are held.
    held: Arc<Mutex<Option<Receiver<()>>>>,
}

impl Default for FakeConsoleWindows {
    fn default() -> Self {
        Self { asked: Arc::default(), failure: Arc::default(), opened: async_channel::unbounded(), held: Arc::default() }
    }
}

impl FakeConsoleWindows {
    /// Returns what opens the windows, for the options of the feature that starts programs.
    pub fn opener(&self) -> impl Fn(&str) -> Result<ConsoleWindow, String> + Clone + Send + Sync + use<> + 'static {
        let windows = self.clone();
        move |title| windows.open(title)
    }

    /// Lets every window fail from now on, for `reason`.
    pub fn fail(&self, reason: &str) {
        *self.failure.lock() = Some(reason.to_owned());
    }

    /// Lets every window that is asked for from now on wait until the returned sender is dropped.
    pub fn hold(&self) -> Sender<()> {
        let (sender, receiver) = async_channel::bounded(1);
        *self.held.lock() = Some(receiver);
        sender
    }

    /// Returns the titles of the windows that were asked for so far, in order.
    pub fn asked(&self) -> Vec<String> {
        self.asked.lock().clone()
    }

    /// Returns the window that was opened longest ago and not returned yet, without waiting for one.
    pub fn next_window(&self) -> Option<FakeConsoleWindow> {
        self.opened.1.try_recv().ok()
    }

    /// Opens a window called `title`, or fails, as the test has said.
    fn open(&self, title: &str) -> Result<ConsoleWindow, String> {
        self.asked.lock().push(title.to_owned());
        let held = self.held.lock().clone();
        if held.is_some_and(|receiver| receiver.recv_blocking().is_ok()) {
            return Err("the test sent something instead of letting go".to_owned());
        }
        if let Some(reason) = self.failure.lock().clone() {
            return Err(reason);
        }
        let (event_sender, events) = async_channel::unbounded();
        let (messages, message_receiver) = async_channel::unbounded();
        let environment = BTreeMap::from([(VARIABLE.to_owned(), title.to_owned())]);
        let window = FakeConsoleWindow { environment: environment.clone(), events: event_sender, messages: message_receiver };
        self.opened.0.send_blocking(window).map_err(|error| error.to_string())?;
        Ok(ConsoleWindow { events, messages, environment })
    }
}

/// One console window that is none: the test plays its host and the startup hook of its program. Dropping it is the end of the host.
#[derive(Debug)]
pub struct FakeConsoleWindow {
    /// The variables that its program has to get.
    environment: BTreeMap<String, String>,
    /// Where the test tells what happens.
    events: Sender<ConsoleEvent>,
    /// What the host was told.
    messages: Receiver<MessageToConsoleHost>,
}

impl FakeConsoleWindow {
    /// Returns the variables that its program has to get.
    pub const fn environment(&self) -> &BTreeMap<String, String> {
        &self.environment
    }

    /// Tells `event`. Returns whether somebody still follows the window.
    pub fn tell(&self, event: ConsoleEvent) -> bool {
        self.events.try_send(event).is_ok()
    }

    /// Lets the window show `lines`. Returns whether somebody still follows the window.
    pub fn show(&self, lines: &[&str]) -> bool {
        self.tell(ConsoleEvent::ScreenChanged(ConsoleScreen::from_lines(lines.iter().copied().map(str::to_owned).collect())))
    }

    /// Returns what the host was told and the test has not taken yet.
    pub fn take_messages(&self) -> Vec<MessageToConsoleHost> {
        let mut taken = Vec::new();
        while let Ok(message) = self.messages.try_recv() {
            taken.push(message);
        }
        taken
    }

    /// Returns whether Rustide has let go of the window, so that it closes.
    pub fn is_let_go(&self) -> bool {
        self.messages.is_closed()
    }
}
