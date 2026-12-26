//! The selection of a comparison that shows both texts in one editor (COMPARE-053). Each text keeps a selection of its own, and both together are what is seen
//! as selected: an end in one text is, for the other, the place between its lines where that end is.

use std::ops::Range;

use gpui::Context;
use rustide_editor::Selection;
use rustide_text::{ByteOffset, ComparedSide, LineIndex, TextComparison, TextPosition};

use crate::{ComparisonDocument, comparison_modes::ComparisonMode};

/// An end of the selection: a place in the text on a side.
type SelectionEnd = (ComparedSide, ByteOffset);

/// The selection as it was put into both texts last.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct JoinedSelection {
    /// Where it began.
    anchor: SelectionEnd,
    /// The selection of each text, the left one first.
    put: [Selection; 2],
}

/// A selection with removed lines and lines of the right text. It can be copied, but nothing can be typed over it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MixedSelection {
    /// Both texts and how their lines belong together.
    comparison: TextComparison,
    /// What is selected of each text, the left one first.
    ranges: [Range<ByteOffset>; 2],
}

impl MixedSelection {
    /// Returns the selected text as it is seen, from the top to the bottom.
    pub(crate) fn to_text(&self) -> String {
        let [left, right] = &self.ranges;
        let first_row = |side: ComparedSide, range: &Range<ByteOffset>| {
            self.comparison.joined_row_of(side, self.comparison.text(side).line_of(range.start)).unwrap_or_default()
        };
        let mut text = String::new();
        for index in first_row(ComparedSide::Left, left).min(first_row(ComparedSide::Right, right))..self.comparison.joined_row_count() {
            let Some(row) = self.comparison.joined_row(index) else { break };
            // An equal line is that of the right text.
            let part = match (row.left, row.right) {
                (_, Some(line)) => self.selected_part(ComparedSide::Right, line, right),
                (Some(line), None) => self.selected_part(ComparedSide::Left, line, left),
                (None, None) => None,
            };
            let is_below = |side: ComparedSide, range: &Range<ByteOffset>| {
                let end_line = self.comparison.text(side).line_of(range.end);
                self.comparison.joined_row_of(side, end_line).is_none_or(|last| last < index)
            };
            match part {
                Some(part) => {
                    if !text.is_empty() && !text.ends_with(['\n', '\r']) {
                        text.push('\n');
                    }
                    text.push_str(&part);
                }
                None if is_below(ComparedSide::Left, left) && is_below(ComparedSide::Right, right) => break,
                None => {}
            }
        }
        text
    }

    /// Returns what `range` has of `line` of the text on `side`, with the end of the line, or `None` when it has nothing of it.
    fn selected_part(&self, side: ComparedSide, line: LineIndex, range: &Range<ByteOffset>) -> Option<String> {
        let snapshot = self.comparison.text(side);
        let next_start = snapshot.line_start(LineIndex::new(line.get().saturating_add(1))).unwrap_or_else(|| snapshot.length());
        let part = snapshot.line_start(line)?.max(range.start)..next_start.min(range.end);
        if part.start >= part.end {
            return None;
        }
        snapshot.text_in(part).ok().map(std::borrow::Cow::into_owned)
    }
}

impl ComparisonDocument {
    /// Brings the selections of both texts together after that of the one on `changed` may have changed, while both are in one editor. A caret that comes to
    /// an equal line goes on in the right text, which can be edited.
    pub(crate) fn follow_joined_selection(&mut self, changed: ComparedSide, context: &mut Context<'_, Self>) {
        let known = self.joined_selection.take();
        let Some((comparison, own)) = self.selections(context).filter(|_| self.mode == ComparisonMode::Inline) else {
            if known.is_some() {
                self.set_mixed_selection(None, context);
            }
            return;
        };
        if known.is_some_and(|joined| selection_on(joined.put, changed) == selection_on(own, changed)) {
            self.joined_selection = known;
            return;
        }
        let selection = selection_on(own, changed);
        let went_on = known.filter(|joined| !selection.is_empty() && selection_on(joined.put, changed).anchor == selection.anchor);
        let head = in_shown_text(&comparison, (changed, selection.head));
        let anchor =
            if selection.is_empty() { head } else { went_on.map_or_else(|| in_shown_text(&comparison, (changed, selection.anchor)), |joined| joined.anchor) };
        let put = [ComparedSide::Left, ComparedSide::Right].map(|side| Selection::new(place_in(&comparison, anchor, side), place_in(&comparison, head, side)));
        let (keyboard_side, _) = head;
        for side in [ComparedSide::Left, ComparedSide::Right] {
            let wanted = selection_on(put, side);
            if wanted != selection_on(own, side) || keyboard_side != self.keyboard_side() {
                self.editor(side).clone().update(context, |view, editor_context| {
                    if let Ok(model) = view.model_mut() {
                        model.set_selection(wanted);
                    }
                    editor_context.notify();
                });
            }
        }
        self.give_keyboard(keyboard_side);
        self.joined_selection = Some(JoinedSelection { anchor, put });
        let [left, right] = put.map(|part| part.range());
        let is_mixed = has_removed_lines(&comparison, &left) && (keyboard_side == ComparedSide::Right || !right.is_empty());
        let mixed = is_mixed.then(|| MixedSelection { comparison, ranges: [left, right] });
        self.set_mixed_selection(mixed.as_ref(), context);
    }

    /// Returns the differences and the selection of each text, the left one first, unless there are several carets in the one with the keyboard.
    fn selections(&self, context: &Context<'_, Self>) -> Option<(TextComparison, [Selection; 2])> {
        let comparison = self.comparison(context)?;
        let [left, right] = [ComparedSide::Left, ComparedSide::Right].map(|side| {
            let model = self.editor(side).read(context).model()?;
            (side != self.keyboard_side() || model.selections().is_single()).then(|| model.selection())
        });
        Some((comparison, [left?, right?]))
    }

    /// Lets both editors know the selection that has lines of both texts, if there is one.
    fn set_mixed_selection(&self, mixed: Option<&MixedSelection>, context: &mut Context<'_, Self>) {
        for side in [ComparedSide::Left, ComparedSide::Right] {
            let known = mixed.cloned();
            self.editor(side).clone().update(context, |view, _| view.set_mixed_selection(known));
        }
    }
}

/// Returns the one of `selections` that is on `side`.
const fn selection_on(selections: [Selection; 2], side: ComparedSide) -> Selection {
    let [left, right] = selections;
    match side {
        ComparedSide::Left => left,
        ComparedSide::Right => right,
    }
}

/// Returns `end` in the text whose line is shown there: an equal line is that of the right text.
fn in_shown_text(comparison: &TextComparison, end: SelectionEnd) -> SelectionEnd {
    let (side, offset) = end;
    if side == ComparedSide::Left && !comparison.is_changed(side, comparison.text(side).line_of(offset)) {
        return (ComparedSide::Right, place_in(comparison, end, ComparedSide::Right));
    }
    end
}

/// Returns where `end` is in the text on `side`: at the same place of an equal line, and otherwise between the lines above it and those below it.
fn place_in(comparison: &TextComparison, end: SelectionEnd, side: ComparedSide) -> ByteOffset {
    let (own_side, offset) = end;
    if own_side == side {
        return offset;
    }
    let (own, other) = (comparison.text(own_side), comparison.text(side));
    let position = own.position_of(offset);
    let row = comparison.row_of(own_side, position.line).unwrap_or_else(|| comparison.row_count());
    if let Some(equal) = comparison.row(row).filter(|found| found.is_equal) {
        let line = match side {
            ComparedSide::Left => equal.left,
            ComparedSide::Right => equal.right,
        };
        return line.map_or_else(|| other.length(), |line| other.offset_of(TextPosition { line, ..position }));
    }
    let Some(difference) = comparison.difference(comparison.first_difference_after(row)) else { return other.length() };
    // The removed lines are above the added ones.
    let below = match side {
        ComparedSide::Left => difference.left_lines.end,
        ComparedSide::Right => difference.right_lines.start,
    };
    other.line_start(below).unwrap_or_else(|| other.length())
}

/// Returns whether some of `range` of the left text is in removed lines.
fn has_removed_lines(comparison: &TextComparison, range: &Range<ByteOffset>) -> bool {
    let text = comparison.text(ComparedSide::Left);
    let row = comparison.row_of(ComparedSide::Left, text.line_of(range.start)).unwrap_or_default();
    let first = comparison.first_difference_with_lines(ComparedSide::Left, comparison.first_difference_after(row));
    let first_start = first.and_then(|index| comparison.difference(index)).and_then(|difference| text.line_start(difference.left_lines.start));
    !range.is_empty() && first_start.is_some_and(|start| start < range.end)
}
