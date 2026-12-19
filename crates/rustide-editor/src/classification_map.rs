//! The [`ClassificationMap`] type.

use std::{mem, ops::Range};

use rustide_syntax::{ClassificationUpdate, ClassifiedSpan};
use rustide_text::{ByteOffset, LineIndex, TextEdit, TextSnapshot};

/// The classified spans of a document's text, which the editor colors it by.
///
/// The spans are kept line by line, with offsets counted from the start of their line, so an edit only moves the
/// spans of the lines it touches, however long the document is.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ClassificationMap {
    /// The spans of each line, in order, with offsets from the line's start.
    lines: Vec<Vec<ClassifiedSpan>>,
}

impl ClassificationMap {
    /// Returns the spans on `line`, in order and not overlapping, with offsets counted from the line's start; none for
    /// a line without classifications or past the last line.
    pub fn spans_on_line(&self, line: LineIndex) -> &[ClassifiedSpan] {
        self.lines.get(line.get()).map_or(&[], Vec::as_slice)
    }

    /// Replaces the classifications in `update`'s range with its spans. `snapshot` is the text the map describes, and
    /// the update's offsets count from its start. A span that runs over a line break is split into one span per line,
    /// each ending at its line's end (before the line break).
    pub fn apply_update(&mut self, update: &ClassificationUpdate, snapshot: &TextSnapshot) {
        self.lines.resize_with(snapshot.line_count(), Vec::new);
        let range = update.range.start.min(snapshot.length())..update.range.end.min(snapshot.length());
        let lines = snapshot.line_of(range.start).get()..snapshot.line_of(range.end).get().saturating_add(1);
        let mut spans: Vec<ClassifiedSpan> = absolute_spans(self.lines.get(lines.clone()).unwrap_or_default(), lines.start, snapshot)
            .into_iter()
            .flat_map(|span| outside(&span, &range))
            .collect();
        spans.extend(update.spans.iter().filter(|span| span.range.start >= range.start && span.range.end <= range.end).cloned());
        spans.sort_by_key(|span| span.range.start);
        let rebuilt = split_by_line(&spans, lines.clone(), snapshot);
        self.lines.splice(lines, rebuilt);
    }

    /// Moves the classifications along with `edits`, which turned the text `before` into the text `after`; the edits'
    /// ranges refer to `before`, in order. Text no edit touched keeps its classifications. A span an edit cut into
    /// keeps the part that is left; text inserted strictly inside a span becomes part of it, and text inserted at a
    /// span's edge or replacing a whole span has no classification until the next update.
    pub fn apply_edits(&mut self, edits: &[TextEdit], before: &TextSnapshot, after: &TextSnapshot) {
        let (Some(first), Some(last)) = (edits.first(), edits.last()) else { return };
        if self.lines.is_empty() {
            return;
        }
        self.lines.resize_with(before.line_count(), Vec::new);
        let first_line = before.line_of(first.range.start).get();
        let old_lines = first_line..before.line_of(last.range.end).get().saturating_add(1);
        let mut untouched = self.lines.get_mut(old_lines.clone()).unwrap_or_default().iter_mut().map(mem::take);
        let mut rebuilt: Vec<Vec<ClassifiedSpan>> = Vec::with_capacity(old_lines.len());
        let mut line = first_line;
        let mut growth = 0_isize;
        for group in edits.chunk_by(|edit, next| before.line_of(next.range.start) <= before.line_of(edit.range.end)) {
            let (Some(group_first), Some(group_last)) = (group.first(), group.last()) else { continue };
            let group_lines = before.line_of(group_first.range.start).get()..before.line_of(group_last.range.end).get().saturating_add(1);
            // The lines between two groups move as they are: their spans count from their own start.
            rebuilt.extend(untouched.by_ref().take(group_lines.start.saturating_sub(line)));
            let old_spans: Vec<Vec<ClassifiedSpan>> = untouched.by_ref().take(group_lines.len()).collect();
            let new_start = after.line_of(shifted(group_first.range.start, growth)).get();
            let spans = moved_spans(absolute_spans(&old_spans, group_lines.start, before), group, &mut growth);
            let old_end = before.line_end(LineIndex::new(group_lines.end.saturating_sub(1))).unwrap_or_else(|| before.length());
            let new_lines = new_start..after.line_of(shifted(old_end, growth)).get().saturating_add(1);
            rebuilt.extend(split_by_line(&spans, new_lines, after));
            line = group_lines.end;
        }
        drop(untouched);
        self.lines.splice(old_lines, rebuilt);
        self.lines.resize_with(after.line_count(), Vec::new);
    }

    /// Moves the classifications along with `edits` as [`ClassificationMap::apply_edits`] does, then removes those of
    /// every line of `after` that an edit's new text touches.
    pub(crate) fn apply_edits_clearing_lines(&mut self, edits: &[TextEdit], before: &TextSnapshot, after: &TextSnapshot) {
        self.apply_edits(edits, before, after);
        let mut growth = 0_isize;
        for edit in edits {
            let start = shifted(edit.range.start, growth);
            let end = ByteOffset::new(start.get().saturating_add(edit.text.len()));
            for line in after.line_of(start).get()..=after.line_of(end).get() {
                if let Some(spans) = self.lines.get_mut(line) {
                    spans.clear();
                }
            }
            growth = growth.saturating_add(growth_of(edit));
        }
    }
}

/// Returns the spans of `lines`, the lines of `snapshot` from `first_line` on, with offsets counted from the text's start.
fn absolute_spans(lines: &[Vec<ClassifiedSpan>], first_line: usize, snapshot: &TextSnapshot) -> Vec<ClassifiedSpan> {
    let mut spans = Vec::new();
    for (index, line_spans) in lines.iter().enumerate().filter(|(_, line_spans)| !line_spans.is_empty()) {
        let line_start = snapshot.line_start(LineIndex::new(first_line.saturating_add(index))).unwrap_or_default().get();
        spans.extend(line_spans.iter().map(|span| ClassifiedSpan {
            range: ByteOffset::new(line_start.saturating_add(span.range.start.get()))..ByteOffset::new(line_start.saturating_add(span.range.end.get())),
            classification: span.classification,
        }));
    }
    spans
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
            pieces = pieces.into_iter().flat_map(|piece| moved(piece, edit.range.clone(), edit.text.len())).collect();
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

/// Returns what is left of `span` after the bytes of `replaced` were replaced by `inserted` bytes: the parts outside
/// the replaced range, moved, or the whole span grown or shrunk when the replaced range lies strictly inside it.
fn moved(span: ClassifiedSpan, replaced: Range<ByteOffset>, inserted: usize) -> Vec<ClassifiedSpan> {
    let removed = replaced.end.get().saturating_sub(replaced.start.get());
    let growth = to_signed(inserted).saturating_sub(to_signed(removed));
    let classification = span.classification;
    if span.range.end <= replaced.start {
        return vec![span];
    }
    if span.range.start >= replaced.end {
        return vec![ClassifiedSpan { range: shifted(span.range.start, growth)..shifted(span.range.end, growth), classification }];
    }
    if span.range.start < replaced.start && replaced.end < span.range.end {
        return vec![ClassifiedSpan { range: span.range.start..shifted(span.range.end, growth), classification }];
    }
    let left = span.range.start..span.range.end.min(replaced.start);
    let right = shifted(span.range.start.max(replaced.end), growth)..shifted(span.range.end, growth);
    [left, right].into_iter().filter(|part| part.start < part.end).map(|part| ClassifiedSpan { range: part, classification }).collect()
}

/// Returns the spans of each of `lines` of `snapshot`, from `spans` counted from the text's start, each cut at its
/// line's end and counted from its line's start.
fn split_by_line(spans: &[ClassifiedSpan], lines: Range<usize>, snapshot: &TextSnapshot) -> Vec<Vec<ClassifiedSpan>> {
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
