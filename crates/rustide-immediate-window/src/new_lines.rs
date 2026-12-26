//! The [`NewLines`] type.

use std::collections::VecDeque;

use rustide_workspace::ExpressionAnswer;

use crate::{
    input_text::split_lines,
    line_kind::LineKind,
    sheet::{InputMark, MAXIMUM_LINES, SheetLine},
};

/// The most characters that a line of an answer has in the sheet. A line is drawn and searched for the caret as a whole, so a longer one would hold up the
/// window (IMMEDIATE-005).
const MAXIMUM_LINE_LENGTH: usize = 10_000;

/// Lines that are to be written into the sheet. They hold all that the sheet needs of them, so a long answer can be made ready away from the UI thread.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct NewLines {
    /// The lines, at most as many as the sheet keeps: the newest.
    pub(crate) lines: VecDeque<SheetLine>,
    /// How many older lines were left out, because the sheet would remove them at once.
    pub(crate) skipped_count: u64,
}

impl NewLines {
    /// Returns what stands below the input `input` when the debugger answered `answer` (IMMEDIATE-004, IMMEDIATE-005).
    pub(crate) fn of_answer(answer: &ExpressionAnswer, input: InputMark) -> Self {
        let mut new = Self::default();
        match answer {
            ExpressionAnswer::Value { text, members, other_count } => {
                new.add_in_part(text, LineKind::Answer, input);
                match members {
                    Ok(listed) => {
                        for member in listed {
                            new.add_in_part(&format!("    {}: {}", member.name, member.value), LineKind::Answer, input);
                        }
                    }
                    Err(reason) => new.add(reason, LineKind::Message, input),
                }
                match other_count {
                    0 => {}
                    1 => new.add("1 more member is not shown.", LineKind::Message, input),
                    count => new.add(&format!("{count} more members are not shown."), LineKind::Message, input),
                }
            }
            ExpressionAnswer::ValueWithMore { text, members } => {
                new.add_in_part(text, LineKind::Answer, input);
                for member in members {
                    new.add_in_part(&format!("    {}: {}", member.name, member.value), LineKind::Answer, input);
                }
                new.add("There can be more members: the debugger does not say how many there are.", LineKind::Message, input);
            }
            ExpressionAnswer::Refused { words } => new.add_in_part(words, LineKind::Error, input),
            ExpressionAnswer::Unreadable { reason } => new.add(reason, LineKind::Message, input),
            ExpressionAnswer::RanOn => new.add("The program ran on before there was an answer.", LineKind::Message, input),
            ExpressionAnswer::SessionEnded => new.add("The program ended before there was an answer.", LineKind::Message, input),
        }
        new
    }

    /// Adds the lines of `text`, each as it is.
    pub(crate) fn add(&mut self, text: &str, kind: LineKind, input: InputMark) {
        for line in self.kept_lines(text) {
            self.push(SheetLine::new(line, kind, input));
        }
    }

    /// Adds the lines of `text`, which the debugger gave. Of a line that is too long there is only the beginning, and a line below says how much is missing.
    fn add_in_part(&mut self, text: &str, kind: LineKind, input: InputMark) {
        for line in self.kept_lines(text) {
            let end = line.char_indices().nth(MAXIMUM_LINE_LENGTH).map_or(line.len(), |(offset, _)| offset);
            let (shown, left_out) = line.split_at_checked(end).unwrap_or((line, ""));
            self.push(SheetLine::new(shown, kind, input));
            let remark = match left_out.chars().count() {
                0 => continue,
                1 => "1 more character of this line is not shown.".to_owned(),
                count => format!("{count} more characters of this line are not shown."),
            };
            self.push(SheetLine::new(&remark, LineKind::Message, input));
        }
    }

    /// Returns the lines of `text` without those that would go at once, which are counted and not made.
    fn kept_lines<'a>(&mut self, text: &'a str) -> impl Iterator<Item = &'a str> + use<'a> {
        let written = split_lines(text);
        let skipped_count = written.clone().count().saturating_sub(MAXIMUM_LINES);
        self.skipped_count = self.skipped_count.saturating_add(u64::try_from(skipped_count).unwrap_or(u64::MAX));
        written.skip(skipped_count)
    }

    /// Adds `line`. The oldest one goes when there are too many.
    fn push(&mut self, line: SheetLine) {
        self.lines.push_back(line);
        if self.lines.len() > MAXIMUM_LINES {
            self.lines.pop_front();
            self.skipped_count = self.skipped_count.saturating_add(1);
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/new_lines.rs"]
mod tests;
