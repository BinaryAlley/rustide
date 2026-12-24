//! What a line is colored by, of what the syntax pass and the semantic pass say about it.

use std::ops::Range;

use rustide_syntax::ClassifiedSpan;
use rustide_text::ByteOffset;

use crate::{VersionedSpan, classification_family::ClassificationFamily, classification_map::SpansOfLine};

/// Returns the spans a line is colored by, in order and not overlapping: those of the `semantic` pass, except where an edit made something else of the text
/// since, and the parts of those of the `syntax` pass that they leave free (SYNTAX-003, SYNTAX-004).
///
/// Nothing of the semantic pass is dropped for that, so its colors are there again when the edit is taken back. The time this takes grows with the spans of
/// the line only.
pub(crate) fn colored_spans(syntax: &SpansOfLine, semantic: &SpansOfLine) -> Vec<ClassifiedSpan> {
    let mut shown = Vec::with_capacity(syntax.spans.len().saturating_add(semantic.spans.len()));
    let mut below = syntax.spans.as_slice();
    for span in &semantic.spans {
        while let Some((_, rest)) = below.split_first().filter(|(first, _)| first.range.end <= span.range.start) {
            below = rest;
        }
        let overlapped = below.iter().take_while(|under| under.range.start < span.range.end);
        let family = ClassificationFamily::of(span.classification);
        if family.is_known_to_syntax() && syntax.answered > span.version {
            let confirming = overlapped.filter(|under| ClassificationFamily::of(under.classification) == family);
            for under in confirming {
                push(&mut shown, span, under.range.start.max(span.range.start)..under.range.end.min(span.range.end));
            }
        } else {
            let mut free_from = span.range.start;
            for under in overlapped.filter(|under| takes_the_place_of(under, span, family)) {
                push(&mut shown, span, free_from..under.range.start);
                free_from = under.range.end;
            }
            push(&mut shown, span, free_from..span.range.end);
        }
    }
    overlay(&syntax.spans, shown)
}

/// Returns whether an edit made what the syntax pass says with `under` of the text of `span`, a span of the semantic pass of the family `family`: something
/// else than a name, which it was not yet for the text that the semantic pass saw.
fn takes_the_place_of(under: &VersionedSpan, span: &VersionedSpan, family: ClassificationFamily) -> bool {
    let family_under = ClassificationFamily::of(under.classification);
    under.version > span.version && family_under != ClassificationFamily::Name && family_under != family
}

/// Returns `top` and the parts of `base` that it does not cover, in order; both are in order and without overlaps.
fn overlay(base: &[VersionedSpan], top: Vec<ClassifiedSpan>) -> Vec<ClassifiedSpan> {
    let mut spans = Vec::with_capacity(base.len().saturating_add(top.len()));
    let mut covers = top.into_iter().peekable();
    for span in base {
        let mut free_from = span.range.start;
        while let Some(cover) = covers.next_if(|cover| cover.range.end <= span.range.end) {
            push(&mut spans, span, free_from..cover.range.start);
            free_from = free_from.max(cover.range.end);
            spans.push(cover);
        }
        let free_until = covers.peek().map_or(span.range.end, |cover| cover.range.start.min(span.range.end));
        push(&mut spans, span, free_from..free_until);
    }
    spans.extend(covers);
    spans
}

/// Adds the part of `span` at `range` to `spans`, unless it is empty.
fn push(spans: &mut Vec<ClassifiedSpan>, span: &VersionedSpan, range: Range<ByteOffset>) {
    if range.start < range.end {
        spans.push(span.classified_at(range));
    }
}

#[cfg(test)]
#[path = "../tests/unit/colored_spans.rs"]
mod tests;
