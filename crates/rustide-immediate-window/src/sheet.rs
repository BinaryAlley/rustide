//! The [`Sheet`] type.

use std::collections::{BTreeMap, VecDeque};

use rustide_editor::text_columns;
use rustide_user_interface::TextLines;
use rustide_workspace::OUTPUT_TAB_SIZE;

use crate::{line_kind::LineKind, new_lines::NewLines};

/// The most lines that are kept (IMMEDIATE-014).
pub(crate) const MAXIMUM_LINES: usize = 10_000;

/// The most bytes that the lines have together. One line alone can have more.
const MAXIMUM_BYTES: usize = 32 * 1024 * 1024;

/// What stands behind an input that came from an agent (IMMEDIATE-026).
pub(crate) const AGENT_REMARK: &str = "by an AI agent";

/// The number of the last line, which stays the last one whatever is written above it.
const LAST_LINE_NUMBER: u64 = u64::MAX;

/// An input: which one it is and whose.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct InputMark {
    /// Its number, counted from 1 since Rustide began.
    pub(crate) number: u64,
    /// Whether it came from an agent.
    pub(crate) is_from_agent: bool,
}

/// A line above the last one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SheetLine {
    /// Its text.
    pub(crate) text: String,
    /// What it is.
    pub(crate) kind: LineKind,
    /// The input that it belongs to.
    pub(crate) input: InputMark,
    /// How many columns it spans, with the remark of an agent.
    columns: usize,
}

/// The text of the window: the inputs with their answers, and below them the last line, which is typed in (IMMEDIATE-002).
#[derive(Debug, Default)]
pub(crate) struct Sheet {
    /// The lines above the last one.
    lines: VecDeque<SheetLine>,
    /// The text of the last line.
    last_line: String,
    /// How many columns the last line spans.
    last_columns: usize,
    /// How many older lines were removed since the sheet was emptied.
    removed_count: u64,
    /// How often the sheet was emptied.
    emptied_count: u64,
    /// How many lines span how many columns.
    widths: BTreeMap<usize, usize>,
    /// How many bytes the lines have.
    byte_count: usize,
}

impl Sheet {
    /// Returns the text of the last line.
    pub(crate) fn last_line(&self) -> &str {
        &self.last_line
    }

    /// Puts `text`, which has no line break, in the place of the last line.
    pub(crate) fn set_last_line(&mut self, text: String) {
        self.last_columns = text_columns(&text, OUTPUT_TAB_SIZE);
        self.last_line = text;
    }

    /// Returns the index of the last line, which is the number of the lines above it.
    pub(crate) fn last_index(&self) -> usize {
        self.lines.len()
    }

    /// Returns the line at `index` above the last one.
    pub(crate) fn line(&self, index: usize) -> Option<&SheetLine> {
        self.lines.get(index)
    }

    /// Returns the text of the line at `index`, which can be the last one, or an empty text when there is none.
    pub(crate) fn text_at(&self, index: usize) -> &str {
        self.line_text(index).unwrap_or_default()
    }

    /// Returns the lines from the one at `start` on, without the last one.
    pub(crate) fn lines_from(&self, start: usize) -> impl Iterator<Item = &SheetLine> {
        self.lines.iter().skip(start)
    }

    /// Returns how many older lines were removed since the sheet was emptied.
    pub(crate) const fn removed_count(&self) -> u64 {
        self.removed_count
    }

    /// Writes `text`, which can have several lines, above the last line. The oldest lines go when there are too many.
    pub(crate) fn write(&mut self, text: &str, kind: LineKind, input: InputMark) {
        let mut new = NewLines::default();
        new.add(text, kind, input);
        self.append(new);
    }

    /// Writes the lines `new` above the last line. The oldest lines go when there are too many.
    pub(crate) fn append(&mut self, new: NewLines) {
        self.removed_count = self.removed_count.saturating_add(new.skipped_count);
        for line in new.lines {
            self.push(line);
        }
    }

    /// Takes every line above the last one away.
    pub(crate) fn clear(&mut self) {
        self.lines.clear();
        self.widths.clear();
        self.byte_count = 0;
        self.removed_count = 0;
        self.emptied_count = self.emptied_count.saturating_add(1);
    }

    /// Adds one line.
    fn push(&mut self, line: SheetLine) {
        self.byte_count = self.byte_count.saturating_add(line.text.len());
        *self.widths.entry(line.columns).or_default() += 1;
        self.lines.push_back(line);
        while self.lines.len() > MAXIMUM_LINES || (self.byte_count > MAXIMUM_BYTES && self.lines.len() > 1) {
            self.remove_oldest();
        }
    }

    /// Removes the oldest line.
    fn remove_oldest(&mut self) {
        let Some(removed) = self.lines.pop_front() else { return };
        self.removed_count = self.removed_count.saturating_add(1);
        self.byte_count = self.byte_count.saturating_sub(removed.text.len());
        if let Some(count) = self.widths.get_mut(&removed.columns) {
            *count = count.saturating_sub(1);
            if *count == 0 {
                self.widths.remove(&removed.columns);
            }
        }
    }
}

impl SheetLine {
    /// Creates a line with the text `text`, which belongs to the input `input`, and counts its columns.
    pub(crate) fn new(text: &str, kind: LineKind, input: InputMark) -> Self {
        let mut line = Self { text: text.to_owned(), kind, input, columns: text_columns(text, OUTPUT_TAB_SIZE) };
        if line.has_remark() {
            line.columns = line.columns.saturating_add(text_columns(AGENT_REMARK, OUTPUT_TAB_SIZE)).saturating_add(1);
        }
        line
    }

    /// Returns whether the remark that it came from an agent stands behind it.
    pub(crate) fn has_remark(&self) -> bool {
        self.kind == LineKind::Input && self.input.is_from_agent
    }
}

impl TextLines for Sheet {
    fn line_count(&self) -> usize {
        self.lines.len().saturating_add(1)
    }

    fn line_text(&self, index: usize) -> Option<&str> {
        if index == self.last_index() { Some(&self.last_line) } else { self.line(index).map(|line| line.text.as_str()) }
    }

    fn number_of(&self, index: usize) -> u64 {
        if index < self.last_index() { self.removed_count.saturating_add(u64::try_from(index).unwrap_or(u64::MAX)) } else { LAST_LINE_NUMBER }
    }

    fn index_of(&self, number: u64) -> Option<usize> {
        if number == LAST_LINE_NUMBER {
            return Some(self.last_index());
        }
        usize::try_from(number.checked_sub(self.removed_count)?).ok().filter(|index| *index < self.last_index())
    }

    fn emptied_count(&self) -> u64 {
        self.emptied_count
    }

    fn widest_columns(&self) -> usize {
        self.widths.last_key_value().map_or(0, |(columns, _)| *columns).max(self.last_columns)
    }
}

#[cfg(test)]
#[path = "../tests/unit/sheet.rs"]
mod tests;
