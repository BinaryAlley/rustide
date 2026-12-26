//! The [`ProjectHost`] type.

use std::{
    io::{self, BufRead, Write},
    sync::Arc,
    thread,
};

use async_channel::{Receiver, Sender};
use gpui::BackgroundExecutor;
use parking_lot::Mutex;
use rustide_host_protocol::{CancelRequestNotification, MessageFromHost, MessageToHost, RequestId};
use rustide_platform::ProcessTree;
use rustide_workspace::{HostConnection, HostMessageError, read_host_message, read_host_ready, write_host_message};

use crate::{
    project_creation_options::{ProjectCreationOptions, ProjectHostConnector},
    stop_signal::{First, first_of},
};

/// How much of what a host says waits to be taken, before the host has to wait itself.
const NEWS_LIMIT: usize = 64;

/// The number of the one request that each host gets.
pub(crate) const REQUEST: RequestId = RequestId::new(1);

/// A language host that was started for projects, for one request (NEWPROJ-080). A thread of its own listens to it and one writes to it, so nobody waits for
/// the host but whoever wants its answer. When this is dropped, the host is ended by force.
#[derive(Debug)]
pub(crate) struct ProjectHost {
    /// What the host says, in its order. It ends when the host has.
    news: Receiver<HostNews>,
    /// The way to the host.
    link: Arc<Mutex<HostLink>>,
    /// How long the host gets to end by itself.
    options: ProjectCreationOptions,
}

/// Something that a host says.
#[derive(Debug)]
enum HostNews {
    /// It can be asked.
    Ready,
    /// A message.
    Message(Box<MessageFromHost>),
    /// It cannot be started or understood, or has ended, for this reason. Nothing follows.
    Broken(String),
}

/// The way to a host. Its lock is only held for a few steps.
#[derive(Debug, Default)]
struct HostLink {
    /// The process, once it was started and if it is one.
    process: Option<Arc<ProcessTree>>,
    /// Takes messages for the host. Without it, the host finds the end of its input.
    outgoing: Option<Sender<MessageToHost>>,
    /// Whether the host was ended by force, or must be as soon as it is started.
    is_ended_by_force: bool,
    /// Whether nobody wants to ask it anything any more.
    is_input_closed: bool,
}

impl ProjectHost {
    /// Starts a host as `options` say.
    pub(crate) fn start(options: &ProjectCreationOptions) -> Self {
        let (sender, news) = async_channel::bounded(NEWS_LIMIT);
        let link: Arc<Mutex<HostLink>> = Arc::default();
        let (connect, listened, refused) = (Arc::clone(&options.connect), Arc::clone(&link), sender.clone());
        let started = thread::Builder::new().name("project host".to_owned()).spawn(move || listen(&connect, &listened, &sender));
        if let Err(error) = started {
            tell(&refused, HostNews::Broken(format!("The language host could not be started: {error}")));
        }
        Self { news, link, options: options.clone() }
    }

    /// Waits until the host can be asked.
    ///
    /// # Errors
    ///
    /// Returns why it never can.
    pub(crate) async fn ready(&self) -> Result<(), String> {
        match self.news.recv().await {
            Ok(HostNews::Ready) => Ok(()),
            Ok(HostNews::Broken(reason)) => Err(reason),
            Ok(HostNews::Message(_)) | Err(_) => Err(ended_text()),
        }
    }

    /// Sends `message` to the host. It never waits.
    pub(crate) fn send(&self, message: MessageToHost) {
        self.link.lock().send(message);
    }

    /// Asks the host to stop working on [`REQUEST`].
    pub(crate) fn cancel(&self) {
        self.send(MessageToHost::CancelRequestNotification(CancelRequestNotification { request_id: REQUEST }));
    }

    /// Waits for the next message of the host.
    ///
    /// # Errors
    ///
    /// Returns why there is none.
    pub(crate) async fn next(&self) -> Result<MessageFromHost, String> {
        match self.news.recv().await {
            Ok(HostNews::Message(message)) => Ok(*message),
            Ok(HostNews::Broken(reason)) => Err(reason),
            Ok(HostNews::Ready) | Err(_) => Err(ended_text()),
        }
    }

    /// Closes the input of the host, after which it ends by itself, waits for that as long as the options say, and ends it by force then (NEWPROJ-095). What it
    /// still says goes to `take`. Returns whether the host is known to have ended.
    pub(crate) async fn end(self, executor: BackgroundExecutor, mut take: impl FnMut(MessageFromHost)) -> bool {
        self.link.lock().close_input();
        let mut limit = std::pin::pin!(executor.timer(self.options.end_limit));
        loop {
            match first_of(self.news.recv(), limit.as_mut()).await {
                First::First(Ok(HostNews::Message(message))) => take(*message),
                First::First(Ok(HostNews::Ready | HostNews::Broken(_))) => {}
                First::First(Err(_)) => return true,
                First::Second(()) => break,
            }
        }
        // Without a process there is nothing that could be waited for, and one that starts from now on is ended before it was asked anything.
        let Some(process) = self.link.lock().take_by_force() else { return true };
        if let Err(error) = process.end_by_force() {
            tracing::warn!(%error, "a language host for projects could not be ended and may run on");
            return false;
        }
        while let Ok(news) = self.news.recv().await {
            if let HostNews::Message(message) = news {
                take(*message);
            }
        }
        true
    }
}

impl Drop for ProjectHost {
    fn drop(&mut self) {
        let process = self.link.lock().take_by_force();
        if let Some(Err(error)) = process.map(|ending| ending.end_by_force()) {
            tracing::debug!(%error, "a language host for projects could not be ended, or had ended already");
        }
    }
}

impl HostLink {
    /// Gives `message` to the thread that writes to the host, if there is one.
    fn send(&self, message: MessageToHost) {
        if self.outgoing.as_ref().is_none_or(|outgoing| outgoing.try_send(message).is_err()) {
            tracing::debug!("a message to a language host for projects was dropped, because the host is ending");
        }
    }

    /// Lets the host find the end of its input, once it has what was sent to it.
    fn close_input(&mut self) {
        self.outgoing = None;
        self.is_input_closed = true;
    }

    /// Says that the host is ended by force, and returns its process, if it has one by now.
    fn take_by_force(&mut self) -> Option<Arc<ProcessTree>> {
        self.close_input();
        self.is_ended_by_force = true;
        self.process.clone()
    }
}

/// Starts a host with `connect`, keeps the way to it in `link`, and gives what it says to `news`, until it has ended and is gone.
fn listen(connect: &ProjectHostConnector, link: &Mutex<HostLink>, news: &Sender<HostNews>) {
    let HostConnection { mut reader, writer, process } = match connect() {
        Ok(connection) => connection,
        Err(error) => {
            tell(news, HostNews::Broken(format!("The language host could not be started: {error}")));
            return;
        }
    };
    let process = process.map(Arc::new);
    if let Err(error) = link_to(link, writer, process.clone()) {
        tell(news, HostNews::Broken(format!("The language host could not be started: {error}")));
    } else if let Err(error) = converse(&mut *reader, news) {
        let is_gone = matches!(error, HostMessageError::Exited);
        tell(news, HostNews::Broken(if is_gone { ended_text() } else { format!("The language host could not be understood: {error}") }));
        if !is_gone && let Err(unread) = io::copy(&mut reader, &mut io::sink()) {
            // It is read to its end all the same, so that it does not wait for a reader and ends.
            tracing::debug!(error = %unread, "the rest of what a language host for projects said could not be read");
        }
    }
    if let Some(Err(error)) = process.map(|ending| ending.wait()) {
        tracing::warn!(%error, "it is not known whether a language host for projects has ended");
    }
}

/// Keeps the way to a host that was just started, which `writer` writes to. When it was ended by force before it was there, that happens now.
///
/// # Errors
///
/// Returns the operating system's error when there can be no thread to write to the host.
fn link_to(link: &Mutex<HostLink>, writer: Box<dyn Write + Send>, process: Option<Arc<ProcessTree>>) -> io::Result<()> {
    let (outgoing, messages) = async_channel::unbounded();
    let is_ended = {
        let mut linked = link.lock();
        linked.process.clone_from(&process);
        linked.outgoing = (!linked.is_input_closed).then_some(outgoing);
        linked.is_ended_by_force
    };
    if let Some(Err(error)) = process.filter(|_| is_ended).map(|ending| ending.end_by_force()) {
        tracing::warn!(%error, "a language host for projects could not be ended and may run on");
    }
    thread::Builder::new().name("project host input".to_owned()).spawn(move || write_messages(writer, &messages)).map(drop)
}

/// Gives what the host says through `reader` to `news`, until it says nothing more.
///
/// # Errors
///
/// Returns why nothing more comes.
fn converse(reader: &mut dyn BufRead, news: &Sender<HostNews>) -> Result<(), HostMessageError> {
    read_host_ready(reader)?;
    tell(news, HostNews::Ready);
    loop {
        let message = read_host_message(reader)?;
        tell(news, HostNews::Message(Box::new(message)));
    }
}

/// Gives `told` to whoever listens. This waits while they have a lot to take, and does nothing when nobody listens any more.
fn tell(news: &Sender<HostNews>, told: HostNews) {
    if news.send_blocking(told).is_err() {
        tracing::debug!("nobody listens to a language host for projects any more");
    }
}

/// Writes each of `messages` to `writer`, until there can be no more or the host no longer reads.
fn write_messages(mut writer: Box<dyn Write + Send>, messages: &Receiver<MessageToHost>) {
    while let Ok(message) = messages.recv_blocking() {
        if let Err(error) = write_host_message(&mut *writer, &message) {
            tracing::debug!(%error, "a language host for projects no longer reads");
            return;
        }
    }
}

/// Returns the sentence about a host that ended before it was done.
fn ended_text() -> String {
    "The language host ended before it had answered.".to_owned()
}
