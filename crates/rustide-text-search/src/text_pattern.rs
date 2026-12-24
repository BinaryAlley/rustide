//! The [`TextPattern`] type.

use std::fmt;

use regex::{Error, Regex, RegexBuilder};
use regex_syntax::ast::parse::ParserBuilder;

use crate::{
    TextQuery,
    expression_check::{MAXIMUM_NESTING, check_expression},
};

/// The most characters of a search text.
pub const MAXIMUM_TEXT_LENGTH: usize = 10_000;

/// The most characters of a regular expression. Checking one takes time that the user interface waits for.
const MAXIMUM_EXPRESSION_LENGTH: usize = 2_000;

/// The most bytes that a pattern may take when it is ready for searching.
const MAXIMUM_COMPILED_SIZE: usize = 64 * 1024 * 1024;

/// What is looked for, checked and not yet ready for searching, which can take long. Its form for debugging leaves the expression out, as that of a
/// [`TextQuery`] does.
#[derive(Clone, PartialEq, Eq)]
pub struct TextPattern {
    /// The regular expression that finds it.
    pub expression: String,
    /// Whether capitals and small letters differ.
    pub should_match_case: bool,
}

impl fmt::Debug for TextPattern {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("TextPattern").field("should_match_case", &self.should_match_case).finish_non_exhaustive()
    }
}

impl TextPattern {
    /// Checks `query`.
    ///
    /// # Errors
    ///
    /// Returns what is wrong with it, in one line (FINDFILES-004, FINDFILES-017).
    pub fn new(query: &TextQuery) -> Result<Self, String> {
        if query.text.is_empty() {
            return Err("There is no text to search for.".to_owned());
        }
        let maximum_length = if query.should_use_expressions { MAXIMUM_EXPRESSION_LENGTH } else { MAXIMUM_TEXT_LENGTH };
        if query.text.chars().nth(maximum_length).is_some() {
            return Err(format!("The search text is too long: it can have up to {maximum_length} characters."));
        }
        // The expression is checked as it was written, because `a)|(b` is valid between parentheses.
        let text = if query.should_use_expressions {
            check_expression(&query.text, query.should_match_case)?;
            query.text.clone()
        } else {
            regex::escape(&query.text)
        };
        let expression = if query.should_match_whole_word { whole_word(&text) } else { text };
        Ok(Self { expression, should_match_case: query.should_match_case })
    }

    /// Makes the pattern ready for searching. Call it off the user interface thread.
    ///
    /// `^` and `$` stand for the ends of lines, whichever of the three line breaks ends them, and a dot for any character of a line (FINDFILES-015).
    ///
    /// # Errors
    ///
    /// Returns that the pattern is too large.
    pub fn compile(&self) -> Result<Regex, String> {
        RegexBuilder::new(&self.expression)
            .case_insensitive(!self.should_match_case)
            .multi_line(true)
            .crlf(true)
            .size_limit(MAXIMUM_COMPILED_SIZE)
            // The group for whole words is one level more.
            .nest_limit(MAXIMUM_NESTING.saturating_add(2))
            .build()
            .map_err(|error| {
                tracing::warn!(kind = kind_of(&error), "a search pattern that was checked cannot be used");
                "The search text is too large to search with.".to_owned()
            })
    }
}

/// Returns what is wrong with an expression that the engine refused, for the log. The words of `error` repeat the expression, which can be kept from AI agents
/// (DEBUGRUN-082).
const fn kind_of(error: &Error) -> &'static str {
    if matches!(error, Error::CompiledTooBig(_)) { "it is too large" } else { "the engine does not know it" }
}

/// Returns the expression for `expression`, which is valid, between two places where no word goes on.
fn whole_word(expression: &str) -> String {
    let wrapped = format!(r"\b{{start-half}}(?:{expression})\b{{end-half}}");
    if ParserBuilder::new().nest_limit(MAXIMUM_NESTING.saturating_add(2)).build().parse(&wrapped).is_ok() {
        return wrapped;
    }
    // The expression ends in a comment, which takes everything behind it up to the end of its line.
    format!("\\b{{start-half}}(?:{expression}\n)\\b{{end-half}}")
}

#[cfg(test)]
#[path = "../tests/unit/text_pattern.rs"]
mod tests;
