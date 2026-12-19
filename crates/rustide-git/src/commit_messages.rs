//! The [`CommitMessages`] type.

use std::{
    collections::{BTreeSet, HashMap},
    path::{Path, PathBuf},
};

use async_channel::{Receiver, Sender};
use gpui::{BackgroundExecutor, Task};

use crate::commit_message_files::CommitMessageFiles;

/// The text of the message box, one for each repository (GITCHANGES-031), in memory and, where there is a folder for them, in files.
///
/// One task on the background executor does everything with the files, in the order it is told to, so a later write never ends before an earlier one. It needs
/// nothing from the UI thread, which is busy waiting for it while Rustide exits.
#[derive(Debug)]
pub(crate) struct CommitMessages {
    /// The messages, by the top folder of their repository.
    messages: HashMap<PathBuf, UnfinishedMessage>,
    /// The top folder of the repository whose message is shown.
    current: Option<PathBuf>,
    /// The repositories whose messages have changed since they were last written.
    unwritten: BTreeSet<PathBuf>,
    /// What reads and writes the files. It comes before `orders`, so that it is dropped first: closing the channel wakes a task that waits for it while the
    /// channel is locked, and a task that cannot run any more is dropped right there, which needs the lock too.
    _file_task: Option<Task<()>>,
    /// Where reads and writes are ordered.
    orders: Option<Sender<FileOrder>>,
}

/// The message of one repository.
#[derive(Debug, Default)]
struct UnfinishedMessage {
    /// The text.
    text: String,
    /// The message that Git had prepared when the repository was read last, so that it fills the box only once (GITCONFLICT-025).
    prepared: Option<String>,
    /// Whether the text that was kept is still being read.
    is_loading: bool,
}

/// Something to do with the files.
#[derive(Debug)]
enum FileOrder {
    /// Read the message of a repository.
    Read {
        /// The top folder of the repository.
        top_folder: PathBuf,
        /// Where the text goes.
        text: Sender<String>,
    },
    /// Write the message of a repository.
    Write {
        /// The top folder of the repository.
        top_folder: PathBuf,
        /// The text.
        text: String,
        /// Closes when it is done.
        finished: Sender<()>,
    },
}

impl CommitMessages {
    /// Creates the messages, which are kept in `folder`, if there is one, by a task on `executor`.
    pub(crate) fn new(folder: Option<PathBuf>, executor: &BackgroundExecutor) -> Self {
        let (file_task, orders) = folder.map_or((None, None), |folder| {
            let (orders, received_orders) = async_channel::unbounded();
            (Some(executor.spawn(serve_files(CommitMessageFiles::new(folder), received_orders))), Some(orders))
        });
        Self { messages: HashMap::new(), current: None, unwritten: BTreeSet::new(), _file_task: file_task, orders }
    }

    /// Returns the text that is shown.
    pub(crate) fn text(&self) -> &str {
        self.current.as_ref().and_then(|top_folder| self.messages.get(top_folder)).map_or("", |message| &message.text)
    }

    /// Returns whether the message of the repository with the top folder `top_folder` is shown.
    pub(crate) fn is_shown(&self, top_folder: &Path) -> bool {
        self.current.as_deref() == Some(top_folder)
    }

    /// Shows no message, because there is no repository.
    pub(crate) fn leave(&mut self) {
        self.current = None;
    }

    /// Shows the message of the repository with the top folder `top_folder`. When one may have been kept from an earlier run, it is read, and what is returned
    /// gives the text for [`Self::finish_loading`].
    pub(crate) fn show(&mut self, top_folder: &Path) -> Option<Receiver<String>> {
        if !self.is_shown(top_folder) {
            self.current = Some(top_folder.to_owned());
        }
        if self.messages.contains_key(top_folder) {
            return None;
        }
        let (text, loaded) = async_channel::bounded(1);
        let is_loading = self.order(FileOrder::Read { top_folder: top_folder.to_owned(), text });
        self.messages.insert(top_folder.to_owned(), UnfinishedMessage { is_loading, ..UnfinishedMessage::default() });
        is_loading.then_some(loaded)
    }

    /// Takes over `text`, which was kept for the repository with the top folder `top_folder`, unless the user has typed something meanwhile.
    pub(crate) fn finish_loading(&mut self, top_folder: &Path, text: String) {
        if let Some(message) = self.messages.get_mut(top_folder).filter(|message| message.is_loading) {
            message.text = text;
            message.is_loading = false;
        }
    }

    /// Takes `prepared`, the message that Git has for the merge in progress, if there is one, into the box when that is empty and the message is a new one.
    pub(crate) fn fill_in(&mut self, prepared: Option<&str>) {
        let Some(message) = self.current.as_ref().and_then(|top_folder| self.messages.get_mut(top_folder)).filter(|message| !message.is_loading) else {
            return;
        };
        if message.prepared.as_deref() == prepared {
            return;
        }
        message.prepared = prepared.map(str::to_owned);
        if let Some(prepared) = prepared
            && message.text.is_empty()
        {
            prepared.clone_into(&mut message.text);
        }
    }

    /// Replaces the text that is shown, and returns whether there is a repository it belongs to.
    pub(crate) fn set_text(&mut self, text: &str) -> bool {
        let Some(top_folder) = &self.current else { return false };
        let message = self.messages.entry(top_folder.clone()).or_default();
        message.is_loading = false;
        if message.text != text {
            text.clone_into(&mut message.text);
            self.unwritten.insert(top_folder.clone());
        }
        true
    }

    /// Empties the message of the repository with the top folder `top_folder` after `committed` was committed, unless it has another text by now.
    pub(crate) fn finish_commit(&mut self, top_folder: &Path, committed: &str) {
        if let Some(message) = self.messages.get_mut(top_folder).filter(|message| message.text == committed) {
            message.text.clear();
            self.unwritten.insert(top_folder.to_owned());
        }
    }

    /// Returns whether there is something to write.
    pub(crate) fn has_unwritten(&self) -> bool {
        self.orders.is_some() && !self.unwritten.is_empty()
    }

    /// Orders the write of every message that has changed. What is returned closes when all of them are written, or could not be.
    pub(crate) fn order_writes(&mut self) -> Receiver<()> {
        let (finished, all_finished) = async_channel::bounded(1);
        while let Some(top_folder) = self.unwritten.pop_first() {
            let text = self.messages.get(&top_folder).map_or_else(String::new, |message| message.text.clone());
            self.order(FileOrder::Write { top_folder, text, finished: finished.clone() });
        }
        all_finished
    }

    /// Orders something to be done with the files, and returns whether there are any.
    fn order(&self, order: FileOrder) -> bool {
        self.orders.as_ref().is_some_and(|orders| orders.try_send(order).is_ok())
    }
}

/// Returns `text` as it is committed: without spaces at the ends of lines, without empty lines at the start and the end, and with the line breaks that Git uses
/// (GITCHANGES-032).
pub(crate) fn committed_text(text: &str) -> String {
    let lines: Vec<&str> = text.lines().map(str::trim_end).collect();
    let is_text = |line: &&str| !line.is_empty();
    let start = lines.iter().position(is_text).unwrap_or_default();
    let end = lines.iter().rposition(is_text).map_or(0, |last| last.saturating_add(1));
    lines.get(start..end).unwrap_or_default().join("\n")
}

/// Does what arrives in `orders` with `files`, until no more can come.
async fn serve_files(files: CommitMessageFiles, orders: Receiver<FileOrder>) {
    while let Ok(order) = orders.recv().await {
        match order {
            FileOrder::Read { top_folder, text } => {
                let _is_wanted: bool = text.try_send(files.read(&top_folder)).is_ok();
            }
            FileOrder::Write { top_folder, text, finished } => {
                if let Err(error) = files.write(&top_folder, &text) {
                    tracing::warn!(%error, "an unfinished commit message was not kept");
                }
                drop(finished);
            }
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/commit_messages.rs"]
mod tests;
