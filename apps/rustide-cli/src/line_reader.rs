//! The [`LineReader`] type.

use std::io::{self, BufRead, Read};

/// Reads newline-delimited messages from an input, never holding more than a set number of bytes of one line in
/// memory.
#[derive(Debug)]
pub(crate) struct LineReader<Input> {
    /// The input the lines come from.
    input: Input,
    /// The most bytes a line may have, not counting its line ending.
    maximum_length: usize,
}

impl<Input: BufRead> LineReader<Input> {
    /// Creates a reader of `input` that refuses lines longer than `maximum_length` bytes.
    pub(crate) const fn new(input: Input, maximum_length: usize) -> Self {
        Self { input, maximum_length }
    }

    /// Returns the next line without its line ending, or `None` when the input has ended.
    ///
    /// A line longer than the maximum is skipped to its end and returned as [`Line::TooLong`], so the reader can go on
    /// with the line after it.
    ///
    /// # Errors
    ///
    /// Returns the input's error when reading fails.
    pub(crate) fn next_line(&mut self) -> io::Result<Option<Line>> {
        let mut line = Vec::new();
        // One byte more than the maximum makes room for the newline of a line that is exactly as long as allowed.
        let read_limit = u64::try_from(self.maximum_length).unwrap_or(u64::MAX).saturating_add(1);
        let byte_count = (&mut self.input).take(read_limit).read_until(b'\n', &mut line)?;
        if byte_count == 0 {
            return Ok(None);
        }
        if line.last() == Some(&b'\n') {
            line.pop();
            if line.last() == Some(&b'\r') {
                line.pop();
            }
            return Ok(Some(Line::Complete(line)));
        }
        if line.len() <= self.maximum_length {
            // The input ended without a final newline.
            return Ok(Some(Line::Complete(line)));
        }
        self.skip_rest_of_line()?;
        Ok(Some(Line::TooLong))
    }

    /// Consumes the input up to and including the next newline, or to its end, without keeping it.
    fn skip_rest_of_line(&mut self) -> io::Result<()> {
        loop {
            let buffer = self.input.fill_buf()?;
            if buffer.is_empty() {
                return Ok(());
            }
            let newline_position = buffer.iter().position(|byte| *byte == b'\n');
            let buffer_length = buffer.len();
            match newline_position {
                Some(position) => {
                    self.input.consume(position.saturating_add(1));
                    return Ok(());
                }
                None => self.input.consume(buffer_length),
            }
        }
    }
}

/// One line of input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Line {
    /// The line's bytes, without the line ending.
    Complete(Vec<u8>),
    /// The line was longer than the maximum, and was skipped.
    TooLong,
}

#[cfg(test)]
#[path = "../tests/unit/line_reader.rs"]
mod tests;
