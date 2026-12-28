//! The selection of a comparison that shows both texts in one editor (COMPARE-053). Each text keeps a selection of its own, and both together are what is seen
//! as selected: an end in one text is, for the other, the place between its lines where that end is.

use std::{ops::Range, rc::Rc};

use gpui::{App, Context, Pixels, Point};
use rustide_editor::{DisplayRow, RowArrangement, Selection, SelectionMode, offset_at_visual_column};
use rustide_text::{ByteOffset, ComparedRow, ComparedSide, LineIndex, TextComparison, TextPosition};
use rustide_user_interface::{JoinedText, SelectInJoinedText, TextSurface as _, TextSurfaceHandle};

use crate::{
    ComparisonDocument, EditorView,
    comparison_modes::ComparisonMode,
    editor_commands::{CaretAction, CaretTarget},
    editor_navigation::NavigationReport,
};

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

/// A caret that goes from the text of one editor into the other one, while both texts are in one editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LeavingCaret {
    /// Whether the selection goes along.
    mode: SelectionMode,
    /// Where it goes in the other text.
    head: ByteOffset,
    /// The visual column that it keeps.
    goal: usize,
}

impl EditorView {
    /// Moves the caret as `action` says when it goes up or down through the rows of both texts in one editor and there comes to another line than in this text
    /// alone (COMPARE-053). A page is `page` rows. Returns whether it did.
    pub(crate) fn move_in_joined_rows(&mut self, action: CaretAction, page: usize, context: &mut Context<'_, Self>) -> bool {
        let mode = if matches!(action, CaretAction::Move(_)) { SelectionMode::Move } else { SelectionMode::Extend };
        let (CaretAction::Move(target) | CaretAction::Select(target)) = action else { return false };
        let page = isize::try_from(page).unwrap_or(isize::MAX);
        let distances = [(CaretTarget::Up, -1), (CaretTarget::Down, 1), (CaretTarget::PageUp, -page), (CaretTarget::PageDown, page)];
        let distance = distances.into_iter().find(|(known, _)| *known == target).map(|(_, distance)| distance);
        let Some((side, line, goal)) = distance.and_then(|rows| self.joined_target(rows)) else { return false };
        self.go_in_joined_rows(mode, (side, line, goal), Some(goal), context);
        true
    }

    /// Extends the selection to the text at `position` when both texts are in one editor and a line of the other one is there. Returns whether it did.
    pub(crate) fn extend_into_other_text(&mut self, position: Point<Pixels>, context: &mut Context<'_, Self>) -> bool {
        let Some((side, line, column)) = self.other_text_at(position) else { return false };
        self.go_in_joined_rows(SelectionMode::Extend, (side, line, column), None, context);
        true
    }

    /// Returns the line that is `distance` rows below the caret, with its side and the column that the caret keeps, unless the caret gets there in this text
    /// alone too.
    fn joined_target(&self, distance: isize) -> Option<(ComparedSide, LineIndex, usize)> {
        let model = self.model().filter(|model| model.selections().is_single())?;
        let rows = model.outlining().display_map().compared_rows().filter(|rows| rows.arrangement() == RowArrangement::Joined)?;
        let (side, line, display) = (rows.side(), model.caret_line(), model.outlining().display_map());
        let row = rows.place_of_line(line)?.saturating_add_signed(distance).min(rows.row_count().saturating_sub(1));
        let shown = in_joined_row(rows.row(row)?)?;
        let alone = display.line_of_row(DisplayRow::new(display.row_of_line(line).get().saturating_add_signed(distance)));
        (shown != (side, alone)).then(|| (shown.0, shown.1, model.goal_column()))
    }

    /// Returns the line of the other text at `position`, with its side and the visual column there, when both texts are in one editor and it has one.
    fn other_text_at(&self, position: Point<Pixels>) -> Option<(ComparedSide, LineIndex, usize)> {
        let (model, geometry, bounds) = (self.model()?, self.geometry?, self.text_bounds.get()?);
        let display = model.outlining().display_map();
        let own_side = display.compared_rows().filter(|rows| rows.arrangement() == RowArrangement::Joined)?.side();
        let top = f32::from(position.y - bounds.origin.y).max(0.0) / geometry.line_height + self.scroll_top;
        let found = display.compared_lines_at(top, geometry.hint_height_in_rows())?;
        let (side, line) = in_joined_row(found)?;
        (side != own_side).then(|| (side, line, geometry.column_at(f32::from(position.x - bounds.origin.x), self.scroll_left)))
    }

    /// Moves the caret, or with `mode` the end of the selection, to a visual column of a line of one of both texts, and keeps the column `goal` when it has
    /// one. The comparison brings a caret that leaves this text to the other one.
    fn go_in_joined_rows(
        &mut self,
        mode: SelectionMode,
        (side, line, column): (ComparedSide, LineIndex, usize),
        goal: Option<usize>,
        context: &mut Context<'_, Self>,
    ) {
        let Some(model) = self.model() else { return };
        let Some(rows) = model.outlining().display_map().compared_rows() else { return };
        let is_own = rows.side() == side;
        let (version, anchor) = (model.version(), model.selection().anchor);
        let goal = goal.unwrap_or(column);
        // In the row for folded lines the caret is at the start (COMPARE-055).
        let column = if rows.clone().on_side(side).folded_at(line).is_some() { 0 } else { column };
        let head = if is_own {
            model.offset_at_visual_column(line, column)
        } else {
            offset_at_visual_column(rows.comparison().text(side), line, column, model.settings().column_layout())
        };
        if is_own {
            let selection = match mode {
                SelectionMode::Move => Selection::caret(head),
                SelectionMode::Extend => Selection::new(anchor, head),
            };
            if let Ok(changed) = self.model_mut() {
                changed.set_selection_with_goal(selection, goal);
            }
            self.follow_action(version, NavigationReport::MovementsAndEdits, None, context);
            return;
        }
        if let Some(role) = self.embedding.compared_role_mut() {
            role.leaving = Some(LeavingCaret { mode, head, goal });
        }
        context.notify();
    }

    /// Takes the caret that goes from this text into the other one, if one does.
    fn take_leaving_caret(&mut self) -> Option<LeavingCaret> {
        self.embedding.compared_role_mut()?.leaving.take()
    }
}

impl ComparisonDocument {
    /// Brings the selections of both texts together after that of the one on `changed` may have changed, while both are in one editor. A caret that comes to
    /// an equal line goes on in the right text, which can be edited.
    pub(crate) fn follow_joined_selection(&mut self, changed: ComparedSide, context: &mut Context<'_, Self>) {
        let leaving = self.editor(changed).clone().update(context, |view, _| view.take_leaving_caret());
        if self.is_left_text_new {
            // Until its differences are known, nobody can say which lines of the new left text belong to those at the right.
            return;
        }
        let known = self.joined_selection.take();
        let Some((comparison, own)) = self.selections(context).filter(|_| self.mode == ComparisonMode::Inline) else {
            if known.is_some() {
                self.set_mixed_selection(None, context);
            }
            return;
        };
        if leaving.is_none() && known.is_some_and(|joined| selection_on(joined.put, changed) == selection_on(own, changed)) {
            self.joined_selection = known;
            return;
        }
        let selection = selection_on(own, changed);
        let is_caret = leaving.map_or(selection.is_empty(), |caret| caret.mode == SelectionMode::Move);
        let went_on = known.filter(|joined| !is_caret && selection_on(joined.put, changed).anchor == selection.anchor);
        let head = leaving.map_or_else(|| in_shown_text(&comparison, (changed, selection.head)), |caret| (changed.other(), caret.head));
        let anchor = if is_caret { head } else { went_on.map_or_else(|| in_shown_text(&comparison, (changed, selection.anchor)), |joined| joined.anchor) };
        let put = [ComparedSide::Left, ComparedSide::Right].map(|side| Selection::new(place_in(&comparison, anchor, side), place_in(&comparison, head, side)));
        let (keyboard_side, _) = head;
        for side in [ComparedSide::Left, ComparedSide::Right] {
            let wanted = selection_on(put, side);
            let is_new = wanted != selection_on(own, side);
            let arrives = leaving.filter(|_| side == keyboard_side);
            if is_new || arrives.is_some() || keyboard_side != self.keyboard_side() {
                self.editor(side).clone().update(context, |view, editor_context| {
                    if let Ok(model) = view.model_mut() {
                        match arrives {
                            Some(caret) => model.set_selection_with_goal(wanted, caret.goal),
                            // A selection that stays keeps the column of its caret too.
                            None if is_new => model.set_selection(wanted),
                            None => {}
                        }
                    }
                    if arrives.is_some() {
                        view.reveal_caret();
                        view.restart_caret_blink(editor_context);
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

    /// Returns the removed lines for features that search or mark both texts, while both are in one editor and the differences are known.
    pub(crate) fn joined_text(&self, app: &App) -> Option<JoinedText> {
        let comparison = self.comparison(app).filter(|_| self.mode == ComparisonMode::Inline)?;
        let selected_removed = self.selections(app).and_then(|(_, [left, _])| {
            let range = left.range();
            let is_removed = if range.is_empty() {
                self.keyboard_side() == ComparedSide::Left
                    && comparison.is_changed(ComparedSide::Left, comparison.text(ComparedSide::Left).line_of(range.start))
            } else {
                has_removed_lines(&comparison, &range)
            };
            is_removed.then_some(range)
        });
        let this = self.this.clone();
        let select: SelectInJoinedText = Rc::new(move |ends, select_app| {
            if this.update(select_app, |view, context| view.select_in_both(ends, context)).is_err() {
                tracing::debug!("something was to be selected in a comparison that is gone");
            }
        });
        Some(JoinedText { comparison, removed: TextSurfaceHandle::new(self.editor(ComparedSide::Left)), selected_removed, select })
    }

    /// Selects what is seen from `anchor` to `head`, with the caret there, and shows it.
    fn select_in_both(&mut self, [anchor, head]: [SelectionEnd; 2], context: &mut Context<'_, Self>) {
        let ((side, start), (head_side, end)) = (anchor, head);
        let own_end = if head_side == side { end } else { start };
        self.editor(side).clone().update(context, |view, editor_context| view.select_range(start..own_end, editor_context));
        self.joined_selection = None;
        self.give_keyboard(side);
        self.follow_joined_selection(side, context);
        if head_side == side {
            return;
        }
        self.editor(side).clone().update(context, |view, _| {
            if let Some(role) = view.embedding.compared_role_mut() {
                role.leaving = Some(LeavingCaret { mode: SelectionMode::Extend, head: end, goal: 0 });
            }
        });
        self.follow_joined_selection(side, context);
        self.editor(head_side).clone().update(context, |view, _| {
            if let Ok(model) = view.model_mut() {
                // The caret keeps the column that it has here.
                model.set_selection(model.selection());
            }
        });
    }

    /// Returns the differences and the selection of each text, the left one first, unless there are several carets in the one with the keyboard.
    fn selections(&self, context: &App) -> Option<(TextComparison, [Selection; 2])> {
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

/// Returns the line that is shown of `found`, a row of the joined texts, with its side.
fn in_joined_row(found: ComparedRow) -> Option<(ComparedSide, LineIndex)> {
    found.right.map(|line| (ComparedSide::Right, line)).or_else(|| found.left.map(|line| (ComparedSide::Left, line)))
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
