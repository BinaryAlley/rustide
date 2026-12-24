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
    /// How what was written last ends.
    last_end: WrittenEnd,
}

/// How the text of an output ends, for what is written next.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum WrittenEnd {
    /// The last line has ended.
    #[default]
    Ended,
    /// The last line has ended with a carriage return, to which a line feed that comes next belongs.
    CarriageReturn,
    /// The last line goes on with what is written next.
    Open,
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

    /// Adds `text`, which a program wrote, as it comes: when it does not end with a line break, its last line goes on with what this function is given next.
    /// The line ends before that when something else is added, or with [`Self::end_written_line`] (DEBUGRUN-006).
    pub fn append_written(&self, text: &str) {
        let end = match text.chars().next_back() {
            Some('\n') => WrittenEnd::Ended,
            Some('\r') => WrittenEnd::CarriageReturn,
            Some(_) => WrittenEnd::Open,
            None => return,
        };
        let last_end = self.shared.content.lock().last_end;
        // The two characters of one line break can come in two pieces.
        let text = if last_end == WrittenEnd::CarriageReturn { text.strip_prefix('\n').unwrap_or(text) } else { text };
        let mut lines = lines_of(text).filter(|_| !text.is_empty());
        if last_end == WrittenEnd::Open
            && let Some(rest_of_line) = lines.next()
        {
            let mut rest = OutputBlock::default();
            rest.add_line(rest_of_line, KnownOfLine::default());
            self.change_lines(|kept, limits| kept.extend_last_line(rest, limits));
        }
        let mut block = OutputBlock::default();
        lines.for_each(|line| self.add_to_block(&mut block, line, KnownOfLine::default()));
        self.add(block);
        self.shared.content.lock().last_end = end;
    }

    /// Ends the last line of [`Self::append_written`] if it has not ended, so that what is written next begins a line of its own.
    pub fn end_written_line(&self) {
        self.shared.content.lock().last_end = WrittenEnd::Ended;
    }

    /// Removes everything and returns what was there. When that may be much, drop it off the user interface thread.
    pub fn clear(&self) -> OutputSnapshot {
        let cleared = {
            let mut content = self.shared.content.lock();
            content.edits = EditLog::default();
            content.last_end = WrittenEnd::Ended;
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
                self.add_to_block(&mut block, line, known.clone());
            }
        }
        self.add(block);
    }

    /// Adds `line`, of which `known` is known, to `block`, after the lines of the block were added to the output when it has no room.
    fn add_to_block(&self, block: &mut OutputBlock, line: &str, known: KnownOfLine) {
        if !block.has_room_for(1, line.len(), self.shared.block_limits) {
            self.add(mem::take(block));
        }
        block.add_line(line, known);
    }

    /// Adds the lines of `block`, if it has any.
    fn add(&self, block: OutputBlock) {
        if block.line_count() > 0 {
            self.change_lines(|lines, limits| lines.add(block, limits));
        }
    }

    /// Changes the lines with `change`, which gets the limits of a block, after which the last line has ended.
    fn change_lines(&self, change: impl FnOnce(&mut OutputSnapshot, OutputLimits)) {
        {
            let mut content = self.shared.content.lock();
            content.last_end = WrittenEnd::Ended;
            change(&mut content.lines, self.shared.block_limits);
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
