//! The [`OutputSnapshot`] type.

use std::{collections::VecDeque, iter, mem, sync::Arc};

use rustide_editor::text_columns;

use crate::{OUTPUT_TAB_SIZE, OutputLimits, OutputLineKind, OutputMessage, output_block::OutputBlock};

/// The lines of an output at one moment. They stay as they are while the output goes on.
///
/// A snapshot shares the lines with the output instead of copying them, so taking and cloning one costs the same for ten lines and for a million, and so does
/// finding a line, but for a search that grows with the logarithm of their number. Letting go of the last snapshot of lines that the output has dropped frees
/// them, which takes a while when they are many: do that off the user interface thread.
#[derive(Debug, Clone, Default)]
pub struct OutputSnapshot {
    /// The lines before those of `open`, in blocks that never change. The first line that is kept is the first of the first block.
    full: Arc<VecDeque<NumberedBlock>>,
    /// The last lines. The output adds to this block as long as nobody else shares it, and to a copy otherwise.
    open: Arc<OutputBlock>,
    /// The number of the first line of `open`. Lines are numbered from 0 from the output's start, so none moves when older ones are removed.
    open_start: u64,
    /// How often the output was emptied before these lines.
    emptied_count: u64,
    /// How many lines were removed from the top.
    removed_line_count: u64,
    /// The bytes of text that are kept.
    byte_count: usize,
    /// How many columns the widest line that is kept spans. It is worked out when lines come or go, so reading it costs nothing.
    widest_columns: usize,
    /// The line that says how many lines were removed, if any were (OUTPUT-042).
    notice: Option<Arc<str>>,
}

/// A full block.
#[derive(Debug, Clone)]
struct NumberedBlock {
    /// The number of its first line.
    start: u64,
    /// How many columns the widest of its lines spans, here as well so that comparing many blocks reads nothing else.
    widest_columns: usize,
    /// The lines.
    block: Arc<OutputBlock>,
}

/// A line of an output.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OutputLine<'snapshot> {
    /// Its text, with the number of its project at the start when it has one.
    pub text: &'snapshot str,
    /// The number of its project.
    pub project_number: Option<u32>,
    /// What it is, if that is known from its data (OUTCOLOR-003).
    pub kind: Option<OutputLineKind>,
    /// The message it belongs to.
    pub message: Option<&'snapshot OutputMessage>,
    /// That message in one line and without its place, if its feature gave it that.
    pub summary: Option<&'snapshot str>,
}

impl OutputSnapshot {
    /// Returns the number of lines, the one that says how many are missing included.
    pub fn line_count(&self) -> usize {
        self.kept_line_count().saturating_add(usize::from(self.notice.is_some()))
    }

    /// Returns how many columns the widest line spans, the one that says how many are missing included (OUTPUT-064).
    pub fn widest_columns(&self) -> usize {
        self.notice.as_deref().map_or(0, |notice| text_columns(notice, OUTPUT_TAB_SIZE)).max(self.widest_columns)
    }

    /// Returns how many older lines are missing because the output would have become too large.
    pub const fn removed_line_count(&self) -> u64 {
        self.removed_line_count
    }

    /// Returns how often the output was emptied before these lines. Lines of snapshots with the same count belong together.
    pub const fn emptied_count(&self) -> u64 {
        self.emptied_count
    }

    /// Returns how many bytes of text the lines have. Of two snapshots of an output with the same number of lines, none of them removed or emptied in between,
    /// it tells whether the last line went on ([`crate::OutputText::append_written`]).
    pub const fn byte_count(&self) -> usize {
        self.byte_count
    }

    /// Returns the number of the line at `index`. It stays the same while older lines are removed, until the output is emptied. The line that says how many are
    /// missing has the number of the last one of them.
    pub fn number_of(&self, index: usize) -> u64 {
        self.removed_line_count.saturating_add(line_number(index)).saturating_sub(u64::from(self.notice.is_some()))
    }

    /// Returns the index of the line with the number `number`, or `None` when it was removed or is still to come.
    pub fn index_of(&self, number: u64) -> Option<usize> {
        let kept = number.checked_sub(self.removed_line_count).filter(|_| number < self.end())?;
        usize::try_from(kept).ok()?.checked_add(usize::from(self.notice.is_some()))
    }

    /// Returns the line at `index`, counted from 0 at the top, or `None` past the last one. When older lines are missing, the first line says how many.
    pub fn line(&self, index: usize) -> Option<OutputLine<'_>> {
        let index = match &self.notice {
            Some(notice) if index == 0 => {
                return Some(OutputLine { text: notice, project_number: None, kind: Some(OutputLineKind::Warning), message: None, summary: None });
            }
            Some(_) => index.saturating_sub(1),
            None => index,
        };
        let number = self.removed_line_count.checked_add(u64::try_from(index).ok()?)?;
        let (start, block) = if number >= self.open_start {
            (self.open_start, &self.open)
        } else {
            let position = self.full.partition_point(|full| full.start <= number).checked_sub(1)?;
            self.full.get(position).map(|full| (full.start, &full.block))?
        };
        block.line(usize::try_from(number.checked_sub(start)?).ok()?)
    }

    /// Returns the lines of the output once it is emptied: none.
    pub(crate) fn emptied(&self) -> Self {
        Self { emptied_count: self.emptied_count.saturating_add(1), ..Self::default() }
    }

    /// Adds the lines of `block`. It joins the last lines when there is room for it.
    pub(crate) fn add(&mut self, block: OutputBlock, limits: OutputLimits) {
        self.byte_count = self.byte_count.saturating_add(block.byte_count());
        self.widest_columns = self.widest_columns.max(block.widest_columns());
        if !self.open.has_room_for(block.line_count(), block.byte_count(), limits) {
            self.begin_block();
        }
        if self.open.line_count() == 0 {
            self.open = Arc::new(block);
        } else {
            Arc::make_mut(&mut self.open).add_block(&block);
        }
    }

    /// Adds the text of the only line of `more` to the end of the last line, or as a line of its own when there is none. A line that becomes long gets a block
    /// of its own, so that what is copied for a snapshot is no more than that line.
    pub(crate) fn extend_last_line(&mut self, more: OutputBlock, limits: OutputLimits) {
        if self.open.line_count() == 0 {
            self.add(more, limits);
            return;
        }
        if self.open.line_count() > 1 && !self.open.has_room_for(0, more.byte_count(), limits) {
            let last = Arc::make_mut(&mut self.open).take_last_line();
            self.begin_block();
            self.open = Arc::new(last);
        }
        self.byte_count = self.byte_count.saturating_add(more.byte_count());
        Arc::make_mut(&mut self.open).extend_last_line(&more);
        self.widest_columns = self.widest_columns.max(self.open.widest_columns());
    }

    /// Removes the oldest blocks until what is left is within `limits`.
    pub(crate) fn keep_within(&mut self, limits: OutputLimits) {
        let removed_before = self.removed_line_count;
        let mut widest_removed = 0;
        while self.kept_line_count() > limits.maximum_line_count || self.byte_count > limits.maximum_byte_count {
            let oldest = Arc::make_mut(&mut self.full).pop_front().map_or_else(
                || {
                    self.open_start = self.end();
                    mem::take(&mut self.open)
                },
                |full| full.block,
            );
            self.byte_count = self.byte_count.saturating_sub(oldest.byte_count());
            widest_removed = widest_removed.max(oldest.widest_columns());
            self.removed_line_count = self.removed_line_count.saturating_add(line_number(oldest.line_count()));
        }
        if self.removed_line_count > removed_before {
            if widest_removed == self.widest_columns {
                self.widest_columns = self.full.iter().map(|full| full.widest_columns).max().unwrap_or_default().max(self.open.widest_columns());
            }
            self.notice = Some(format!("({} earlier lines are missing here, because only the latest output is kept.)", self.removed_line_count).into());
        }
    }

    /// Puts the last lines among the full blocks, and begins a block without lines.
    fn begin_block(&mut self) {
        if let Some(open) = Arc::get_mut(&mut self.open) {
            open.shrink();
        }
        let start = self.open_start;
        self.open_start = self.end();
        let full = mem::take(&mut self.open);
        Arc::make_mut(&mut self.full).push_back(NumberedBlock { start, widest_columns: full.widest_columns(), block: full });
    }

    /// Returns the number the next line gets.
    fn end(&self) -> u64 {
        self.open_start.saturating_add(line_number(self.open.line_count()))
    }

    /// Returns the number of lines that are kept.
    fn kept_line_count(&self) -> usize {
        usize::try_from(self.end().saturating_sub(self.removed_line_count)).unwrap_or(usize::MAX)
    }
}

/// Returns `count` as a line number.
fn line_number(count: usize) -> u64 {
    u64::try_from(count).unwrap_or(u64::MAX)
}

/// Returns the lines of `text`, whose breaks may be LF, CRLF or CR, also mixed. A break at the end ends the last line and starts no further one (OUTPUT-045).
pub(crate) fn lines_of(text: &str) -> impl Iterator<Item = &str> {
    let mut rest = Some(text);
    iter::from_fn(move || {
        let current = rest.take()?;
        let Some((line, after)) = current.split_once(['\n', '\r']) else { return Some(current) };
        let is_carriage_return = current.as_bytes().get(line.len()) == Some(&b'\r');
        let after = if is_carriage_return { after.strip_prefix('\n').unwrap_or(after) } else { after };
        rest = Some(after).filter(|remaining| !remaining.is_empty());
        Some(line)
    })
}
