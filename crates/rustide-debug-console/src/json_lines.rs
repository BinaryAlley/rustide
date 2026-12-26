//! The [`JsonLines`] type.

use std::mem;

use serde::de::DeserializeOwned;

use crate::ConsoleError;

/// Reads messages out of the bytes of a connection, where each is one line of JSON (DEBUGRUN-147). Both sides of a conversation read with it.
#[derive(Debug, Default)]
pub(crate) struct JsonLines {
    /// The line that has not ended yet.
    line: Vec<u8>,
}

impl JsonLines {
    /// Takes bytes from the front of `bytes`, up to the end of a line of at most `limit` bytes, and returns its message; `None` when all are taken and the
    /// line has not ended. The caller says the limit again for every line, because it depends on what was said before.
    ///
    /// # Errors
    ///
    /// Returns [`ConsoleError::TooLong`] or [`ConsoleError::InvalidMessage`]. Nothing is to be read after either.
    pub(crate) fn next<Message: DeserializeOwned>(&mut self, bytes: &mut &[u8], limit: usize) -> Result<Option<Message>, ConsoleError> {
        let all = *bytes;
        let end = all.iter().position(|byte| *byte == b'\n');
        let (content, rest) = end.and_then(|position| all.split_at_checked(position)).unwrap_or((all, &[]));
        if self.line.len().saturating_add(content.len()) > limit {
            return Err(ConsoleError::TooLong { limit });
        }
        self.line.extend_from_slice(content);
        *bytes = rest.strip_prefix(b"\n").unwrap_or(rest);
        if end.is_none() {
            return Ok(None);
        }
        // What the parser says about a line can repeat it, so it goes no further (DEBUGRUN-149).
        serde_json::from_slice(&mem::take(&mut self.line)).map(Some).map_err(|_| ConsoleError::InvalidMessage)
    }

    /// Returns whether a line has begun that has not ended.
    pub(crate) const fn is_in_a_line(&self) -> bool {
        !self.line.is_empty()
    }
}
