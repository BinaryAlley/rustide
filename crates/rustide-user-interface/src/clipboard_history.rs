//! The [`ClipboardHistory`]: the texts that were copied or cut in Rustide, the newest first (MENUBAR-057 to MENUBAR-059).

use std::{cell::RefCell, collections::VecDeque, fmt, sync::Arc};

use gpui::{App, ClipboardItem, Global};

/// The most texts that the history holds (MENUBAR-058).
const MOST_TEXTS: usize = 20;

/// The most bytes that a text can have to be recorded (MENUBAR-058).
const LONGEST_TEXT: usize = 1024 * 1024;

/// The most bytes that all texts together can have (MENUBAR-058).
const MOST_BYTES: usize = 8 * 1024 * 1024;

/// The texts that were copied or cut in Rustide, the newest first (MENUBAR-057 to MENUBAR-059).
///
/// Whatever copies something in Rustide does it with [`copy_to_clipboard`], which writes the clipboard and records the text here. Only what copies a secret
/// writes the clipboard itself. The history is only in memory.
///
/// The texts can hold secrets. Whoever shows them to an agent, or lets one paste them, asks for the permission [`crate::READ_THE_CLIPBOARD`] first, and
/// nothing writes them to a log.
#[derive(Debug, Default)]
pub struct ClipboardHistory {
    /// What was recorded. Copying takes the application only to read, as writing the clipboard does.
    recorded: RefCell<RecordedTexts>,
}

impl Global for ClipboardHistory {}

impl ClipboardHistory {
    /// Lets `app` record what is copied from now on. Before, copying only writes the clipboard.
    pub(crate) fn start(app: &mut App) {
        app.default_global::<Self>();
    }

    /// Returns the texts, the newest first.
    pub fn texts(app: &App) -> Vec<CopiedEntry> {
        app.try_global::<Self>().map_or_default(|history| history.recorded.borrow().entries.iter().cloned().collect())
    }

    /// Returns the text with the number `number`, or `None` when it is not in the history any more.
    pub fn text(app: &App, number: u64) -> Option<CopiedEntry> {
        app.try_global::<Self>()?.recorded.borrow().entries.iter().find(|entry| entry.number == number).cloned()
    }
}

/// A text of the [`ClipboardHistory`]. Its debug output leaves the text out, since it can be a secret.
#[derive(Clone, PartialEq, Eq)]
pub struct CopiedEntry {
    /// The number that names it. It keeps the number while it is in the history, and no other text ever gets it.
    pub number: u64,
    /// The text.
    pub text: Arc<str>,
    /// What the clipboard said beside the text, such as that it is a whole line of the text editor.
    pub metadata: Option<String>,
}

impl fmt::Debug for CopiedEntry {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("CopiedEntry").field("number", &self.number).field("length", &self.text.len()).finish_non_exhaustive()
    }
}

/// The texts and how they are numbered.
#[derive(Debug, Default)]
struct RecordedTexts {
    /// The texts, the newest first.
    entries: VecDeque<CopiedEntry>,
    /// The number of the newest text that was new.
    last_number: u64,
}

impl RecordedTexts {
    /// Records `text` with `metadata` as the newest one. A text that is there already keeps its number.
    fn record(&mut self, text: String, metadata: Option<String>) {
        if text.is_empty() || text.len() > LONGEST_TEXT {
            return;
        }
        let known = self.entries.iter().position(|entry| *entry.text == *text).and_then(|position| self.entries.remove(position));
        let entry = known.map_or_else(
            || {
                self.last_number = self.last_number.saturating_add(1);
                CopiedEntry { number: self.last_number, text: text.into(), metadata: metadata.clone() }
            },
            |entry| CopiedEntry { metadata: metadata.clone(), ..entry },
        );
        self.entries.push_front(entry);
        while self.entries.len() > MOST_TEXTS || self.entries.iter().map(|kept| kept.text.len()).sum::<usize>() > MOST_BYTES {
            self.entries.pop_back();
        }
    }
}

/// Puts `item` on the clipboard and records its text in the [`ClipboardHistory`]. Everything in Rustide that copies or cuts does it with this, except for a
/// secret, which is never recorded (MENUBAR-057, MENUBAR-059).
pub fn copy_to_clipboard(item: ClipboardItem, app: &App) {
    if let (Some(history), Some(text)) = (app.try_global::<ClipboardHistory>(), item.text()) {
        history.recorded.borrow_mut().record(text, item.metadata().cloned());
    }
    app.write_to_clipboard(item);
}

#[cfg(test)]
#[path = "../tests/unit/clipboard_history.rs"]
mod tests;
