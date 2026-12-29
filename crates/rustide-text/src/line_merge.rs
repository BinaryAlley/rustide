//! The [`LineMerge`] type.

use std::{cmp::Ordering, ops::Range, sync::atomic::AtomicBool};

use crate::{ComparedSide, LineEnding, LineIndex, MergeBlock, MergeBlockKind, MergeSide, TextComparison, TextSnapshot, TextVersion, WhiteSpaceAtEnds};

/// What two versions of a text and the text that both started from have in common, and the blocks in which they differ, from the top to the bottom.
///
/// The texts are the unchanged stretches and the blocks in turn: a stretch before the first block, one after each block. Their texts joined give each version
/// again, so replacing the text of a block never touches its neighbors. Line endings make no difference. Working it out takes about as long as two
/// comparisons, so it belongs on a background thread.
#[derive(Debug, Clone)]
pub struct LineMerge {
    /// The text that both versions started from. Without one, the lines that both have.
    common: TextSnapshot,
    /// The incoming version.
    incoming: TextSnapshot,
    /// The current version.
    current: TextSnapshot,
    /// Whether the versions started from a text at all.
    has_common: bool,
    /// The blocks, from the top.
    blocks: Vec<MergeBlock>,
}

impl LineMerge {
    /// Merges `incoming` and `current`, which both started from `common`. When they started from nothing, every difference between them is a conflict whose
    /// common text is empty. Returns `None` when `is_stopped` is set before it is done, which it notices soon.
    pub fn try_new(common: Option<&TextSnapshot>, incoming: &TextSnapshot, current: &TextSnapshot, is_stopped: &AtomicBool) -> Option<Self> {
        let compare = |left, right| TextComparison::try_new(left, right, WhiteSpaceAtEnds::Counted, is_stopped);
        let (common_text, mut found) = if let Some(text) = common {
            (text.clone(), joined_blocks(&changed_lines(&compare(text, incoming)?), &changed_lines(&compare(text, current)?)))
        } else {
            without_common(&compare(incoming, current)?)
        };
        let mut merge = Self { common: common_text, incoming: incoming.clone(), current: current.clone(), has_common: common.is_some(), blocks: Vec::new() };
        let shared = merge.keep_last_line_whole(&mut found);
        let last = found.len().saturating_sub(1);
        merge.blocks = found.iter().enumerate().map(|(index, block)| merge.finished_block(block, if index == last { shared } else { 0 })).collect();
        Some(merge)
    }

    /// Returns the blocks, from the top.
    pub fn blocks(&self) -> &[MergeBlock] {
        &self.blocks
    }

    /// Returns the version of `side`.
    pub const fn text(&self, side: MergeSide) -> &TextSnapshot {
        match side {
            MergeSide::Incoming => &self.incoming,
            MergeSide::Current => &self.current,
        }
    }

    /// Returns the lines of `block` in the version of `side`, with their line endings.
    pub fn side_text(&self, block: &MergeBlock, side: MergeSide) -> String {
        text_of(self.text(side), block.lines(side))
    }

    /// Returns the lines of `block` in the common text, with their line endings.
    pub fn common_text(&self, block: &MergeBlock) -> String {
        text_of(&self.common, &block.common)
    }

    /// Returns the unchanged lines above the block number `index`, counted from 0, or those below the last block; none for a later number. Each has the line
    /// ending that only one side changed, and otherwise the current one.
    pub fn unchanged_text(&self, index: usize) -> String {
        if index > self.blocks.len() {
            return String::new();
        }
        let above = index.checked_sub(1).and_then(|before| self.blocks.get(before));
        let start = |lines: fn(&MergeBlock) -> &Range<LineIndex>| above.map_or_default(|block| lines(block).end);
        let current_start = start(|block| &block.current);
        let current_end = self.blocks.get(index).map_or_else(|| self.current.line_count(), |block| block.current.start.get());
        let count = current_end.saturating_sub(current_start.get());
        let current = self.current.lines_from(current_start).take(count);
        let incoming = self.incoming.lines_from(start(|block| &block.incoming));
        let mut common = self.common.lines_from(start(|block| &block.common));
        let mut unchanged = String::new();
        for ((line, current_ending), (_, incoming_ending)) in current.zip(incoming) {
            let common_ending = common.next().and_then(|(_, ending)| ending);
            unchanged.extend(line.chunks());
            let is_only_incoming = self.has_common && current_ending == common_ending;
            let ending = if is_only_incoming { incoming_ending } else { current_ending };
            unchanged.push_str(ending.or(current_ending).map_or("", LineEnding::as_str));
        }
        unchanged
    }

    /// Lets the last block begin one line earlier when it reaches the end and a text has no lines in it, and returns by how many lines it did. The last line
    /// of a text has no line ending, so what stands above such a block would otherwise change with what is taken: every text has a last line in it now.
    fn keep_last_line_whole(&self, found: &mut Vec<FoundBlock>) -> usize {
        let counts = [self.common.line_count(), self.incoming.line_count(), self.current.line_count()];
        let Some(last) = found.last_mut() else { return 0 };
        let ranges = [&mut last.common, &mut last.incoming, &mut last.current];
        let reaches_end = ranges.iter().zip(counts).all(|(range, count)| range.end == count);
        if !reaches_end || ranges.iter().all(|range| range.start < range.end) || ranges.iter().any(|range| range.start == 0) {
            return 0;
        }
        for range in ranges {
            range.start = range.start.saturating_sub(1);
        }
        let start = last.common.start;
        let touches = found.iter().rev().nth(1).is_some_and(|above| above.common.end == start);
        if touches
            && let Some(below) = found.pop()
            && let Some(above) = found.last_mut()
        {
            above.common.end = below.common.end;
            above.incoming.end = below.incoming.end;
            above.current.end = below.current.end;
            above.is_incoming_changed |= below.is_incoming_changed;
            above.is_current_changed |= below.is_current_changed;
        }
        1
    }

    /// Returns `found` with its kind. So many of its lines as `shared` says are in all three texts and are only in it to keep the last line whole.
    fn finished_block(&self, found: &FoundBlock, shared: usize) -> MergeBlock {
        let lines = |range: &Range<usize>| LineIndex::new(range.start)..LineIndex::new(range.end);
        let kind = match (found.is_incoming_changed, found.is_current_changed) {
            (true, true) if self.has_common && self.has_equal_lines(found) => MergeBlockKind::Both,
            (true, true) | (false, false) => MergeBlockKind::Conflict,
            (true, false) => MergeBlockKind::Incoming,
            (false, true) => MergeBlockKind::Current,
        };
        let mut block =
            MergeBlock { kind, common: lines(&found.common), incoming: lines(&found.incoming), current: lines(&found.current), has_deleted_side: false };
        let is_deleted = |side: MergeSide, range: &Range<usize>| range.len() <= shared || text_of(self.text(side), block.lines(side)).is_empty();
        block.has_deleted_side =
            kind == MergeBlockKind::Conflict && (is_deleted(MergeSide::Incoming, &found.incoming) || is_deleted(MergeSide::Current, &found.current));
        block
    }

    /// Returns whether both versions have the same lines in `found`, line endings aside.
    fn has_equal_lines(&self, found: &FoundBlock) -> bool {
        let incoming = self.incoming.lines_from(LineIndex::new(found.incoming.start)).take(found.incoming.len()).map(|(line, _)| line);
        let current = self.current.lines_from(LineIndex::new(found.current.start)).take(found.current.len()).map(|(line, _)| line);
        found.incoming.len() == found.current.len() && incoming.eq(current)
    }
}

/// A stretch of lines in which one version differs from the common text.
#[derive(Debug, Clone)]
struct ChangedLines {
    /// The lines in the common text.
    common: Range<usize>,
    /// The lines in the version.
    version: Range<usize>,
}

/// A block whose kind is not known yet.
#[derive(Debug, Clone)]
struct FoundBlock {
    /// The lines in the common text.
    common: Range<usize>,
    /// The lines in the incoming version.
    incoming: Range<usize>,
    /// The lines in the current version.
    current: Range<usize>,
    /// Whether the incoming version differs from the common text in it.
    is_incoming_changed: bool,
    /// Whether the current version does.
    is_current_changed: bool,
}

/// The ends of the last change of a version, from which on it goes line by line with the common text.
#[derive(Debug, Clone, Copy, Default)]
struct PassedChange {
    /// The line in the common text.
    common: usize,
    /// The line in the version.
    version: usize,
}

impl PassedChange {
    /// Returns the end of `change`.
    const fn after(change: &ChangedLines) -> Self {
        Self { common: change.common.end, version: change.version.end }
    }

    /// Returns the line of the version that belongs to `common_line`, which is not above the change.
    const fn version_line(self, common_line: usize) -> usize {
        self.version + common_line.saturating_sub(self.common)
    }
}

/// Returns the lines in which the right text of `comparison` differs from the left one.
fn changed_lines(comparison: &TextComparison) -> Vec<ChangedLines> {
    let differences = (0..comparison.difference_count()).filter_map(|index| comparison.difference(index));
    differences
        .map(|difference| ChangedLines {
            common: difference.left_lines.start.get()..difference.left_lines.end.get(),
            version: difference.right_lines.start.get()..difference.right_lines.end.get(),
        })
        .collect()
}

/// Joins the changes of both versions that overlap or touch in the common text to blocks.
fn joined_blocks(incoming: &[ChangedLines], current: &[ChangedLines]) -> Vec<FoundBlock> {
    let mut blocks: Vec<FoundBlock> = Vec::with_capacity(incoming.len().max(current.len()));
    let (mut incoming_changes, mut current_changes) = (incoming.iter().peekable(), current.iter().peekable());
    let (mut incoming_passed, mut current_passed) = (PassedChange::default(), PassedChange::default());
    loop {
        let is_incoming = match (incoming_changes.peek(), current_changes.peek()) {
            (None, None) => return blocks,
            (Some(_), None) => true,
            (None, Some(_)) => false,
            (Some(one), Some(other)) => one.common.start.cmp(&other.common.start) != Ordering::Greater,
        };
        let Some(change) = (if is_incoming { incoming_changes.next() } else { current_changes.next() }) else { return blocks };
        if blocks.last().is_none_or(|block| change.common.start > block.common.end) {
            let (incoming_start, current_start) = (incoming_passed.version_line(change.common.start), current_passed.version_line(change.common.start));
            blocks.push(FoundBlock {
                common: change.common.clone(),
                incoming: incoming_start..incoming_start,
                current: current_start..current_start,
                is_incoming_changed: false,
                is_current_changed: false,
            });
        }
        let passed = if is_incoming { &mut incoming_passed } else { &mut current_passed };
        *passed = PassedChange::after(change);
        if let Some(block) = blocks.last_mut() {
            block.common.end = block.common.end.max(change.common.end);
            block.incoming.end = incoming_passed.version_line(block.common.end);
            block.current.end = current_passed.version_line(block.common.end);
            block.is_incoming_changed |= is_incoming;
            block.is_current_changed |= !is_incoming;
        }
    }
}

/// Returns the lines that both texts of `comparison`, the incoming and the current version, have, and a block for each difference between them.
fn without_common(comparison: &TextComparison) -> (TextSnapshot, Vec<FoundBlock>) {
    let current = comparison.text(ComparedSide::Right);
    let differences = changed_lines(comparison);
    let ends_in_difference = differences.last().is_some_and(|last| last.version.end == current.line_count());
    let mut blocks = Vec::with_capacity(differences.len());
    let mut passed = 0;
    let mut equal_lines = 0;
    let mut text = String::new();
    let mut last_ending = "";
    let stops = differences.iter().map(|difference| (difference.version.start, difference.version.end));
    let end = (current.line_count(), current.line_count());
    for (stop, next) in stops.chain([end]) {
        let count = stop.saturating_sub(passed);
        for (line, ending) in current.lines_from(LineIndex::new(passed)).take(count) {
            text.extend(line.chunks());
            last_ending = ending.map_or("", LineEnding::as_str);
            text.push_str(last_ending);
        }
        equal_lines += count;
        passed = next;
        if let Some(difference) = differences.get(blocks.len()) {
            blocks.push(FoundBlock {
                common: equal_lines..equal_lines,
                incoming: difference.common.clone(),
                current: difference.version.clone(),
                is_incoming_changed: true,
                is_current_changed: true,
            });
        }
    }
    if ends_in_difference {
        // The last of the equal lines ends the common text, so it has no line ending there. It may be the empty line that ends the current version already.
        text.truncate(text.len().saturating_sub(last_ending.len()));
    }
    (TextSnapshot::new(&text, TextVersion::default()), blocks)
}

/// Returns `lines` of `text` with their line endings.
fn text_of(text: &TextSnapshot, lines: &Range<LineIndex>) -> String {
    let offset = |line: LineIndex| text.line_start(line).unwrap_or_else(|| text.length());
    text.text_in(offset(lines.start)..offset(lines.end)).map_or_default(String::from)
}

#[cfg(test)]
#[path = "../tests/unit/line_merge.rs"]
mod tests;
