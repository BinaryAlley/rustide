//! The [`TextInsertions`] type.

use std::ops::Range;

/// New lines and other changes for a text that stays as it is everywhere else, also where its line endings are mixed (FILEOP-090).
#[derive(Debug, Clone)]
pub struct TextInsertions<'text> {
    /// The text.
    text: &'text str,
    /// The places in it, with what takes the place of what is there, in the order in which it was added.
    inserted: Vec<(Range<usize>, String)>,
}

impl<'text> TextInsertions<'text> {
    /// Creates the insertions for `text`, of which there are none yet.
    pub const fn new(text: &'text str) -> Self {
        Self { text, inserted: Vec::new() }
    }

    /// Adds `lines` at the byte `place`, which is the start of a line or the end of the text. They end as the lines around them do. When the last line of the
    /// text has no line ending, the last new one gets none either.
    pub fn add_lines(&mut self, place: usize, lines: &[String]) {
        let ending = ending_at(self.text, place);
        let joined = lines.join(ending);
        let is_after_an_ending = self.text.get(..place).is_none_or(|before| before.is_empty() || before.ends_with('\n'));
        let block = if is_after_an_ending { format!("{joined}{ending}") } else { format!("{ending}{joined}") };
        self.inserted.push((place..place, block));
    }

    /// Puts `new` in the place of what is at `place`. Nothing at all takes it out.
    pub fn replace(&mut self, place: Range<usize>, new: String) {
        self.inserted.push((place, new));
    }

    /// Returns the text with everything inserted. What was added at the same place comes in the order in which it was added. Of two changes of the same part
    /// only the first one counts.
    pub fn finish(mut self) -> String {
        self.inserted.sort_by_key(|(place, _)| (place.start, place.end));
        let mut result = String::with_capacity(self.text.len());
        let mut copied = 0;
        for (place, block) in self.inserted.iter().filter(|(place, _)| place.start <= place.end) {
            if place.start < copied {
                continue;
            }
            result.push_str(self.text.get(copied..place.start).unwrap_or_default());
            result.push_str(block);
            copied = place.end;
        }
        result.push_str(self.text.get(copied..).unwrap_or_default());
        result
    }
}

/// Returns the line ending of the line before the byte `place` of `text`, otherwise that of the first line after it, otherwise a line feed.
pub(crate) fn ending_at(text: &str, place: usize) -> &'static str {
    let (before, after) = text.split_at_checked(place).unwrap_or((text, ""));
    let line = before.rfind('\n').and_then(|end| before.get(..end)).or_else(|| after.split_once('\n').map(|(line, _)| line));
    if line.is_some_and(|line| line.ends_with('\r')) { "\r\n" } else { "\n" }
}

/// Returns the byte at which the line begins that the byte `place` of `text` is in.
pub(crate) fn line_start(text: &str, place: usize) -> usize {
    text.get(..place).and_then(|before| before.rfind('\n')).map_or(0, |end| end.saturating_add(1))
}

#[cfg(test)]
#[path = "../tests/unit/text_insertions.rs"]
mod tests;
