//! The [`TreeSitterDocumentClassifier`] type.

use std::{iter, ops::Range, sync::Arc};

use rustide_text::{ByteOffset, TextChange, TextSnapshot};
use streaming_iterator::StreamingIterator as _;
use tree_sitter::{InputEdit, Node, Parser, Point, QueryCursor, QueryPredicateArg, TextProvider, Tree};

use crate::{Classification, ClassificationUpdate, ClassifiedSpan, DocumentClassifier, Preprocessed, tree_sitter_classifier::ClassifierGrammar};

/// The [`DocumentClassifier`] of a [`crate::TreeSitterClassifier`]: it keeps the document's last syntax tree to parse
/// the next version incrementally, and classifies again only what the edit changed.
pub(crate) struct TreeSitterDocumentClassifier {
    /// The grammar and query.
    grammar: Arc<ClassifierGrammar>,
    /// The parser, set to the grammar once it parses.
    parser: Parser,
    /// The text of the previous call, its syntax tree and how the extension split it.
    previous: Option<(TextSnapshot, Tree, Vec<String>)>,
    /// Where the capture of the previous call that runs to the end of the text (an unclosed block comment) starts, if
    /// there was one: the next call classifies from there to the end, whether the capture stays or goes away.
    extension_start: Option<ByteOffset>,
}

/// The largest text, in bytes, that is parsed again from scratch when its incrementally parsed tree has a syntax error:
/// about 6,000 lines of code, which parse in a few tens of milliseconds. Larger texts keep the incremental tree, whose
/// error recovery may differ from a fresh parse's.
const FRESH_PARSE_LIMIT: usize = 256 * 1024;

impl TreeSitterDocumentClassifier {
    /// Creates a document classifier that has parsed nothing yet.
    pub(crate) fn new(grammar: Arc<ClassifierGrammar>) -> Self {
        Self { grammar, parser: Parser::new(), previous: None, extension_start: None }
    }

    /// Parses `snapshot`, reusing `old_tree` when given, or returns `None` when the parser gave up.
    fn parse(&mut self, snapshot: &TextSnapshot, old_tree: Option<&Tree>) -> Option<Tree> {
        if let Err(error) = self.parser.set_language(&self.grammar.language) {
            tracing::warn!(%error, "a syntax tree grammar could not be loaded");
            return None;
        }
        parse_with(&mut self.parser, snapshot, old_tree)
    }

    /// Parses `snapshot` incrementally from `old_tree`, the tree of `previous_text`, which `change` turned into
    /// `snapshot`, and returns the new tree with the range whose classifications may have changed.
    fn reparse(&mut self, previous_text: &TextSnapshot, mut old_tree: Tree, snapshot: &TextSnapshot, change: TextChange) -> Option<(Tree, Range<ByteOffset>)> {
        old_tree.edit(&input_edit(previous_text, snapshot, change));
        let tree = self.parse(snapshot, Some(&old_tree))?;
        // Where the text does not parse, a tree reused from before can recover from the error differently than a
        // fresh parse, so the colors would depend on the edits that led to the text. A text small enough to parse
        // again quickly is, so it is colored the same however it was typed.
        if tree.root_node().has_error() && snapshot.length().get() <= FRESH_PARSE_LIMIT {
            let fresh = self.parse(snapshot, None)?;
            return Some((fresh, ByteOffset::default()..snapshot.length()));
        }
        // The trees' changed ranges miss a token that grew or shrank (an opened block comment now runs to the next
        // `*/`), so the reach of every token on the edited lines, before and after, is added.
        let edited = whole_lines(snapshot, change.start..change.new_end);
        let edited = edited.start.get()..edited.end.get();
        let changed = tree.changed_ranges(&old_tree).fold(edited.clone(), |union, range| union.start.min(range.start_byte)..union.end.max(range.end_byte));
        let changed = union(union(changed, token_reach(&tree, &edited)), token_reach(&old_tree, &edited));
        let end = ByteOffset::new(changed.end.min(snapshot.length().get()));
        let range = whole_lines(snapshot, ByteOffset::new(changed.start)..end);
        Some((tree, range))
    }

    /// Adds to `captures` the words in `range` that the parser skipped while recovering from syntax errors, as the
    /// language's extension classifies them, where no capture of the query covers them.
    fn add_skipped_words(&self, tree: &Tree, snapshot: &TextSnapshot, range: &Range<ByteOffset>, captures: &mut Vec<Capture>) {
        let Some(extension) = self.grammar.extension.as_ref() else { return };
        let mut cursor = QueryCursor::new();
        cursor.set_byte_range(range.start.get()..range.end.get());
        let mut errors = cursor.captures(&self.grammar.error_query, tree.root_node(), SnapshotText(snapshot));
        let mut walker = tree.walk();
        let mut skipped = Vec::new();
        while let Some((found, capture_index)) = errors.next() {
            let Some(error) = found.captures().get(*capture_index).map(|capture| capture.node) else { continue };
            let mut gap_start = error.start_byte();
            let children = error.children(&mut walker).map(|child| (child.start_byte(), child.end_byte()));
            for (child_start, child_end) in children.chain([(error.end_byte(), error.end_byte())]) {
                let gap = ByteOffset::new(gap_start)..ByteOffset::new(child_start.max(gap_start));
                if let Ok(text) = snapshot.text_in(gap) {
                    for (offset, word) in words(&text) {
                        let start = gap_start.saturating_add(offset);
                        let end = start.saturating_add(word.len());
                        if captures.iter().any(|capture| capture.start < end && capture.end > start) {
                            continue;
                        }
                        if let Some(classification) = extension.classify_skipped_word(word) {
                            skipped.push(Capture { start, end, pattern: usize::MAX, classification });
                        }
                    }
                }
                gap_start = gap_start.max(child_end);
            }
        }
        captures.extend(skipped);
    }

    /// Returns whether `node`, captured as `capture` by the pattern `pattern`, has the ancestors the pattern's
    /// `#has-ancestor?` predicates ask for: `(#has-ancestor? @capture kind ...)` holds when one of the node's ancestors
    /// is of one of the kinds.
    fn meets_ancestor_conditions(&self, pattern: usize, capture: u32, node: Node<'_>) -> bool {
        let predicates = self.grammar.query.general_predicates(pattern);
        predicates.iter().filter(|predicate| &*predicate.operator == "has-ancestor?").all(|predicate| {
            let mut arguments = predicate.args.iter();
            let Some(QueryPredicateArg::Capture(subject)) = arguments.next() else { return false };
            if *subject != capture {
                return true;
            }
            let kinds: Vec<&str> = arguments.filter_map(|argument| if let QueryPredicateArg::String(kind) = argument { Some(&**kind) } else { None }).collect();
            iter::successors(node.parent(), Node::parent).any(|ancestor| kinds.contains(&ancestor.kind()))
        })
    }

    /// Returns `spans` with each replaced by the finer spans the language's extension gives it, if any.
    fn refined(&self, spans: Vec<ClassifiedSpan>, snapshot: &TextSnapshot) -> Vec<ClassifiedSpan> {
        let Some(extension) = self.grammar.extension.as_ref() else { return spans };
        let mut refined = Vec::with_capacity(spans.len());
        for span in spans {
            match snapshot.text_in(span.range.clone()) {
                Ok(text) => extension.refine(&span, &text, &mut refined),
                Err(error) => {
                    tracing::debug!(%error, "a classified span was not on the text's character boundaries");
                    refined.push(span);
                }
            }
        }
        refined
    }

    /// Returns the classified spans of `range` in `tree`, the syntax tree of `snapshot`, and where the capture that runs
    /// to the end of the text starts, if one was found. A pattern with `(#set! extends-to-end)` classifies everything
    /// from the start of its capture to the end of the text, over every other capture.
    fn spans_in(&self, tree: &Tree, snapshot: &TextSnapshot, range: Range<ByteOffset>) -> (Vec<ClassifiedSpan>, Option<ByteOffset>) {
        let mut cursor = QueryCursor::new();
        cursor.set_byte_range(range.start.get()..range.end.get());
        let mut captures: Vec<Capture> = Vec::new();
        let mut to_end: Option<(usize, Classification)> = None;
        let mut matches = cursor.captures(&self.grammar.query, tree.root_node(), SnapshotText(snapshot));
        while let Some((found, capture_index)) = matches.next() {
            let Some(capture) = found.captures().get(*capture_index) else { continue };
            let Some(classification) = usize::try_from(capture.index).ok().and_then(|index| self.grammar.capture_classifications.get(index).copied().flatten())
            else {
                continue;
            };
            let (start, end) = (capture.node.start_byte(), capture.node.end_byte());
            if start >= end || !self.meets_ancestor_conditions(found.pattern_index, capture.index, capture.node) {
                continue;
            }
            if self.grammar.query.property_settings(found.pattern_index).iter().any(|property| &*property.key == "extends-to-end") {
                if to_end.is_none_or(|(earliest, _)| start < earliest) {
                    to_end = Some((start, classification));
                }
                continue;
            }
            captures.push(Capture { start, end, pattern: found.pattern_index, classification });
        }
        self.add_skipped_words(tree, snapshot, &range, &mut captures);
        let Some((extension_start, classification)) = to_end else { return (flatten(captures, range.start.get()..range.end.get()), None) };
        captures.retain(|capture| capture.start < extension_start);
        let mut spans = flatten(captures, range.start.get()..extension_start.max(range.start.get()));
        let start = extension_start.max(range.start.get());
        if start < range.end.get() {
            spans.push(ClassifiedSpan { range: ByteOffset::new(start)..range.end, classification });
        }
        (spans, Some(ByteOffset::new(extension_start)))
    }
}

impl DocumentClassifier for TreeSitterDocumentClassifier {
    fn classify(&mut self, snapshot: &TextSnapshot, change: Option<TextChange>) -> ClassificationUpdate {
        let whole = ByteOffset::default()..snapshot.length();
        let preprocessed = self.grammar.extension.as_ref().map_or_else(Preprocessed::default, |extension| extension.preprocess(snapshot));
        if let Err(error) = self.parser.set_included_ranges(&included_ranges(snapshot, &preprocessed.parsed)) {
            tracing::warn!(?error, "a language's preprocessing gave ranges the parser refused");
        }
        let reparsed = match (self.previous.take(), change) {
            (Some((previous_text, old_tree, shape)), Some(change)) if shape == preprocessed.shape => self.reparse(&previous_text, old_tree, snapshot, change),
            (Some(_) | None, Some(_) | None) => self.parse(snapshot, None).map(|tree| (tree, whole.clone())),
        };
        let Some((tree, mut range)) = reparsed else { return ClassificationUpdate { range: whole, spans: Vec::new() } };
        if let Some(previous_start) = self.extension_start {
            // An edit before the capture's start ends no later than it, so the range already starts before it; an edit
            // after it leaves it where it was.
            range.start = range.start.min(previous_start);
            range.end = snapshot.length();
        }
        let (mut query_spans, mut extension_start) = self.spans_in(&tree, snapshot, range.clone());
        if extension_start.is_some() && range.end < snapshot.length() {
            range.end = snapshot.length();
            (query_spans, extension_start) = self.spans_in(&tree, snapshot, range.clone());
        }
        self.extension_start = extension_start;
        let mut spans = self.refined(query_spans, snapshot);
        spans.extend(
            preprocessed
                .spans
                .iter()
                .filter(|span| span.range.start < range.end && span.range.end > range.start)
                .map(|span| ClassifiedSpan { range: span.range.start.max(range.start)..span.range.end.min(range.end), classification: span.classification }),
        );
        spans.sort_by_key(|span| span.range.start);
        self.previous = Some((snapshot.clone(), tree, preprocessed.shape));
        ClassificationUpdate { range, spans }
    }
}

/// One node a query captured.
#[derive(Debug, Clone, Copy)]
struct Capture {
    /// Where the node starts.
    start: usize,
    /// Where the node ends.
    end: usize,
    /// The query pattern that captured it; lower comes first in the query.
    pattern: usize,
    /// What the capture classifies it as.
    classification: Classification,
}

/// The text of a snapshot, as the query reads it for its predicates.
struct SnapshotText<'snapshot>(&'snapshot TextSnapshot);

impl<'snapshot> TextProvider<&'snapshot [u8]> for SnapshotText<'snapshot> {
    type I = NodeChunks<'snapshot>;

    fn text(&mut self, node: Node<'_>) -> Self::I {
        NodeChunks { snapshot: self.0, position: node.start_byte(), end: node.end_byte() }
    }
}

/// The pieces of a snapshot's text from `position` to `end`.
struct NodeChunks<'snapshot> {
    /// The text.
    snapshot: &'snapshot TextSnapshot,
    /// Where the next piece starts.
    position: usize,
    /// Where the text ends.
    end: usize,
}

impl<'snapshot> Iterator for NodeChunks<'snapshot> {
    type Item = &'snapshot [u8];

    fn next(&mut self) -> Option<Self::Item> {
        if self.position >= self.end {
            return None;
        }
        let (chunk, start) = self.snapshot.chunk_at(ByteOffset::new(self.position))?;
        let chunk_end = start.get().saturating_add(chunk.len()).min(self.end);
        let piece = chunk.as_bytes().get(self.position.saturating_sub(start.get())..chunk_end.saturating_sub(start.get()))?;
        if piece.is_empty() {
            return None;
        }
        self.position = chunk_end;
        Some(piece)
    }
}

/// Parses `snapshot` with `parser`, reusing `old_tree` when given, or returns `None` when the parser gave up.
pub(crate) fn parse_with(parser: &mut Parser, snapshot: &TextSnapshot, old_tree: Option<&Tree>) -> Option<Tree> {
    let mut read = |byte: usize, _: Point| -> &[u8] {
        snapshot.chunk_at(ByteOffset::new(byte)).and_then(|(chunk, start)| chunk.as_bytes().get(byte.saturating_sub(start.get())..)).unwrap_or_default()
    };
    parser.parse_with_options(&mut read, old_tree, None)
}

/// Returns the parser's included ranges for `parsed`: the whole text when it is empty, and otherwise its ranges, or one
/// empty range when every range is empty, so that nothing is parsed.
pub(crate) fn included_ranges(snapshot: &TextSnapshot, parsed: &[Range<ByteOffset>]) -> Vec<tree_sitter::Range> {
    if parsed.is_empty() {
        return Vec::new();
    }
    let ranges: Vec<tree_sitter::Range> = parsed
        .iter()
        .filter(|range| range.start < range.end)
        .map(|range| tree_sitter::Range {
            start_byte: range.start.get(),
            end_byte: range.end.get(),
            start_point: point_of(snapshot, range.start),
            end_point: point_of(snapshot, range.end),
        })
        .collect();
    if ranges.is_empty() {
        let start = Point { row: 0, column: 0 };
        return vec![tree_sitter::Range { start_byte: 0, end_byte: 0, start_point: start, end_point: start }];
    }
    ranges
}

/// Returns the words of `text`, letters, digits and `_`, with the byte offset of each.
fn words(text: &str) -> impl Iterator<Item = (usize, &str)> {
    text.split(|character: char| !(character.is_alphanumeric() || character == '_'))
        .filter(|word| !word.is_empty())
        .map(move |word| (word.as_ptr().addr().saturating_sub(text.as_ptr().addr()), word))
}

/// Returns the tree-sitter edit for `change`, which turned `before` into `after`.
fn input_edit(before: &TextSnapshot, after: &TextSnapshot, change: TextChange) -> InputEdit {
    InputEdit {
        start_byte: change.start.get(),
        old_end_byte: change.old_end.get(),
        new_end_byte: change.new_end.get(),
        start_position: point_of(before, change.start),
        old_end_position: point_of(before, change.old_end),
        new_end_position: point_of(after, change.new_end),
    }
}

/// Returns the range from the start of the first to the end of the last token of `tree` that touches `range`.
fn token_reach(tree: &Tree, range: &Range<usize>) -> Range<usize> {
    let mut reach = range.clone();
    let mut pending = vec![tree.root_node()];
    let mut cursor = tree.walk();
    while let Some(node) = pending.pop() {
        if node.child_count() == 0 {
            reach = union(reach, node.start_byte()..node.end_byte());
            continue;
        }
        pending.extend(node.children(&mut cursor).filter(|child| child.start_byte() <= range.end && child.end_byte() >= range.start));
    }
    reach
}

/// Returns the smallest range that holds both `first` and `second`.
fn union(first: Range<usize>, second: Range<usize>) -> Range<usize> {
    first.start.min(second.start)..first.end.max(second.end)
}

/// Returns the row and byte column of `offset` in `snapshot`. Rows follow the snapshot's line breaks, which count a
/// lone carriage return too; tree-sitter only uses the points for the positions it reports, never to read the text.
fn point_of(snapshot: &TextSnapshot, offset: ByteOffset) -> Point {
    let line = snapshot.line_of(offset);
    let line_start = snapshot.line_start(line).unwrap_or_default();
    Point { row: line.get(), column: offset.get().saturating_sub(line_start.get()) }
}

/// Returns `range` grown to the start of its first line and the end of its last line, so that a classification that
/// depends on a node's whole text is worked out again in full.
fn whole_lines(snapshot: &TextSnapshot, range: Range<ByteOffset>) -> Range<ByteOffset> {
    let first = snapshot.line_of(range.start);
    let last = snapshot.line_of(range.end);
    let start = snapshot.line_start(first).unwrap_or(range.start);
    let end = snapshot.line_end(last).unwrap_or(range.end).max(range.end);
    start..end
}

/// Returns the spans that `captures`, nested or the same as each other as syntax nodes are, give inside `range`: each
/// byte takes the innermost capture covering it, and among captures of the same node the one of the earliest pattern.
fn flatten(mut captures: Vec<Capture>, range: Range<usize>) -> Vec<ClassifiedSpan> {
    // Outer nodes before the nodes inside them, and for the same node the earliest pattern last, so it is on top.
    captures.sort_by(|first, second| first.start.cmp(&second.start).then(second.end.cmp(&first.end)).then(second.pattern.cmp(&first.pattern)));
    let mut spans: Vec<ClassifiedSpan> = Vec::new();
    let mut open: Vec<Capture> = Vec::new();
    let mut position = range.start;
    let mut emit = |start: usize, end: usize, classification: Classification| {
        let (start, end) = (start.max(range.start), end.min(range.end));
        if start < end {
            spans.push(ClassifiedSpan { range: ByteOffset::new(start)..ByteOffset::new(end), classification });
        }
    };
    for capture in captures {
        while let Some(top) = open.last().copied().filter(|top| top.end <= capture.start) {
            emit(position, top.end, top.classification);
            position = position.max(top.end);
            open.pop();
        }
        if let Some(top) = open.last() {
            emit(position, capture.start, top.classification);
        }
        position = position.max(capture.start);
        open.push(capture);
    }
    while let Some(top) = open.pop() {
        emit(position, top.end, top.classification);
        position = position.max(top.end);
    }
    spans
}

#[cfg(test)]
#[path = "../tests/unit/tree_sitter_document_classifier.rs"]
mod tests;
