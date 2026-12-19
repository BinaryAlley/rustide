//! The [`OutputText`] type.

use std::{fmt, mem, ops::Range, path::Path, sync::Arc};

use async_channel::{Receiver, Sender};
use parking_lot::Mutex;

use crate::{
    FilePlace, OutputEntry, OutputLimits, OutputLineKind, OutputSnapshot, SourcePosition,
    document_edit::DocumentEdit,
    edit_log::EditLog,
    output_block::{KnownOfLine, OutputBlock},
    output_snapshot::lines_of,
};

/// The text that a feature writes to the Output window, such as what the tools of a build say (OUTPUT-010). Clones share the text.
///
/// Any thread may write, while others do and while the text is read. Writing never waits for drawing: whoever draws takes a [`Self::snapshot`], which costs
/// the same however much text there is, and is told by [`Self::changes`] when to take the next. The lines of one thread stay in order; those of several can
/// alternate, also within one call of [`Self::append`].
///
/// The lines are kept in blocks of up to 512 lines or 64 KB, whose text is in one piece. Full blocks never change. They are in a list that the snapshots
/// share, as they share the last block, which is the only one that lines are added to; the output copies either one when a snapshot has it, so at most once for
/// each snapshot. Text is taken apart before the lock is taken, and one block is added at a time, so that the user interface thread never waits for more than
/// that. The limits remove whole blocks from the top, and lines are found by their number since the output's start, so nothing moves.
///
/// Places that messages name follow the edits made since the text was last emptied ([`Self::current_position`]). A feature whose messages name places therefore
/// empties its output when the work that reports them begins.
#[derive(Clone)]
pub struct OutputText {
    /// What the clones share.
    shared: Arc<SharedOutput>,
}

/// What the clones of an [`OutputText`] share.
struct SharedOutput {
    /// How much is kept.
    limits: OutputLimits,
    /// How much a block holds.
    block_limits: OutputLimits,
    /// The lines and the edits.
    content: Mutex<OutputContent>,
    /// Tells that something changed. It holds one signal, so further ones add nothing until that one is taken.
    signals: Sender<()>,
    /// Where that is heard.
    changes: Receiver<()>,
}

/// What an output holds.
#[derive(Default)]
struct OutputContent {
    /// The lines.
    lines: OutputSnapshot,
    /// The edits made to documents since the output was last emptied.
    edits: EditLog,
}

impl OutputText {
    /// Creates an empty output that keeps no more than `limits` allow.
    pub fn new(limits: OutputLimits) -> Self {
        let (signals, changes) = async_channel::bounded(1);
        let shared = SharedOutput { limits, block_limits: OutputBlock::limits(limits), content: Mutex::default(), signals, changes };
        Self { shared: Arc::new(shared) }
    }

    /// Adds `entries` at the end. The lines of a message have the kind of its severity, and others have none.
    pub fn append(&self, entries: impl IntoIterator<Item = OutputEntry>) {
        self.append_lines(None, entries.into_iter().map(|entry| (entry, None)));
    }

    /// Adds `entries` at the end, all their lines with the kind `kind`, as a feature does that knows what it says (OUTCOLOR-004).
    pub fn append_as(&self, kind: OutputLineKind, entries: impl IntoIterator<Item = OutputEntry>) {
        self.append_lines(Some(kind), entries.into_iter().map(|entry| (entry, None)));
    }

    /// Adds `entries` at the end as [`Self::append`] does, each message with its summary if it has one: the message in one line and without its place, such as
    /// "error CS0103: The name ...", which the status bar shows once the user has gone to that place (OUTPUT-050).
    pub fn append_with_summaries(&self, entries: impl IntoIterator<Item = (OutputEntry, Option<String>)>) {
        self.append_lines(None, entries);
    }

    /// Removes everything and returns what was there. When that may be much, drop it off the user interface thread.
    pub fn clear(&self) -> OutputSnapshot {
        let cleared = {
            let mut content = self.shared.content.lock();
            content.edits = EditLog::default();
            let emptied = content.lines.emptied();
            mem::replace(&mut content.lines, emptied)
        };
        self.signal();
        cleared
    }

    /// Returns the lines as they are now.
    pub fn snapshot(&self) -> OutputSnapshot {
        self.shared.content.lock().lines.clone()
    }

    /// Returns what receives a signal when something changed. Changes that come before a signal is taken add no further one, so one listener hears of all
    /// of them, as late as it likes (OUTPUT-041).
    pub fn changes(&self) -> Receiver<()> {
        self.shared.changes.clone()
    }

    /// Takes note that the text of the document at `path` from `replaced.start` to `replaced.end` was replaced by text ending at `new_end`, whether or not a
    /// message names that document. It costs the same however many lines there are.
    pub fn map_through_edit(&self, path: &Path, replaced: Range<SourcePosition>, new_end: SourcePosition) {
        self.shared.content.lock().edits.record(path, &[DocumentEdit { replaced, new_end }]);
    }

    /// Forgets the edits of the document at `path`, as they are gone when it was closed without saving.
    pub fn forget_edits(&self, path: &Path) {
        self.shared.content.lock().edits.forget(path);
    }

    /// Returns where the code that a message named as `place` is after the edits made since (OUTPUT-052).
    pub fn current_position(&self, place: &FilePlace) -> SourcePosition {
        self.shared.content.lock().edits.map(&place.path, place.position(), 0)
    }

    /// Adds `entries` with their summaries at the end. Their lines have the kind `kind`, or without one that of the message they belong to.
    fn append_lines(&self, kind: Option<OutputLineKind>, entries: impl IntoIterator<Item = (OutputEntry, Option<String>)>) {
        let mut block = OutputBlock::default();
        for (OutputEntry { text, project_number, message }, summary) in entries {
            let known = KnownOfLine {
                project_number,
                kind: kind.or_else(|| message.as_ref().map(|reported| reported.severity.into())),
                message: message.map(|reported| Arc::new((reported, summary))),
            };
            for line in lines_of(&text) {
                if !block.has_room_for(1, line.len(), self.shared.block_limits) {
                    self.add(mem::take(&mut block));
                }
                block.add_line(line, known.clone());
            }
        }
        if block.line_count() > 0 {
            self.add(block);
        }
    }

    /// Adds the lines of `block`.
    fn add(&self, block: OutputBlock) {
        {
            let mut content = self.shared.content.lock();
            content.lines.add(block, self.shared.block_limits);
            content.lines.keep_within(self.shared.limits);
        }
        self.signal();
    }

    /// Tells the listener that something changed.
    fn signal(&self) {
        // The channel stays open while this output exists, so it only fails because a signal is waiting already.
        let _is_waiting: bool = self.shared.signals.try_send(()).is_err();
    }
}

impl fmt::Debug for OutputText {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("OutputText").field("line_count", &self.snapshot().line_count()).finish_non_exhaustive()
    }
}

#[cfg(test)]
#[path = "../tests/unit/output_text.rs"]
mod tests;
