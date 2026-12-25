//! The [`Nesting`] type.

/// How deep the lists and objects of a message may lie in each other for the message to be read, the message itself being the first (DEBUGRUN-026). What reads
/// and drops a message calls itself once for each level, so this is what keeps it from running out of stack.
pub(crate) const MAXIMUM_DEPTH: usize = 128;

/// Follows how deep in the lists and objects of a JSON text one is while its bytes pass, without a call for each level. Brackets inside of texts do not count.
///
/// Whether the text is valid is not checked. Up to the place where it stops being valid, the depth is right.
#[derive(Debug, Clone, Default)]
pub(crate) struct Nesting {
    /// How many brackets are open.
    depth: usize,
    /// Whether the next byte is inside of a text.
    is_in_text: bool,
    /// Whether the byte before was a backslash that belongs to the next one.
    is_escaped: bool,
}

impl Nesting {
    /// Takes the next byte.
    pub(crate) const fn take(&mut self, byte: u8) {
        if self.is_escaped {
            self.is_escaped = false;
        } else if self.is_in_text {
            self.is_escaped = byte == b'\\';
            self.is_in_text = byte != b'"';
        } else {
            match byte {
                b'"' => self.is_in_text = true,
                b'{' | b'[' => self.depth = self.depth.saturating_add(1),
                b'}' | b']' => self.depth = self.depth.saturating_sub(1),
                _ => {}
            }
        }
    }

    /// Returns how many lists and objects are open.
    pub(crate) const fn depth(&self) -> usize {
        self.depth
    }

    /// Returns whether nothing happens before the next quotation mark or backslash, because the next bytes are letters of a text.
    pub(crate) const fn is_passing_text(&self) -> bool {
        self.is_in_text && !self.is_escaped
    }
}

/// Returns whether the lists and objects of `message` lie more than [`MAXIMUM_DEPTH`] deep in each other.
pub(crate) fn is_nested_too_deeply(message: &[u8]) -> bool {
    let mut nesting = Nesting::default();
    message.iter().any(|byte| {
        nesting.take(*byte);
        nesting.depth() > MAXIMUM_DEPTH
    })
}

#[cfg(test)]
#[path = "../tests/unit/nesting.rs"]
mod tests;
