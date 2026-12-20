//! The [`OutputReading`] type.

use std::ops::Range;

use rustide_editor::{Movement, offset_at_column, text_columns, word_length_after, word_length_before, word_lengths_around};
use rustide_workspace::{OUTPUT_TAB_SIZE, OutputSnapshot};

use crate::{OutputPlace, OutputScroll, OutputViewport, to_count, to_float};

/// The part of a row that counts as none when positions are compared, because a position comes from pixels.
const ROUNDING: f64 = 0.01;

/// How the user reads one output: where its text is scrolled and whether it follows its end, the caret, what is selected, and the message whose place was
/// opened last (OUTPUT-011).
///
/// Lines are remembered by their number, so everything stays with its line while older lines are removed. What was in lines that are gone moves to the first
/// line that is left, and an output that was emptied is read from anew.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OutputReading {
    /// How often the output was emptied before the lines that this is about.
    emptied_count: u64,
    /// How much fits on the screen.
    viewport: OutputViewport,
    /// Whether lines that arrive scroll into view.
    is_following: bool,
    /// The number of the first visible line and how much of it is above the screen, while the end is not followed.
    top: (u64, f32),
    /// The first visible column.
    left: usize,
    /// The caret and what is selected, or `None` while the caret is at the end and goes with it.
    caret: Option<OutputCaret>,
    /// The number of the line whose place was opened last.
    opened_line: Option<u64>,
}

/// A caret with what is selected from it, by line numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct OutputCaret {
    /// Where the selection starts: the number of the line and the byte in it.
    anchor: (u64, usize),
    /// Where it ends, which is where the caret is.
    head: (u64, usize),
    /// The column that moving up and down keeps to, once the caret has moved that way.
    goal_column: Option<usize>,
}

impl Default for OutputReading {
    fn default() -> Self {
        Self { emptied_count: 0, viewport: OutputViewport::default(), is_following: true, top: (0, 0.0), left: 0, caret: None, opened_line: None }
    }
}

impl OutputReading {
    /// Returns the reading for the lines of `snapshot` on a screen with room for `viewport`: this one, or a new one when the output was emptied since.
    pub(crate) fn caught_up(self, snapshot: &OutputSnapshot, viewport: OutputViewport) -> Self {
        let emptied_count = snapshot.emptied_count();
        let current = if self.emptied_count == emptied_count { self } else { Self { emptied_count, ..Self::default() } };
        Self { viewport, ..current }
    }

    /// Returns whether this is about the lines of `snapshot`: the output was not emptied between them.
    pub const fn is_of(&self, snapshot: &OutputSnapshot) -> bool {
        self.emptied_count == snapshot.emptied_count()
    }

    /// Returns whether lines that arrive scroll into view (OUTPUT-020).
    pub const fn is_following(&self) -> bool {
        self.is_following
    }

    /// Returns which part of `snapshot` is on the screen.
    pub fn scroll(&self, snapshot: &OutputSnapshot) -> OutputScroll {
        let end = self.scroll_at_end(snapshot);
        if self.is_following {
            return end;
        }
        let (number, hidden_part) = self.top;
        let top = index_of(number, snapshot).map(|line| OutputScroll { line, hidden_part, column: self.left });
        let top = top.unwrap_or_else(|| OutputScroll { column: self.left, ..OutputScroll::default() });
        if (top.line, top.hidden_part) > (end.line, end.hidden_part) { end } else { top }
    }

    /// Returns where the caret is in `snapshot`.
    pub fn caret(&self, snapshot: &OutputSnapshot) -> OutputPlace {
        self.caret.map_or_else(|| end_of(snapshot), |caret| place_of(caret.head, snapshot))
    }

    /// Returns where the selected text of `snapshot` starts and ends, or `None` when none is selected.
    pub fn selection(&self, snapshot: &OutputSnapshot) -> Option<(OutputPlace, OutputPlace)> {
        let caret = self.caret?;
        let (anchor, head) = (place_of(caret.anchor, snapshot), place_of(caret.head, snapshot));
        (anchor != head).then(|| (anchor.min(head), anchor.max(head)))
    }

    /// Returns the index of the line whose place was opened last, or `None` when none was or the line was removed since (OUTPUT-053).
    pub fn opened_line(&self, snapshot: &OutputSnapshot) -> Option<usize> {
        snapshot.index_of(self.opened_line?)
    }

    /// Takes note that the place that the line at `line` of `snapshot` names was opened.
    pub(crate) fn open_line(&mut self, line: usize, snapshot: &OutputSnapshot) {
        self.opened_line = Some(snapshot.number_of(line));
    }

    /// Scrolls by `rows` down and `columns` to the right. Reaching the last line follows the end from then on, and going up stops that (OUTPUT-021,
    /// OUTPUT-022).
    pub fn scroll_by(&mut self, rows: f64, columns: isize, snapshot: &OutputSnapshot) {
        if rows != 0.0 {
            let was_following = self.is_following;
            self.scroll_to_row(self.scroll(snapshot).rows_above() + rows, snapshot);
            if rows < 0.0 && !was_following && self.is_following {
                self.stop_following(snapshot);
            }
        }
        if columns != 0 {
            self.scroll_to_column(self.left.saturating_add_signed(columns), snapshot);
        }
    }

    /// Scrolls so that `row`, with the part of it that is above the screen, is the first one, as far as there is text. Reaching the last line follows the end
    /// from then on.
    pub fn scroll_to_row(&mut self, row: f64, snapshot: &OutputSnapshot) {
        let row = row.max(0.0);
        if row + ROUNDING >= self.scroll_at_end(snapshot).rows_above() {
            self.is_following = true;
            return;
        }
        self.keep_caret(snapshot);
        self.is_following = false;
        self.set_top(row, snapshot);
    }

    /// Scrolls so that the row and the column of `first` are the first ones, as far as there is text, and stops following the end, also when the last line is
    /// in view then: something there is to be read (QUICKFIND-036).
    pub fn show_from(&mut self, first: (f32, f32), snapshot: &OutputSnapshot) {
        let (row, column) = first;
        self.stop_following(snapshot);
        self.set_top(f64::from(row).clamp(0.0, self.scroll_at_end(snapshot).rows_above()), snapshot);
        self.scroll_to_column(to_count(column), snapshot);
    }

    /// Scrolls so that `column` is the first one, as far as any line has text.
    pub fn scroll_to_column(&mut self, column: usize, snapshot: &OutputSnapshot) {
        self.left = column.min(self.last_column(snapshot));
    }

    /// Returns the indexes of the lines of `snapshot` that are on the screen, at least in part.
    pub fn visible_lines(&self, snapshot: &OutputSnapshot) -> Range<usize> {
        let scroll = self.scroll(snapshot);
        let count = to_count((self.viewport.rows + scroll.hidden_part).ceil());
        scroll.line..scroll.line.saturating_add(count).min(snapshot.line_count())
    }

    /// Puts the caret at `place`, which a click does, and selects from where the selection started when `extends` holds (OUTPUT-021, OUTPUT-030).
    pub fn place_caret(&mut self, place: OutputPlace, extends: bool, snapshot: &OutputSnapshot) {
        if snapshot.line_count() == 0 {
            return;
        }
        let head = (snapshot.number_of(place.line), place.offset);
        let anchor = if extends { self.kept_caret(snapshot).anchor } else { head };
        self.stop_following(snapshot);
        self.caret = Some(OutputCaret { anchor, head, goal_column: None });
    }

    /// Selects the word, the punctuation or the spaces at `place`, as a double-click does.
    pub fn select_word(&mut self, place: OutputPlace, snapshot: &OutputSnapshot) {
        let (before, after) = split_at(snapshot, place);
        let (length_before, length_after) = word_lengths_around(before.chars().rev(), after.chars());
        self.place_caret(OutputPlace { offset: place.offset.saturating_sub(length_before), ..place }, false, snapshot);
        self.place_caret(OutputPlace { offset: place.offset.saturating_add(length_after), ..place }, true, snapshot);
    }

    /// Selects the whole line of `place`, as a click more does.
    pub fn select_line(&mut self, place: OutputPlace, snapshot: &OutputSnapshot) {
        self.place_caret(OutputPlace { offset: 0, ..place }, false, snapshot);
        self.place_caret(end_of_line(place.line, snapshot), true, snapshot);
    }

    /// Selects the whole text and leaves it where it is on the screen.
    pub fn select_all(&mut self, snapshot: &OutputSnapshot) {
        self.place_caret(OutputPlace::default(), false, snapshot);
        self.place_caret(end_of(snapshot), true, snapshot);
    }

    /// Moves the caret as `movement` says, as in the editor, and scrolls it into view. It selects what it passes when `extends` holds. Moving to the end of the
    /// text follows the end from then on, and every other movement stops that (OUTPUT-021, OUTPUT-022).
    pub fn move_caret(&mut self, movement: Movement, extends: bool, snapshot: &OutputSnapshot) {
        if movement == Movement::DocumentEnd && !extends {
            self.reveal(end_of(snapshot), snapshot);
            self.caret = None;
            self.is_following = true;
            return;
        }
        let caret = self.kept_caret(snapshot);
        let edge = self.selection(snapshot).filter(|_| !extends).and_then(|(start, end)| match movement {
            Movement::Left => Some(start),
            Movement::Right => Some(end),
            Movement::WordLeft
            | Movement::WordRight
            | Movement::Up
            | Movement::Down
            | Movement::PageUp(_)
            | Movement::PageDown(_)
            | Movement::LineStart
            | Movement::LineEnd
            | Movement::Row(_)
            | Movement::DocumentStart
            | Movement::DocumentEnd => None,
        });
        let (place, goal_column) = match edge {
            Some(edge) => (edge, None),
            None => target_of(movement, place_of(caret.head, snapshot), caret.goal_column, snapshot),
        };
        self.place_caret(place, extends, snapshot);
        self.caret = self.caret.map(|placed| OutputCaret { goal_column, ..placed });
        self.reveal(place, snapshot);
    }

    /// Scrolls `place` into view, no further than needed.
    pub fn reveal(&mut self, place: OutputPlace, snapshot: &OutputSnapshot) {
        let top = self.scroll(snapshot).rows_above();
        let row = OutputScroll { line: place.line, ..OutputScroll::default() }.rows_above();
        let rows = f64::from(self.viewport.rows.max(1.0));
        if row < top {
            self.set_top(row, snapshot);
        } else if row + 1.0 > top + rows {
            self.set_top(row + 1.0 - rows, snapshot);
        }
        let column = text_columns(split_at(snapshot, place).0, OUTPUT_TAB_SIZE);
        let columns = self.viewport.columns.max(1);
        if column < self.left {
            self.left = column;
        } else if column >= self.left.saturating_add(columns) {
            self.left = column.saturating_add(1).saturating_sub(columns);
        }
    }

    /// Stops following the end: what is on the screen stays there, and the caret stays where it is.
    fn stop_following(&mut self, snapshot: &OutputSnapshot) {
        if self.is_following && snapshot.line_count() > 0 {
            self.keep_caret(snapshot);
            self.set_top(self.scroll_at_end(snapshot).rows_above(), snapshot);
            self.is_following = false;
        }
    }

    /// Makes a caret that goes with the end stay where it is now.
    fn keep_caret(&mut self, snapshot: &OutputSnapshot) {
        self.caret = Some(self.kept_caret(snapshot));
    }

    /// Returns the caret as one that does not go with the end.
    fn kept_caret(&self, snapshot: &OutputSnapshot) -> OutputCaret {
        self.caret.unwrap_or_else(|| {
            let end = end_of(snapshot);
            let head = (snapshot.number_of(end.line), end.offset);
            OutputCaret { anchor: head, head, goal_column: None }
        })
    }

    /// Makes `row` the first one on the screen while the end is not followed.
    fn set_top(&mut self, row: f64, snapshot: &OutputSnapshot) {
        let top = OutputScroll::with_rows_above(row);
        self.top = (snapshot.number_of(top.line), top.hidden_part);
    }

    /// Returns the scroll position at which the last line is at the bottom of the screen.
    pub fn scroll_at_end(&self, snapshot: &OutputSnapshot) -> OutputScroll {
        let (line_count, rows) = (snapshot.line_count(), self.viewport.rows.max(1.0));
        let whole_rows = to_count(rows.ceil());
        if line_count < whole_rows || (line_count == whole_rows && rows >= to_float(whole_rows)) {
            return OutputScroll { column: self.left, ..OutputScroll::default() };
        }
        OutputScroll { line: line_count.saturating_sub(whole_rows), hidden_part: to_float(whole_rows) - rows, column: self.left }
    }

    /// Returns the last column that can be the first one on the screen: the one with the end of the widest line of all at the right, or the one that is
    /// first now when that is further on (OUTPUT-064).
    pub fn last_column(&self, snapshot: &OutputSnapshot) -> usize {
        snapshot.widest_columns().saturating_add(1).saturating_sub(self.viewport.columns).max(self.left)
    }
}

/// Returns the index in `snapshot` of the line with the number `number`, which may be the line that says how many are missing, or `None` when it is gone.
fn index_of(number: u64, snapshot: &OutputSnapshot) -> Option<usize> {
    if snapshot.line_count() > 0 && snapshot.number_of(0) == number { Some(0) } else { snapshot.index_of(number) }
}

/// Returns the place in `snapshot` that the byte `offset` in the line with the number `number` is at. When the line is gone, it is the start of the text.
fn place_of((number, offset): (u64, usize), snapshot: &OutputSnapshot) -> OutputPlace {
    let place = index_of(number, snapshot).and_then(|line| {
        let text = snapshot.line(line)?.text;
        Some(OutputPlace { line, offset: text.floor_char_boundary(offset) })
    });
    place.unwrap_or_default()
}

/// Returns the place at the end of `snapshot`.
fn end_of(snapshot: &OutputSnapshot) -> OutputPlace {
    end_of_line(snapshot.line_count().saturating_sub(1), snapshot)
}

/// Returns the place at the end of the line at `line` of `snapshot`.
fn end_of_line(line: usize, snapshot: &OutputSnapshot) -> OutputPlace {
    OutputPlace { line, offset: snapshot.line(line).map_or(0, |found| found.text.len()) }
}

/// Returns the text of the line of `place` in `snapshot`, before the place and after it.
fn split_at(snapshot: &OutputSnapshot, place: OutputPlace) -> (&str, &str) {
    snapshot.line(place.line).and_then(|line| line.text.split_at_checked(place.offset)).unwrap_or_default()
}

/// Returns where `movement` goes from `head`, as in the editor, and the column that further movements up and down keep to. `goal_column` is the one kept so
/// far.
fn target_of(movement: Movement, head: OutputPlace, goal_column: Option<usize>, snapshot: &OutputSnapshot) -> (OutputPlace, Option<usize>) {
    let (before, after) = split_at(snapshot, head);
    let last_line = snapshot.line_count().saturating_sub(1);
    let back = |length: usize| {
        let previous = head.line.checked_sub(1).filter(|_| before.is_empty()).map(|line| end_of_line(line, snapshot));
        previous.unwrap_or_else(|| OutputPlace { offset: head.offset.saturating_sub(length), ..head })
    };
    let forward = |length: usize| {
        let is_at_line_end = after.is_empty() && head.line < last_line;
        if is_at_line_end {
            OutputPlace { line: head.line.saturating_add(1), offset: 0 }
        } else {
            OutputPlace { offset: head.offset.saturating_add(length), ..head }
        }
    };
    let vertical = |line: usize| {
        let goal = goal_column.unwrap_or_else(|| text_columns(before, OUTPUT_TAB_SIZE));
        let line = line.min(last_line);
        let offset = snapshot.line(line).map_or(0, |found| offset_at_column(found.text, goal, OUTPUT_TAB_SIZE));
        (OutputPlace { line, offset }, Some(goal))
    };
    match movement {
        Movement::Left => (back(before.chars().next_back().map_or(0, char::len_utf8)), None),
        Movement::Right => (forward(after.chars().next().map_or(0, char::len_utf8)), None),
        Movement::WordLeft => (back(word_length_before(before.chars().rev())), None),
        Movement::WordRight => (forward(word_length_after(after.chars())), None),
        Movement::Up => vertical(head.line.saturating_sub(1)),
        Movement::Down => vertical(head.line.saturating_add(1)),
        Movement::PageUp(rows) => vertical(head.line.saturating_sub(rows)),
        Movement::PageDown(rows) => vertical(head.line.saturating_add(rows)),
        Movement::Row(row) => vertical(row.get()),
        Movement::LineStart => {
            let text = snapshot.line(head.line).map_or("", |line| line.text);
            let indentation = text.len().saturating_sub(text.trim_start_matches([' ', '\t']).len());
            (OutputPlace { offset: if head.offset == indentation { 0 } else { indentation }, ..head }, None)
        }
        Movement::LineEnd => (end_of_line(head.line, snapshot), None),
        Movement::DocumentStart => (OutputPlace::default(), None),
        Movement::DocumentEnd => (end_of(snapshot), None),
    }
}

#[cfg(test)]
#[path = "../tests/unit/output_reading.rs"]
mod tests;
