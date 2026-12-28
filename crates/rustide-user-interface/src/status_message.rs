//! The [`StatusMessage`] type.

use std::{
    iter, mem,
    path::{Path, PathBuf},
};

use gpui::{App, Global, SharedString};
use rustide_commands::{CommandId, Guarded, ReadingNeeds};

use crate::{AgentPermissions, DebugService, FileAccess, FileSentences, TextByReader, lost_documents::LostDocuments};

/// The most messages that are kept for those who may not read the one that shows. Of more, the oldest but the one that everybody may read is forgotten.
const EARLIER_LIMIT: usize = 16;

/// The text the status bar shows, with the command that a click on it runs when it has one, and what stands in front of it.
///
/// It takes the room that the items of the status bar leave, so in a narrow window it is cut off; the state `shell.status-bar` always has all of it.
///
/// A message that names something which is kept from AI agents, or tells something of it, is shown with [`Self::set_guarded`]. A person sees it as every other.
/// An agent that may not read it gets the last message before it that it may read, as if the guarded one had never come: even that there is one would tell
/// something, such as that a text was not found (DEBUGRUN-082). The same holds for a message about a frame of a paused program, which is shown with
/// [`Self::set_about_frame`]: an agent reads it only while it may be told of the frame (DEBUGRUN-117). Of a message about documents that did not come back
/// with their solution an agent reads what it says about the files in its own folders (SOLSTATE-023),
/// and of one that [`Self::set_naming_files`] shows it reads a text without the names.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StatusMessage {
    /// The message.
    shown: Guarded<Message>,
    /// The messages before it, the oldest first, from the last one on that everybody may read; empty when everybody may read the one that shows.
    earlier: Vec<Guarded<Message>>,
    /// What stands in front of the text while messages come and go, if anything does. That there is nothing can be guarded, too.
    standing: Guarded<Option<SharedString>>,
}

/// A message, which is there until the next one.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Message {
    /// The text.
    text: SharedString,
    /// The command a click on the text runs, if it has one.
    command: Option<CommandId>,
    /// The file of the frame that the text is about, as the debugger writes its path, if it is about one.
    frame_file: Option<PathBuf>,
    /// The files that the text names, of which an agent is told only some.
    files: NamedFiles,
}

/// The files that a message names although nobody has them open.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
enum NamedFiles {
    /// There are none.
    #[default]
    None,
    /// Documents that did not come back with their solution.
    Lost(LostDocuments),
    /// A file in each sentence.
    Sentences(FileSentences),
    /// The whole text is another one for some agents.
    Whole(TextByReader),
}

impl Global for StatusMessage {}

impl Default for Message {
    fn default() -> Self {
        Self { text: StatusMessage::READY.into(), command: None, frame_file: None, files: NamedFiles::None }
    }
}

impl Message {
    /// Returns the message with `text`, which has no command and is about the frame whose source is the file at `frame_file`, if there is one.
    fn about(text: impl Into<SharedString>, frame_file: Option<&Path>) -> Self {
        Self { text: text.into(), frame_file: frame_file.map(Path::to_path_buf), ..Self::default() }
    }

    /// Returns what somebody with `access` is told of the message, or `None` when that is nothing.
    fn for_reader(&self, app: &App, access: &FileAccess) -> Option<Self> {
        let told = match &self.files {
            NamedFiles::None => None,
            NamedFiles::Lost(lost) => Some(lost.message_for(access)?),
            NamedFiles::Sentences(sentences) => Some(sentences.message_for(access)?),
            NamedFiles::Whole(text) => Some(text.for_reader(access).to_owned()),
        };
        if let Some(text) = told {
            return Some(Self { text: text.into(), ..self.clone() });
        }
        let may_read = self.frame_file.as_ref().is_none_or(|file| DebugService::may_be_told_of_frame(app, file, access));
        may_read.then(|| self.clone())
    }

    /// Returns whether everybody is told all of the message, as far as it goes by files.
    fn is_for_everybody(&self) -> bool {
        self.frame_file.is_none() && self.files == NamedFiles::None
    }

    /// Returns whether this is `text` without a command.
    fn is_only(&self, text: &str) -> bool {
        self.text == text && self.command.is_none()
    }
}

impl StatusMessage {
    /// The text shown while the application is idle.
    pub const READY: &str = "Ready";

    /// Returns what the status bar shows now, to show it again later with [`Self::restore`].
    pub fn current(app: &App) -> Self {
        app.try_global::<Self>().cloned().unwrap_or_default()
    }

    /// Shows `text` in the status bar. A click on it does nothing.
    pub fn set(app: &mut App, text: impl Into<SharedString>) {
        Self::set_about_frame(app, text, None);
    }

    /// Shows `text`, which tells something of a frame of the paused program whose source is the file at `frame_file`, as the debugger writes its path. An agent
    /// that may not be told of the frame gets the message before it ([`DebugService::check_frame_file`], DEBUGRUN-117). Without a file, as for external code,
    /// it is like [`Self::set`].
    pub fn set_about_frame(app: &mut App, text: impl Into<SharedString>, frame_file: Option<&Path>) {
        Self::show(app, Guarded::open(Message::about(text, frame_file)));
    }

    /// Says which documents of a solution did not come back with it, or nothing when `lost` is empty (SOLSTATE-023).
    pub(crate) fn set_about_lost_documents(app: &mut App, lost: LostDocuments) {
        if let Some(text) = lost.message() {
            let files = if lost.is_empty() { NamedFiles::None } else { NamedFiles::Lost(lost) };
            Self::show(app, Guarded::open(Message { files, ..Message::about(text, None) }));
        }
    }

    /// Shows `sentences`, or nothing when there are none. An agent reads only those about files that it may use, and the message before them when it may read
    /// none (RECOVER-061). Of files that could not be saved it reads that there are others (FILECMD-053).
    pub fn set_about_files(app: &mut App, sentences: FileSentences) {
        if let Some(text) = sentences.message() {
            let files = if sentences.is_for_everybody() { NamedFiles::None } else { NamedFiles::Sentences(sentences) };
            Self::show(app, Guarded::open(Message { files, ..Message::about(text, None) }));
        }
    }

    /// Shows `text`, which can name each of `files`. An agent that may not use all of them reads `instead`, which names none (REFS-056).
    pub fn set_naming_files(app: &mut App, text: impl Into<SharedString>, files: Vec<PathBuf>, instead: impl Into<SharedString>) {
        let text = TextByReader::new(text.into());
        Self::set_by_reader(app, if files.is_empty() { text } else { text.or_without(files, instead.into()) });
    }

    /// Shows `text`, in whose place some agents read another one.
    pub fn set_by_reader(app: &mut App, text: TextByReader) {
        Self::set_guarded_by_reader(app, Guarded::open(text));
    }

    /// Does what [`Self::set_by_reader`] does for a text that also tells something which is kept from some AI agents as a whole.
    pub(crate) fn set_guarded_by_reader(app: &mut App, text: Guarded<TextByReader>) {
        let message = text.map(|by_reader| {
            let shown = by_reader.text().to_owned();
            let files = if by_reader.is_for_everybody() { NamedFiles::None } else { NamedFiles::Whole(by_reader) };
            Message { files, ..Message::about(shown, None) }
        });
        Self::show(app, message);
    }

    /// Shows `text` in the status bar until the next message; a click on it runs `command`, such as the one that shows more about what the text says.
    ///
    /// The text is red while `command` is not implemented (NOTDONE-004), and a click does nothing while it is disabled.
    pub fn set_with_command(app: &mut App, text: impl Into<SharedString>, command: CommandId) {
        Self::show(app, Guarded::open(Message { command: Some(command), ..Message::about(text, None) }));
    }

    /// Does what [`Self::set`] does for a text that can name or tell something which is kept from AI agents.
    pub fn set_guarded(app: &mut App, text: Guarded<String>) {
        Self::set_reason(app, text, None);
    }

    /// Does what [`Self::set_with_command`] does for a text that can name or tell something which is kept from AI agents.
    pub fn set_guarded_with_command(app: &mut App, text: Guarded<String>, command: CommandId) {
        Self::show(app, text.map(|shown| Message { command: Some(command), ..Message::about(shown, None) }));
    }

    /// Shows `reason`, for which a command failed, and which is about the frame whose source is the file at `frame_file`, if there is one.
    pub(crate) fn set_reason(app: &mut App, reason: Guarded<String>, frame_file: Option<&Path>) {
        Self::show(app, reason.map(|shown| Message::about(shown, frame_file)));
    }

    /// Shows the message of `earlier` again, as [`Self::current`] has returned it, with its command and what an agent needs to read it. What stands in front of
    /// the message stays as it is now.
    pub fn restore(app: &mut App, earlier: Self) {
        let standing = Self::current(app).standing;
        app.set_global(Self { standing, ..earlier });
    }

    /// Puts the status bar back to [`Self::READY`] if it still shows `text` without a command. What somebody else has shown since stays. After a message about
    /// a frame everybody reads that Rustide is ready, because this tells nothing of the frame.
    pub fn take_back(app: &mut App, text: &str) {
        let mut message = Self::current(app);
        for kept in message.earlier.iter_mut().chain(iter::once(&mut message.shown)).filter(|kept| kept.unguarded().is_only(text)) {
            // What needs a permission goes on needing it, because an agent would see otherwise that there was something to take back.
            *kept = kept.with_value(Message::default());
        }
        message.forget_unneeded();
        if message != Self::current(app) {
            app.set_global(message);
        }
    }

    /// Makes `standing` what stands in front of every message until this is called again, or nothing. It is for a short text that goes on being true while
    /// messages come and go, such as how many matches there are (QUICKFIND-013). It is never cut off, and [`Self::READY`] does not show behind it.
    pub fn set_standing_text(app: &mut App, standing: Option<SharedString>) {
        Self::set_standing_text_about(app, standing, None);
    }

    /// Does what [`Self::set_standing_text`] does for a text that tells something of what an agent reads only with `needs`, such as how many matches there are
    /// in a sensitive output ([`crate::ToolWindowText::permission`]). While a permission of these is off, the state tells an agent that it is withheld. It does
    /// so in the same words when `standing` is `None`, because that there is no number tells something as well, such as that a text is no expression.
    pub fn set_standing_text_about(app: &mut App, standing: Option<SharedString>, needs: impl Into<ReadingNeeds>) {
        let message = Self::current(app);
        let guarded = Guarded::new(standing, needs);
        if message.standing != guarded {
            app.set_global(Self { standing: guarded, ..message });
        }
    }

    /// Returns the text the status bar shows the person, without what stands in front of it. An agent is told [`Self::text_for_reader`].
    pub fn text(app: &App) -> SharedString {
        app.try_global::<Self>().map_or_else(|| Self::READY.into(), |message| message.shown.unguarded().text.clone())
    }

    /// Returns the text of the status bar for whoever reads it now, without what stands in front of it: the one it shows, or for an agent that may not read
    /// that one the last before it that this agent may read.
    pub fn text_for_reader(app: &App) -> SharedString {
        Self::message_for_reader(app).text
    }

    /// Returns the command that a click on the text runs, if it has one.
    pub fn command(app: &App) -> Option<CommandId> {
        app.try_global::<Self>().and_then(|message| message.shown.unguarded().command)
    }

    /// Returns the command that belongs to [`Self::text_for_reader`], if it has one.
    pub(crate) fn command_for_reader(app: &App) -> Option<CommandId> {
        Self::message_for_reader(app).command
    }

    /// Returns what stands in front of the message, if anything does.
    pub fn standing_text(app: &App) -> Option<SharedString> {
        app.try_global::<Self>().and_then(|message| message.standing.unguarded().clone())
    }

    /// Returns what the state tells whoever reads it now of what stands in front of the message: the text, or that it is withheld.
    pub(crate) fn standing_text_for_reader(app: &App) -> Option<SharedString> {
        AgentPermissions::read(app, &app.try_global::<Self>()?.standing).cloned().unwrap_or_else(|withheld| Some(withheld.into()))
    }

    /// Returns the message for whoever reads the status bar now.
    fn message_for_reader(app: &App) -> Message {
        let Self { shown, earlier, .. } = Self::current(app);
        let access = FileAccess::now(app);
        let mut newest_first = iter::once(&shown).chain(earlier.iter().rev());
        newest_first.find_map(|kept| AgentPermissions::read(app, kept).ok()?.for_reader(app, &access)).unwrap_or_default()
    }

    /// Shows `message`, behind what stands in front of it.
    fn show(app: &mut App, message: Guarded<Message>) {
        let mut current = Self::current(app);
        let before = mem::replace(&mut current.shown, message);
        current.earlier.push(before);
        current.forget_unneeded();
        app.set_global(current);
    }

    /// Forgets the earlier messages that nobody is told any more: all of them when everybody may read the one that shows, and else those before the last one
    /// that everybody may read. Of what is left the oldest are forgotten when there are too many, but not that one.
    fn forget_unneeded(&mut self) {
        let is_open = |message: &Guarded<Message>| message.needs().is_empty() && message.unguarded().is_for_everybody();
        if is_open(&self.shown) {
            self.earlier.clear();
            return;
        }
        let last_open = self.earlier.iter().rposition(is_open).unwrap_or_default();
        self.earlier.drain(..last_open);
        while self.earlier.len() > EARLIER_LIMIT {
            self.earlier.remove(1);
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/status_message.rs"]
mod tests;
