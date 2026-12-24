//! The [`OutputBlock`] type.

use std::{ops::RangeInclusive, sync::Arc};

use rustide_editor::next_column;

use crate::{OutputLimits, OutputLine, OutputLineKind, OutputMessage};

/// The most lines of a block, unless the output keeps so few that blocks have to be smaller.
const MAXIMUM_LINE_COUNT: usize = 512;

/// The most bytes of text of a block that has more than one line, unless the output keeps so little that blocks have to be smaller.
const MAXIMUM_BYTE_COUNT: usize = 64 * 1024;

/// How many columns a tab goes to the next multiple of (OUTPUT-045).
pub const OUTPUT_TAB_SIZE: usize = 4;

/// How many blocks the limits of an output hold at least, so that removing one block never removes most of the output.
const BLOCKS_PER_OUTPUT: usize = 4;

/// Some lines of an output that follow each other, with their text in one piece.
#[derive(Debug, Clone, Default)]
pub(crate) struct OutputBlock {
    /// The text of the lines, without line breaks.
    text: String,
    /// The lines.
    lines: Vec<StoredLine>,
    /// How many columns the widest of them spans.
    widest_columns: usize,
    /// How many columns the last of them spans.
    last_columns: usize,
}

/// What an [`OutputBlock`] keeps of a line.
#[derive(Debug, Clone)]
struct StoredLine {
    /// Where its text ends in the text of the block. It starts where that of the line before ends.
    end: usize,
    /// What is known of it.
    known: KnownOfLine,
}

/// What is known of a line of an output besides its text.
#[derive(Debug, Clone, Default)]
pub(crate) struct KnownOfLine {
    /// The number of its project, if it has one.
    pub(crate) project_number: Option<u32>,
    /// What it is, if its data says so.
    pub(crate) kind: Option<OutputLineKind>,
    /// The message it belongs to, if any, with its summary if it has one, shared by all lines of the message.
    pub(crate) message: Option<Arc<(OutputMessage, Option<String>)>>,
}

impl OutputBlock {
    /// Returns the most lines and the most bytes a block has in an output with `limits`.
    pub(crate) fn limits(limits: OutputLimits) -> OutputLimits {
        OutputLimits {
            maximum_line_count: (limits.maximum_line_count / BLOCKS_PER_OUTPUT).clamp(1, MAXIMUM_LINE_COUNT),
            maximum_byte_count: (limits.maximum_byte_count / BLOCKS_PER_OUTPUT).clamp(1, MAXIMUM_BYTE_COUNT),
        }
    }

    /// Returns the number of lines.
    pub(crate) const fn line_count(&self) -> usize {
        self.lines.len()
    }

    /// Returns the bytes of text.
    pub(crate) const fn byte_count(&self) -> usize {
        self.text.len()
    }

    /// Returns how many columns the widest line spans.
    pub(crate) const fn widest_columns(&self) -> usize {
        self.widest_columns
    }

    /// Returns whether `line_count` lines with `byte_count` bytes fit in next to those that are there. An empty block has room for one line of any length.
    pub(crate) const fn has_room_for(&self, line_count: usize, byte_count: usize, limits: OutputLimits) -> bool {
        self.lines.is_empty()
            || (self.lines.len().saturating_add(line_count) <= limits.maximum_line_count
                && self.text.len().saturating_add(byte_count) <= limits.maximum_byte_count)
    }

    /// Returns the line at `index`, counted from 0.
    pub(crate) fn line(&self, index: usize) -> Option<OutputLine<'_>> {
        let line = self.lines.get(index)?;
        let start = index.checked_sub(1).and_then(|before| self.lines.get(before)).map_or(0, |before| before.end);
        let KnownOfLine { project_number, kind, message } = &line.known;
        let (reported, summary) = message.as_deref().map(|(reported, summary)| (reported, summary.as_deref())).unzip();
        Some(OutputLine { text: self.text.get(start..line.end)?, project_number: *project_number, kind: *kind, message: reported, summary: summary.flatten() })
    }

    /// Adds the line `text`, of which `known` is known, without the sequences in it that are meant for a terminal, after the number of its project when it has
    /// one (BUILD-046, OUTPUT-045).
    pub(crate) fn add_line(&mut self, text: &str, known: KnownOfLine) {
        let start = self.text.len();
        if let Some(number) = known.project_number {
            self.text.push_str(&number.to_string());
            self.text.push('>');
        }
        let mut rest = text;
        while let Some((before, after)) = rest.split_once('\u{1b}') {
            self.text.push_str(before);
            rest = after_terminal_sequence(after).unwrap_or_else(|| {
                self.text.push('\u{1b}');
                after
            });
        }
        self.text.push_str(rest);
        self.lines.push(StoredLine { end: self.text.len(), known });
        self.last_columns = 0;
        self.widen_last_line(start);
    }

    /// Adds the text of the only line of `more` to the end of the last line. It costs as much as that text is long, however long the line is.
    pub(crate) fn extend_last_line(&mut self, more: &Self) {
        let start = self.text.len();
        let Some(last) = self.lines.last_mut() else { return };
        self.text.push_str(&more.text);
        last.end = self.text.len();
        self.widen_last_line(start);
    }

    /// Takes the last line out and returns a block of its own with it.
    pub(crate) fn take_last_line(&mut self) -> Self {
        let Some(last) = self.lines.pop() else { return Self::default() };
        let text = self.text.split_off(self.lines.last().map_or(0, |before| before.end));
        let columns = self.last_columns;
        Self { lines: vec![StoredLine { end: text.len(), ..last }], text, widest_columns: columns, last_columns: columns }
    }

    /// Adds the lines of `later`.
    pub(crate) fn add_block(&mut self, later: &Self) {
        let start = self.text.len();
        self.text.push_str(&later.text);
        self.widest_columns = self.widest_columns.max(later.widest_columns);
        self.last_columns = later.last_columns;
        self.lines.extend(later.lines.iter().map(|line| StoredLine { end: line.end.saturating_add(start), ..line.clone() }));
    }

    /// Frees the memory that was kept for lines to come.
    pub(crate) fn shrink(&mut self) {
        self.text.shrink_to_fit();
        self.lines.shrink_to_fit();
    }

    /// Counts the columns of the text from the byte `start` on, which was added to the last line.
    fn widen_last_line(&mut self, start: usize) {
        let added = self.text.get(start..).unwrap_or_default();
        self.last_columns = added.chars().fold(self.last_columns, |column, character| next_column(column, character, OUTPUT_TAB_SIZE));
        self.widest_columns = self.widest_columns.max(self.last_columns);
    }
}

/// Returns what follows the terminal sequence whose escape character stands before `text`, or `None` when no complete sequence starts there.
///
/// It looks no further than the next escape character, so a line full of broken sequences costs no more than any other.
fn after_terminal_sequence(text: &str) -> Option<&str> {
    let mut characters = text.chars();
    let first = characters.next()?;
    let rest = characters.as_str();
    match first {
        // A control sequence, such as a color: parameters, then intermediate characters, then one final character.
        '[' => rest.trim_start_matches(one_of('0'..='?')).trim_start_matches(one_of(' '..='/')).strip_prefix(one_of('@'..='~')),
        // A control string, such as a window title, which ends with a bell or with an escape character and a backslash.
        ']' | 'P' | 'X' | '^' | '_' => {
            let end = rest.find(['\u{7}', '\u{1b}'])?;
            let terminator = rest.get(end..)?;
            terminator.strip_prefix('\u{7}').or_else(|| terminator.strip_prefix("\u{1b}\\"))
        }
        ' '..='/' => rest.trim_start_matches(one_of(' '..='/')).strip_prefix(one_of('0'..='~')),
        '0'..='~' => Some(rest),
        _ => None,
    }
}

/// Returns what tells whether a character is one of `characters`.
fn one_of(characters: RangeInclusive<char>) -> impl Fn(char) -> bool {
    move |character| characters.contains(&character)
}
