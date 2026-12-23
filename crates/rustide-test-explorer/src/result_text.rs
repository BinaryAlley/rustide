//! The [`ResultText`] type.

use std::sync::Arc;

/// How many characters of a text of a result are kept (TESTEXP-130).
pub(crate) const LONGEST_TEXT: usize = 4_096;

/// A text that a test left behind, such as its message: its first [`LONGEST_TEXT`] characters, unchanged, and whether that is all of it. So a text of any
/// length makes neither the list nor a state slow.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ResultText {
    /// The part of the text that is kept.
    pub(crate) text: Arc<str>,
    /// Whether the text went on after that part.
    pub(crate) is_cut: bool,
}

impl ResultText {
    /// Keeps the first [`LONGEST_TEXT`] characters of `text`.
    pub(crate) fn new(text: &str) -> Self {
        let (kept, is_cut) = kept_part(text);
        Self { text: Arc::from(kept), is_cut }
    }

    /// Returns the first line of the kept part, which the list shows (TESTEXP-023).
    pub(crate) fn first_line(&self) -> &str {
        self.text.lines().next().unwrap_or_default()
    }
}

/// Returns the first [`LONGEST_TEXT`] characters of `text` and whether `text` went on after them. That is what a state holds of a text of any length,
/// a name or a path as well as a text of a result, and what the field beside it says (TESTEXP-130).
pub(crate) fn kept_part(text: &str) -> (&str, bool) {
    // A text of so few bytes has no more characters than that, so most texts are not gone through.
    if text.len() <= LONGEST_TEXT {
        return (text, false);
    }
    match text.char_indices().nth(LONGEST_TEXT) {
        Some((end, _)) => (text.get(..end).unwrap_or_default(), true),
        None => (text, false),
    }
}

/// The texts of the result of one test, each only if the test left it behind.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ResultTexts {
    /// The message of a failed test, or the reason of a skipped one.
    pub(crate) message: Option<ResultText>,
    /// The stack trace of a failed test.
    pub(crate) stack_trace: Option<ResultText>,
    /// What the test wrote.
    pub(crate) standard_output: Option<ResultText>,
}

impl ResultTexts {
    /// Keeps of each of the texts what a [`ResultText`] keeps.
    pub(crate) fn new(message: Option<&str>, stack_trace: Option<&str>, standard_output: Option<&str>) -> Self {
        Self { message: message.map(ResultText::new), stack_trace: stack_trace.map(ResultText::new), standard_output: standard_output.map(ResultText::new) }
    }
}

#[cfg(test)]
#[path = "../tests/unit/result_text.rs"]
mod tests;
