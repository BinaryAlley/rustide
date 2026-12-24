//! The [`ClassificationMap`] type.

use std::{
    ops::{Range, RangeInclusive},
    sync::Arc,
};

use rustide_syntax::{ClassificationUpdate, ClassifiedSpan};
use rustide_text::{ByteOffset, LineIndex, TextEdit, TextSnapshot};

use crate::line_blocks::{LineBlock, replace_lines};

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
    pub fn spans_on_line(&self, line: LineIndex) -> &[ClassifiedSpan] {
        self.lines_from(line.get()).next().map_or(&[], Vec::as_slice)
    }

    /// Replaces the classifications in `update`'s range with its spans. `snapshot` is the text the map describes, and
    /// the update's offsets count from its start. A span that runs over a line break is split into one span per line,
    /// each ending at its line's end (before the line break).
    pub fn apply_update(&mut self, update: &ClassificationUpdate, snapshot: &TextSnapshot) {
        self.resize(snapshot.line_count());
        let range = update.range.start.min(snapshot.length())..update.range.end.min(snapshot.length());
        let lines = snapshot.line_of(range.start).get()..snapshot.line_of(range.end).get().saturating_add(1);
        let mut spans: Vec<ClassifiedSpan> = self.absolute_spans(lines.clone(), snapshot).into_iter().flat_map(|span| outside(&span, &range)).collect();
        spans.extend(update.spans.iter().filter(|span| span.range.start >= range.start && span.range.end <= range.end).cloned());
        spans.sort_by_key(|span| span.range.start);
        let rebuilt = split_by_line(&spans, lines.clone(), snapshot);
        self.replace([(lines, rebuilt)]);
    }

    /// Moves the classifications along with `edits`, which turned the text `before` into the text `after`; the edits'
    /// ranges refer to `before`, in order. Text no edit touched keeps its classifications. A span an edit cut into
    /// keeps the part that is left; text inserted strictly inside a span becomes part of it, and text inserted at a
    /// span's edge or replacing a whole span has no classification until the next update. Many edits leave what they
    /// leave when they are made one by one from the last to the first, also where one ends at the place the next begins.
    pub fn apply_edits(&mut self, edits: &[TextEdit], before: &TextSnapshot, after: &TextSnapshot) {
        self.follow_edits(edits, before, after, |lines, _, _| lines);
    }

    /// Moves the classifications along with `edits` as [`ClassificationMap::apply_edits`] does, then removes those of
    /// every line of `after` that an edit's new text touches.
    pub(crate) fn apply_edits_clearing_lines(&mut self, edits: &[TextEdit], before: &TextSnapshot, after: &TextSnapshot) {
        self.follow_edits(edits, before, after, |mut lines, first_line, touched| {
            for line in touched.iter().flat_map(Clone::clone) {
                if let Some(spans) = lines.get_mut(line.saturating_sub(first_line)) {
                    spans.clear();
                }
            }
            lines
        });
    }

    /// Moves the classifications along with `edits`, which turned `before` into `after`. The new lines of each group of edits that share lines go through
    /// `finish`, with the number of the first of them and the lines that the new text of each edit touches.
    fn follow_edits(
        &mut self,
        edits: &[TextEdit],
        before: &TextSnapshot,
        after: &TextSnapshot,
        finish: impl Fn(Vec<LineSpans>, usize, &[RangeInclusive<usize>]) -> Vec<LineSpans>,
    ) {
        if self.blocks.is_empty() || edits.is_empty() {
            return;
        }
        self.resize(before.line_count());
        let mut growth = 0_isize;
        let mut changes = Vec::new();
        for group in edits.chunk_by(|edit, next| before.line_of(next.range.start) <= before.line_of(edit.range.end)) {
            let (Some(first), Some(last)) = (group.first(), group.last()) else { continue };
            let old_lines = before.line_of(first.range.start).get()..before.line_of(last.range.end).get().saturating_add(1);
            let new_start = after.line_of(shifted(first.range.start, growth)).get();
            let mut moved_before = growth;
            let touched: Vec<RangeInclusive<usize>> = group
                .iter()
                .map(|edit| {
                    let start = shifted(edit.range.start, moved_before);
                    moved_before = moved_before.saturating_add(growth_of(edit));
                    after.line_of(start).get()..=after.line_of(ByteOffset::new(start.get().saturating_add(edit.text.len()))).get()
                })
                .collect();
            let spans = moved_spans(self.absolute_spans(old_lines.clone(), before), group, &mut growth);
            let old_end = before.line_end(LineIndex::new(old_lines.end.saturating_sub(1))).unwrap_or_else(|| before.length());
            let new_lines = new_start..after.line_of(shifted(old_end, growth)).get().saturating_add(1);
            changes.push((old_lines, finish(split_by_line(&spans, new_lines, after), new_start, &touched)));
        }
        self.replace(changes);
        self.resize(after.line_count());
    }

    /// Puts others in the place of lines, as [`replace_lines`] does.
    fn replace(&mut self, changes: impl IntoIterator<Item = (Range<usize>, Vec<LineSpans>)>) {
        replace_lines(&mut self.blocks, changes);
        let mut next_start = 0_usize;
        self.starts.clear();
        self.starts.extend(self.blocks.iter().map(|block| {
            let start = next_start;
            next_start = next_start.saturating_add(block.0.len());
            start
        }));
    }

    /// Makes it one of `line_count` lines: more get no spans, and of fewer the last ones go.
    fn resize(&mut self, line_count: usize) {
        let known_count = self.starts.last().zip(self.blocks.last()).map_or(0, |(start, block)| start.saturating_add(block.0.len()));
        if known_count != line_count {
            let added = vec![LineSpans::new(); line_count.saturating_sub(known_count)];
            self.replace([(line_count.min(known_count)..known_count, added)]);
        }
    }

    /// Returns the spans of each line from `line` on.
    fn lines_from(&self, line: usize) -> impl Iterator<Item = &LineSpans> {
        let index = self.starts.partition_point(|start| *start <= line).saturating_sub(1);
        let skipped = line.saturating_sub(self.starts.get(index).copied().unwrap_or_default());
        self.blocks.iter().skip(index).flat_map(|block| &block.0).skip(skipped)
    }

    /// Returns the spans of `lines` of `snapshot`, the text it describes, with offsets counted from the text's start.
    fn absolute_spans(&self, lines: Range<usize>, snapshot: &TextSnapshot) -> Vec<ClassifiedSpan> {
        let mut spans = Vec::new();
        for (line, line_spans) in lines.clone().zip(self.lines_from(lines.start)).filter(|(_, line_spans)| !line_spans.is_empty()) {
            let line_start = snapshot.line_start(LineIndex::new(line)).unwrap_or_default().get();
            spans.extend(line_spans.iter().map(|span| ClassifiedSpan {
                range: ByteOffset::new(line_start.saturating_add(span.range.start.get()))..ByteOffset::new(line_start.saturating_add(span.range.end.get())),
                classification: span.classification,
            }));
        }
        spans
    }
}

impl PartialEq for ClassificationMap {
    /// Returns whether the lines have the same spans, whatever blocks they are in.
    fn eq(&self, other: &Self) -> bool {
        self.lines_from(0).eq(other.lines_from(0))
    }
}

impl Eq for ClassificationMap {}

/// The spans of a line, in order, with offsets from its start.
type LineSpans = Vec<ClassifiedSpan>;

/// The spans of some lines that follow each other.
#[derive(Debug, Clone)]
struct SpanBlock(Vec<LineSpans>);

impl LineBlock for SpanBlock {
    type Line = LineSpans;

    fn new(lines: Vec<LineSpans>) -> Self {
        Self(lines)
    }

    fn line_count(&self) -> usize {
        self.0.len()
    }

    fn into_lines(self) -> Vec<LineSpans> {
        self.0
    }
}

/// Returns what is left of `spans`, in order, after `edits`, whose ranges refer to the text the spans were in. `growth` is how many bytes the text grew before
/// the first edit, and after it how many it grew in all. Each edit is compared only with the spans it reaches, so many edits in many spans stay fast.
fn moved_spans(spans: Vec<ClassifiedSpan>, edits: &[TextEdit], growth: &mut isize) -> Vec<ClassifiedSpan> {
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
        let mut pieces = vec![span];
        for edit in remaining.iter().take(reaching).rev() {
            pieces = pieces.into_iter().flat_map(|piece| moved(piece, edit.range.clone(), &edit.text)).collect();
        }
        left.extend(pieces.into_iter().map(|piece| ClassifiedSpan {
            range: shifted(piece.range.start, moved_before)..shifted(piece.range.end, moved_before),
            classification: piece.classification,
        }));
    }
    *growth = edits.iter().map(growth_of).fold(*growth, isize::saturating_add);
    left
}

/// Returns `top`'s spans and the parts of `base`'s spans that no span of `top` covers, in order; both lists are in order
/// and without overlaps.
pub(crate) fn overlay(base: &[ClassifiedSpan], top: &[ClassifiedSpan]) -> Vec<ClassifiedSpan> {
    let mut spans: Vec<ClassifiedSpan> = top.to_vec();
    for span in base {
        let mut pieces = vec![span.clone()];
        for cover in top.iter().filter(|cover| cover.range.start < span.range.end && cover.range.end > span.range.start) {
            pieces = pieces.iter().flat_map(|piece| outside(piece, &cover.range)).collect();
        }
        spans.extend(pieces);
    }
    spans.sort_by_key(|span| span.range.start);
    spans
}

/// Returns the parts of `span` outside `range`.
fn outside(span: &ClassifiedSpan, range: &Range<ByteOffset>) -> Vec<ClassifiedSpan> {
    let before = span.range.start..span.range.end.min(range.start);
    let after = span.range.start.max(range.end)..span.range.end;
    [before, after].into_iter().filter(|part| part.start < part.end).map(|part| ClassifiedSpan { range: part, classification: span.classification }).collect()
}

/// Returns what is left of `span` after the bytes of `replaced` were replaced by `inserted`: the parts outside the
/// replaced range, moved, or the whole span grown or shrunk when the replaced range lies strictly inside it. A line
/// break at the start of `inserted` cuts it there, because a span ends with its line: what an edit before it puts at that
/// place is then at the span's edge.
fn moved(span: ClassifiedSpan, replaced: Range<ByteOffset>, inserted: &str) -> Vec<ClassifiedSpan> {
    let removed = replaced.end.get().saturating_sub(replaced.start.get());
    let growth = to_signed(inserted.len()).saturating_sub(to_signed(removed));
    let classification = span.classification;
    if span.range.end <= replaced.start {
        return vec![span];
    }
    if span.range.start >= replaced.end {
        return vec![ClassifiedSpan { range: shifted(span.range.start, growth)..shifted(span.range.end, growth), classification }];
    }
    if span.range.start < replaced.start && replaced.end < span.range.end {
        let end = shifted(span.range.end, growth);
        if inserted.starts_with(['\n', '\r']) {
            return vec![
                ClassifiedSpan { range: span.range.start..replaced.start, classification },
                ClassifiedSpan { range: replaced.start..end, classification },
            ];
        }
        return vec![ClassifiedSpan { range: span.range.start..end, classification }];
    }
    let left = span.range.start..span.range.end.min(replaced.start);
    let right = shifted(span.range.start.max(replaced.end), growth)..shifted(span.range.end, growth);
    [left, right].into_iter().filter(|part| part.start < part.end).map(|part| ClassifiedSpan { range: part, classification }).collect()
}

/// Returns the spans of each of `lines` of `snapshot`, from `spans` counted from the text's start, each cut at its
/// line's end and counted from its line's start.
fn split_by_line(spans: &[ClassifiedSpan], lines: Range<usize>, snapshot: &TextSnapshot) -> Vec<LineSpans> {
    let mut remaining = spans.iter().peekable();
    lines
        .map(|line| {
            let index = LineIndex::new(line);
            let (Some(start), Some(end)) = (snapshot.line_start(index), snapshot.line_end(index)) else { return Vec::new() };
            while remaining.next_if(|span| span.range.end <= start).is_some() {}
            let mut line_spans = Vec::new();
            for span in remaining.clone().take_while(|span| span.range.start < end) {
                let piece = span.range.start.max(start)..span.range.end.min(end);
                if piece.start < piece.end {
                    let relative = ByteOffset::new(piece.start.get().saturating_sub(start.get()))..ByteOffset::new(piece.end.get().saturating_sub(start.get()));
                    line_spans.push(ClassifiedSpan { range: relative, classification: span.classification });
                }
            }
            line_spans
        })
        .collect()
}

/// Returns `offset` moved by `growth` bytes.
fn shifted(offset: ByteOffset, growth: isize) -> ByteOffset {
    ByteOffset::new(offset.get().saturating_add_signed(growth))
}

/// Returns how many bytes `edit` makes the text longer, negative when it makes it shorter.
fn growth_of(edit: &TextEdit) -> isize {
    to_signed(edit.text.len()).saturating_sub(to_signed(edit.range.end.get().saturating_sub(edit.range.start.get())))
}

/// Returns `count` as a signed count, saturating.
fn to_signed(count: usize) -> isize {
    isize::try_from(count).unwrap_or(isize::MAX)
}

#[cfg(test)]
#[path = "../tests/unit/classification_map.rs"]
mod tests;
