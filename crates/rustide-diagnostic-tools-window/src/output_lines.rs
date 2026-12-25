//! The [`OutputLines`] type.

use std::mem;

/// How many bytes of a line are kept, more than an event shows of it (DIAGTOOLS-135).
const LINE_LIMIT: usize = 8_000;

/// Puts together the lines of an output that arrives in pieces, which can end anywhere (DIAGTOOLS-143).
#[derive(Debug, Default)]
pub(crate) struct OutputLines {
    /// The beginning of the line whose end has not come yet.
    begun: String,
}

impl OutputLines {
    /// Takes the next piece of the output, and returns the lines that end in it. Empty ones are left out.
    pub(crate) fn add(&mut self, text: &str) -> Vec<String> {
        let mut lines = Vec::new();
        for piece in text.split_inclusive('\n') {
            let rest = piece.trim_end_matches('\n');
            let room = LINE_LIMIT.saturating_sub(self.begun.len());
            self.begun.push_str(rest.get(..rest.floor_char_boundary(room)).unwrap_or_default());
            if rest.len() < piece.len() {
                lines.extend(self.finish());
            }
        }
        lines
    }

    /// Returns the line that has begun, unless it is empty, because nothing more is expected now: the program has paused or ended.
    pub(crate) fn finish(&mut self) -> Option<String> {
        let line = mem::take(&mut self.begun);
        (!line.trim().is_empty()).then_some(line)
    }
}

#[cfg(test)]
#[path = "../tests/unit/output_lines.rs"]
mod tests;
