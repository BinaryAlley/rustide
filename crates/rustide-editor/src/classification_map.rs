//! The [`ClassificationMap`] type.

use std::{
    ops::Range,
    sync::{Arc, OnceLock},
};

use rustide_syntax::{ClassificationUpdate, ClassifiedSpan};
use rustide_text::{ByteOffset, LineIndex, TextEdit, TextSnapshot, TextVersion};

use crate::{
    VersionedSpan,
    block_brackets::{BlockBrackets, EarlierBrackets, LineEdit},
    bracket_block::BracketBlock,
    colored_spans::colored_spans,
    line_blocks::{LineBlock, replace_lines},
    names_in_edits::follow_by_meaning,
};

/// The most bytes of text a block has whose brackets are looked for when they are needed. Those of more text are looked for in the background (BRACKET-031).
const MOST_TEXT_SEARCHED_AT_ONCE: usize = 128 * 1024;

/// The classified spans of a document's text, which the editor colors it by.
///
/// The spans are kept line by line, with offsets counted from the start of their line, so an edit only moves the
/// spans of the lines it touches, however long the document is.
#[derive(Debug, Clone, Default)]
pub struct ClassificationMap {
    /// The lines in blocks, of which none is empty. There are none until the text is classified.
    blocks: Vec<Arc<SpanBlock>>,
    /// The first line of each block.
    starts: Vec<usize>,
}

impl ClassificationMap {
    /// Returns the spans on `line`, in order and not overlapping, with offsets counted from the line's start; none for
    /// a line without classifications or past the last line.
    pub fn spans_on_line(&self, line: LineIndex) -> &[VersionedSpan] {
        self.lines_from(line.get()).next().map_or(&[], |line_spans| line_spans.spans.as_slice())
    }

    /// Replaces the classifications in `update`'s range with its spans. `snapshot` is the text the map describes and the
    /// update was worked out for. A span that runs over a line break is split into one span per line, each ending at its
    /// line's end (before the line break).
    pub fn apply_update(&mut self, update: &ClassificationUpdate, snapshot: &TextSnapshot) {
        self.apply_moved_update(update, snapshot.version(), snapshot);
    }

    /// Does what [`ClassificationMap::apply_update`] does with an update that was worked out for the text at `version` and
    /// moved to `snapshot`, the text the map describes. Lines that an update for a newer version was about stay as that
    /// left them (AGENTS.md rule 25). A piece that was classified the same before keeps the version it has been so since.
    pub(crate) fn apply_moved_update(&mut self, update: &ClassificationUpdate, version: TextVersion, snapshot: &TextSnapshot) {
        self.resize(snapshot.line_count());
        let range = update.range.start.min(snapshot.length())..update.range.end.min(snapshot.length());
        if range.start >= range.end {
            return;
        }
        let first_line = snapshot.line_of(range.start).get();
        let last_line = snapshot.line_of(range.end);
        // A range that ends where a line starts says nothing about that line.
        let is_last_in_range = last_line.get() == first_line || snapshot.line_start(last_line).is_some_and(|start| start < range.end);
        let lines = first_line..last_line.get().saturating_add(usize::from(is_last_in_range));
        let mut spans: Vec<VersionedSpan> = self.absolute_spans(lines.clone(), snapshot).into_iter().flat_map(|span| outside(&span, &range)).collect();
        let is_inside = |span: &&ClassifiedSpan| span.range.start >= range.start && span.range.end <= range.end;
        let new_spans = update.spans.iter().filter(is_inside);
        spans.extend(new_spans.map(|span| VersionedSpan { range: span.range.clone(), classification: span.classification, version }));
        spans.sort_by_key(|span| span.range.start);
        let mut rebuilt = split_by_line(&spans, lines.clone(), snapshot, version);
        for (line, known) in rebuilt.iter_mut().zip(self.lines_from(first_line)) {
            if known.answered > version {
                line.clone_from(known);
            } else {
                keep_versions(&mut line.spans, &known.spans);
            }
        }
        let blocks = self.block_of_line(lines.start)..self.block_of_line(lines.end.saturating_sub(1)).saturating_add(1);
        let kept = blocks.filter_map(|index| self.kept_brackets(index, snapshot)).collect();
        self.replace([(lines, rebuilt)]);
        self.keep_brackets(kept, snapshot);
    }

    /// Moves the classifications along with `edits`, which turned the text `before` into the text `after`; the edits'
    /// ranges refer to `before`, in order. Text no edit touched keeps its classifications. A span an edit cut into
    /// keeps the part that is left; text inserted strictly inside a span becomes part of it, and text inserted at a
    /// span's edge or replacing a whole span has no classification until the next update. Many edits leave what they
    /// leave when they are made one by one from the last to the first, also where one ends at the place the next begins.
    pub fn apply_edits(&mut self, edits: &[TextEdit], before: &TextSnapshot, after: &TextSnapshot) {
        self.follow_edits(edits, before, after, moved_spans);
    }

    /// Moves the classifications along with `edits` as [`ClassificationMap::apply_edits`] does, with names that keep their
    /// classification as a whole, as [`follow_by_meaning`] says.
    pub(crate) fn apply_edits_by_meaning(&mut self, edits: &[TextEdit], before: &TextSnapshot, after: &TextSnapshot) {
        self.follow_edits(edits, before, after, |spans, group, growth| follow_by_meaning(spans, group, growth, after));
    }

    /// Returns the spans `line` is colored by when this is what the syntax pass says and `semantic` what the semantic pass says, as [`colored_spans`] has them.
    pub(crate) fn colored_with(&self, semantic: &Self, line: LineIndex) -> Vec<ClassifiedSpan> {
        let nothing = SpansOfLine::default();
        let syntax_line = self.lines_from(line.get()).next().unwrap_or(&nothing);
        colored_spans(syntax_line, semantic.lines_from(line.get()).next().unwrap_or(&nothing))
    }

    /// Returns how many blocks of lines there are.
    pub(crate) const fn block_count(&self) -> usize {
        self.blocks.len()
    }

    /// Returns the index of the block that `line` is in, or of the last one for a line behind all of them.
    pub(crate) fn block_of_line(&self, line: usize) -> usize {
        self.starts.partition_point(|start| *start <= line).saturating_sub(1)
    }

    /// Returns the brackets of the block with the index `index`, or `None` when there is no such block or they are not known yet. `snapshot` is the text the
    /// map describes. The brackets of a block are looked for once, when they are needed first; an edit makes new blocks of the lines it touches. In a block
    /// with much text, only [`ClassificationMap::find_brackets`] looks for them, and until then they are those from before the last edits.
    pub(crate) fn brackets_of_block(&self, index: usize, snapshot: &TextSnapshot) -> Option<BlockBrackets<'_>> {
        let (block, first_line) = (self.blocks.get(index)?, *self.starts.get(index)?);
        if block.brackets.get().is_none() && self.has_much_text(index, snapshot) {
            return block.earlier.as_ref().map(|earlier| earlier.brackets_from(first_line));
        }
        Some(BlockBrackets { first_line, found: block.found_brackets(first_line, snapshot), edits: &[] })
    }

    /// Looks for the brackets in all blocks where this was not done yet, for a background thread to do so when these are many. Copies of the map have them then
    /// too, as far as they share the blocks.
    pub(crate) fn find_brackets(&mut self, snapshot: &TextSnapshot) {
        for (block, first_line) in self.blocks.iter_mut().zip(&self.starts) {
            block.found_brackets(*first_line, snapshot);
            if let Some(own) = Arc::get_mut(block) {
                own.earlier = None;
            }
        }
    }

    /// Returns whether there are blocks whose brackets only [`ClassificationMap::find_brackets`] looks for, and it did not yet.
    pub(crate) fn has_brackets_to_find(&self, snapshot: &TextSnapshot) -> bool {
        self.blocks.iter().enumerate().any(|(index, block)| block.brackets.get().is_none() && self.has_much_text(index, snapshot))
    }

    /// Returns whether the block with the index `index` has too much text of `snapshot` to look for its brackets at once.
    fn has_much_text(&self, index: usize, snapshot: &TextSnapshot) -> bool {
        let (Some(first_line), Some(block)) = (self.starts.get(index), self.blocks.get(index)) else { return false };
        let start_of = |line: usize| snapshot.line_start(LineIndex::new(line)).unwrap_or_else(|| snapshot.length()).get();
        start_of(first_line.saturating_add(block.lines.len())).saturating_sub(start_of(*first_line)) > MOST_TEXT_SEARCHED_AT_ONCE
    }

    /// Returns what is known of the brackets of the block with the index `index`, to keep it for the block that comes in its place, when the block has much
    /// text.
    fn kept_brackets(&self, index: usize, snapshot: &TextSnapshot) -> Option<KeptBrackets> {
        let (block, first_line) = (self.blocks.get(index)?, *self.starts.get(index)?);
        if !self.has_much_text(index, snapshot) {
            return None;
        }
        let brackets = block.brackets.get().map(|found| EarlierBrackets::new(Arc::clone(found))).or_else(|| block.earlier.clone())?;
        Some(KeptBrackets { index, first_line, line_count: block.lines.len(), brackets })
    }

    /// Returns what is known of the brackets of the blocks with much text that `edits` reach, which turn `before` into `after`, moved along with them. There is
    /// nothing for edits that change which lines there are: what they touch has no brackets until the next update.
    fn brackets_moved_by(&self, edits: &[TextEdit], before: &TextSnapshot, after: &TextSnapshot) -> Vec<KeptBrackets> {
        let is_in_line = |edit: &TextEdit| before.line_of(edit.range.start) == before.line_of(edit.range.end) && !edit.text.contains(['\n', '\r']);
        if before.line_count() != after.line_count() || !edits.iter().all(is_in_line) {
            return Vec::new();
        }
        let mut kept: Vec<KeptBrackets> = Vec::new();
        // From the last edit to the first, the text before each is still as it was when its place was given.
        for edit in edits.iter().rev() {
            let line = before.line_of(edit.range.start);
            let index = self.block_of_line(line.get());
            if kept.last().is_none_or(|last| last.index != index) {
                let Some(brackets) = self.kept_brackets(index, before) else { continue };
                kept.push(brackets);
            }
            let line_start = before.line_start(line).unwrap_or_default().get();
            let in_line = |offset: ByteOffset| offset.get().saturating_sub(line_start);
            if let Some(last) = kept.last_mut() {
                let range = in_line(edit.range.start)..in_line(edit.range.end);
                last.brackets.follow(LineEdit { line: line.get().saturating_sub(last.first_line), range, inserted: edit.text.len() });
            }
        }
        kept
    }

    /// Gives the blocks that came in the place of others with much text what was `kept` of the brackets of these, where they have the same lines.
    fn keep_brackets(&mut self, kept: Vec<KeptBrackets>, snapshot: &TextSnapshot) {
        for KeptBrackets { index, first_line, line_count, brackets } in kept {
            let is_same = self.starts.get(index) == Some(&first_line) && self.blocks.get(index).is_some_and(|block| block.lines.len() == line_count);
            if is_same
                && self.has_much_text(index, snapshot)
                && let Some(block) = self.blocks.get_mut(index).and_then(Arc::get_mut)
            {
                block.earlier = Some(brackets);
            }
        }
    }

    /// Moves the classifications along with `edits`, which turned `before` into `after`. `follow` moves the spans of each group of edits that share lines,
    /// given how many bytes the text grew before the group, to which it adds how many it grew by the group.
    fn follow_edits(
        &mut self,
        edits: &[TextEdit],
        before: &TextSnapshot,
        after: &TextSnapshot,
        follow: impl Fn(Vec<VersionedSpan>, &[TextEdit], &mut isize) -> Vec<VersionedSpan>,
    ) {
        if self.blocks.is_empty() || edits.is_empty() {
            return;
        }
        self.resize(before.line_count());
        let kept = self.brackets_moved_by(edits, before, after);
        let mut growth = 0_isize;
        let mut changes = Vec::new();
        for group in edits.chunk_by(|edit, next| before.line_of(next.range.start) <= before.line_of(edit.range.end)) {
            let (Some(first), Some(last)) = (group.first(), group.last()) else { continue };
            let old_lines = before.line_of(first.range.start).get()..before.line_of(last.range.end).get().saturating_add(1);
            let new_start = after.line_of(shifted(first.range.start, growth)).get();
            let answered = self.lines_from(old_lines.start).take(old_lines.len()).map(|line| line.answered).max().unwrap_or_default();
            let spans = follow(self.absolute_spans(old_lines.clone(), before), group, &mut growth);
            let old_end = before.line_end(LineIndex::new(old_lines.end.saturating_sub(1))).unwrap_or_else(|| before.length());
            let new_lines = new_start..after.line_of(shifted(old_end, growth)).get().saturating_add(1);
            changes.push((old_lines, split_by_line(&spans, new_lines, after, answered)));
        }
        self.replace(changes);
        self.resize(after.line_count());
        self.keep_brackets(kept, after);
    }

    /// Puts others in the place of lines, as [`replace_lines`] does.
    fn replace(&mut self, changes: impl IntoIterator<Item = (Range<usize>, Vec<SpansOfLine>)>) {
        replace_lines(&mut self.blocks, changes);
        let mut next_start = 0_usize;
        self.starts.clear();
        self.starts.extend(self.blocks.iter().map(|block| {
            let start = next_start;
            next_start = next_start.saturating_add(block.lines.len());
            start
        }));
    }

    /// Makes it one of `line_count` lines: more get no spans, and of fewer the last ones go.
    fn resize(&mut self, line_count: usize) {
        let known_count = self.starts.last().zip(self.blocks.last()).map_or(0, |(start, block)| start.saturating_add(block.lines.len()));
        if known_count != line_count {
            let added = vec![SpansOfLine::default(); line_count.saturating_sub(known_count)];
            self.replace([(line_count.min(known_count)..known_count, added)]);
        }
    }

    /// Returns the spans of each line from `line` on.
    fn lines_from(&self, line: usize) -> impl Iterator<Item = &SpansOfLine> {
        let index = self.block_of_line(line);
        let skipped = line.saturating_sub(self.starts.get(index).copied().unwrap_or_default());
        self.blocks.iter().skip(index).flat_map(|block| &block.lines).skip(skipped)
    }

    /// Returns the spans of `lines` of `snapshot`, the text it describes, with offsets counted from the text's start.
    fn absolute_spans(&self, lines: Range<usize>, snapshot: &TextSnapshot) -> Vec<VersionedSpan> {
        let mut spans = Vec::new();
        for (line, line_spans) in lines.clone().zip(self.lines_from(lines.start)).filter(|(_, line_spans)| !line_spans.spans.is_empty()) {
            let line_start = snapshot.line_start(LineIndex::new(line)).unwrap_or_default().get();
            let from_text_start = |offset: ByteOffset| ByteOffset::new(line_start.saturating_add(offset.get()));
            spans.extend(line_spans.spans.iter().map(|span| span.at(from_text_start(span.range.start)..from_text_start(span.range.end))));
        }
        spans
    }
}

impl PartialEq for ClassificationMap {
    /// Returns whether the lines have the same spans, whatever blocks they are in and whichever versions they are from.
    fn eq(&self, other: &Self) -> bool {
        self.lines_from(0).eq(other.lines_from(0))
    }
}

impl Eq for ClassificationMap {}

/// What a pass says about a line.
#[derive(Debug, Clone, Default)]
pub(crate) struct SpansOfLine {
    /// The spans, in order, with offsets from the line's start.
    pub(crate) spans: Vec<VersionedSpan>,
    /// The newest version that an update about the line was worked out for, or the first version before there was one.
    pub(crate) answered: TextVersion,
}

impl PartialEq for SpansOfLine {
    /// Returns whether both have the same spans, whichever versions they are from.
    fn eq(&self, other: &Self) -> bool {
        let said = |span: &VersionedSpan| (span.range.clone(), span.classification);
        self.spans.iter().map(said).eq(other.spans.iter().map(said))
    }
}

/// What is known of the brackets of a block that others come in the place of.
#[derive(Debug)]
struct KeptBrackets {
    /// The index of the block.
    index: usize,
    /// Its first line.
    first_line: usize,
    /// How many lines it has.
    line_count: usize,
    /// The brackets.
    brackets: EarlierBrackets,
}

/// The spans of some lines that follow each other.
#[derive(Debug, Clone)]
struct SpanBlock {
    /// The spans of each line.
    lines: Vec<SpansOfLine>,
    /// The brackets of the lines, once they were looked for. They stay right as long as the block is there, because an edit of a line and every update about
    /// it make a new one.
    brackets: OnceLock<Arc<BracketBlock>>,
    /// The brackets that these lines had before the last edits and updates, when they have much text.
    earlier: Option<EarlierBrackets>,
}

impl SpanBlock {
    /// Returns the brackets of the lines, which begin with `first_line` of `snapshot`, and looks for them when this was not done yet.
    fn found_brackets(&self, first_line: usize, snapshot: &TextSnapshot) -> &BracketBlock {
        self.brackets.get_or_init(|| Arc::new(BracketBlock::new(&self.lines, first_line, snapshot)))
    }
}

impl LineBlock for SpanBlock {
    type Line = SpansOfLine;

    fn new(lines: Vec<SpansOfLine>) -> Self {
        Self { lines, brackets: OnceLock::new(), earlier: None }
    }

    fn line_count(&self) -> usize {
        self.lines.len()
    }

    fn into_lines(self) -> Vec<SpansOfLine> {
        self.lines
    }
}

/// Returns what is left of `spans`, in order, after `edits`, whose ranges refer to the text the spans were in. `growth` is how many bytes the text grew before
/// the first edit, and after it how many it grew in all. Each edit is compared only with the spans it reaches, so many edits in many spans stay fast.
pub(crate) fn moved_spans(spans: Vec<VersionedSpan>, edits: &[TextEdit], growth: &mut isize) -> Vec<VersionedSpan> {
    let mut remaining = edits;
    let mut moved_before = *growth;
    let mut left = Vec::with_capacity(spans.len());
    for span in spans {
        while let Some((edit, rest)) = remaining.split_first().filter(|(edit, _)| edit.range.end <= span.range.start) {
            moved_before = moved_before.saturating_add(growth_of(edit));
            remaining = rest;
        }
        // From the last edit to the first, every edit still finds the text before it where its range says, and text inserted where a deletion ends is inside
        // the span.
        let reaching = remaining.partition_point(|edit| edit.range.start < span.range.end);
        if reaching == 0 {
            left.push(span.at(shifted(span.range.start, moved_before)..shifted(span.range.end, moved_before)));
            continue;
        }
        let mut pieces = vec![span];
        for edit in remaining.iter().take(reaching).rev() {
            pieces = pieces.into_iter().flat_map(|piece| moved(piece, edit.range.clone(), &edit.text)).collect();
        }
        left.extend(pieces.into_iter().map(|piece| piece.at(shifted(piece.range.start, moved_before)..shifted(piece.range.end, moved_before))));
    }
    *growth = edits.iter().map(growth_of).fold(*growth, isize::saturating_add);
    left
}

/// Gives each of `spans` the version of the span of `known` that says the same of all of its text, if there is one. Both are of one line and in order.
fn keep_versions(spans: &mut [VersionedSpan], known: &[VersionedSpan]) {
    let mut remaining = known;
    for span in spans {
        while let Some((_, rest)) = remaining.split_first().filter(|(first, _)| first.range.end <= span.range.start) {
            remaining = rest;
        }
        let covering = remaining.first().filter(|first| first.range.start <= span.range.start && span.range.end <= first.range.end);
        if let Some(same) = covering.filter(|first| first.classification == span.classification) {
            span.version = same.version;
        }
    }
}

/// Returns the parts of `span` outside `range`.
fn outside(span: &VersionedSpan, range: &Range<ByteOffset>) -> impl Iterator<Item = VersionedSpan> + use<> {
    let before = span.range.start..span.range.end.min(range.start);
    let after = span.range.start.max(range.end)..span.range.end;
    [before, after].map(|part| span.at(part)).into_iter().filter(|part| part.range.start < part.range.end)
}

/// Returns what is left of `span` after the bytes of `replaced` were replaced by `inserted`: the parts outside the
/// replaced range, moved, or the whole span grown or shrunk when the replaced range lies strictly inside it. A line
/// break at the start of `inserted` cuts it there, because a span ends with its line: what an edit before it puts at that
/// place is then at the span's edge.
fn moved(span: VersionedSpan, replaced: Range<ByteOffset>, inserted: &str) -> Vec<VersionedSpan> {
    let removed = replaced.end.get().saturating_sub(replaced.start.get());
    let growth = to_signed(inserted.len()).saturating_sub(to_signed(removed));
    if span.range.end <= replaced.start {
        return vec![span];
    }
    if span.range.start >= replaced.end {
        return vec![span.at(shifted(span.range.start, growth)..shifted(span.range.end, growth))];
    }
    if span.range.start < replaced.start && replaced.end < span.range.end {
        let end = shifted(span.range.end, growth);
        if inserted.starts_with(['\n', '\r']) {
            return vec![span.at(span.range.start..replaced.start), span.at(replaced.start..end)];
        }
        return vec![span.at(span.range.start..end)];
    }
    let left = span.range.start..span.range.end.min(replaced.start);
    let right = shifted(span.range.start.max(replaced.end), growth)..shifted(span.range.end, growth);
    [left, right].into_iter().filter(|part| part.start < part.end).map(|part| span.at(part)).collect()
}

/// Returns the spans of each of `lines` of `snapshot`, from `spans` counted from the text's start, each cut at its
/// line's end and counted from its line's start. `answered` is the version of the newest update about them.
fn split_by_line(spans: &[VersionedSpan], lines: Range<usize>, snapshot: &TextSnapshot, answered: TextVersion) -> Vec<SpansOfLine> {
    let mut remaining = spans.iter().peekable();
    lines
        .map(|line| {
            let index = LineIndex::new(line);
            let (Some(start), Some(end)) = (snapshot.line_start(index), snapshot.line_end(index)) else { return SpansOfLine::default() };
            while remaining.next_if(|span| span.range.end <= start).is_some() {}
            let mut line_spans = Vec::new();
            for span in remaining.clone().take_while(|span| span.range.start < end) {
                let piece = span.range.start.max(start)..span.range.end.min(end);
                if piece.start < piece.end {
                    let relative = ByteOffset::new(piece.start.get().saturating_sub(start.get()))..ByteOffset::new(piece.end.get().saturating_sub(start.get()));
                    line_spans.push(span.at(relative));
                }
            }
            SpansOfLine { spans: line_spans, answered }
        })
        .collect()
}

/// Returns `offset` moved by `growth` bytes.
pub(crate) fn shifted(offset: ByteOffset, growth: isize) -> ByteOffset {
    ByteOffset::new(offset.get().saturating_add_signed(growth))
}

/// Returns how many bytes `edit` makes the text longer, negative when it makes it shorter.
pub(crate) fn growth_of(edit: &TextEdit) -> isize {
    to_signed(edit.text.len()).saturating_sub(to_signed(edit.range.end.get().saturating_sub(edit.range.start.get())))
}

/// Returns `count` as a signed count, saturating.
fn to_signed(count: usize) -> isize {
    isize::try_from(count).unwrap_or(isize::MAX)
}

#[cfg(test)]
#[path = "../tests/unit/classification_map.rs"]
mod tests;
