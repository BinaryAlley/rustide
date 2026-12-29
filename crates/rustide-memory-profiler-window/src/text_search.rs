//! The [`TextSearch`] type.

use std::ops::Range;

use regex::Regex;
use rustide_heap_snapshot::ObjectNumber;
use rustide_text_search::{TextPattern, TextQuery};
use rustide_workspace::KeptHeap;

use crate::name_filter::NameFilter;

/// How the filter of a table of objects looks through the texts of strings, and whether it is a regular expression (MEMPROF-062).
#[derive(Debug, Clone, Default)]
pub(crate) struct TextSearch {
    /// Whether what was typed is a regular expression, which has to match names and addresses too.
    pub(crate) is_expression: bool,
    /// Whether the texts are looked through, so that the rows tell something of them (MEMPROF-144).
    pub(crate) looks_in_texts: bool,
    /// What finds the text, or why it cannot be used, once that is worked out.
    pattern: Option<Result<Regex, String>>,
}

impl TextSearch {
    /// Makes ready what finds `typed`. This can take long, so it runs in the background.
    pub(crate) fn prepare(&mut self, typed: &NameFilter) {
        let expression = if self.is_expression { typed.text().to_owned() } else { expression_of(typed.text()) };
        let is_needed = (self.is_expression || self.looks_in_texts) && !typed.is_empty() && !expression.is_empty();
        self.pattern = is_needed.then(|| {
            let query = TextQuery { text: expression, should_match_case: false, should_match_whole_word: false, should_use_expressions: true };
            TextPattern::new(&query)?.compile()
        });
    }

    /// Returns why nothing can be found, if what was typed cannot be used.
    pub(crate) fn problem(&self) -> Option<&str> {
        self.pattern.as_ref()?.as_ref().err().map(String::as_str)
    }

    /// Returns the parts of `text` that it finds, in bytes and in their order, or `None` when `text` does not match or [`Self::prepare`] was not called.
    pub(crate) fn find(&self, text: &str) -> Option<Vec<Range<usize>>> {
        let pattern = self.pattern()?;
        pattern.is_match(text).then(|| pattern.find_iter(text).map(|found| found.range()).filter(|part| !part.is_empty()).collect())
    }

    /// Returns whether `object` of `heap` is a string in whose text it finds something. `buffer` is room for the text, so that many can be read without
    /// asking for memory each time.
    pub(crate) fn finds_text_of(&self, heap: &KeptHeap, object: ObjectNumber, buffer: &mut String) -> bool {
        let Some(pattern) = self.pattern().filter(|_| self.looks_in_texts) else { return false };
        heap.values_of(object).is_some_and(|values| values.read_text(buffer)) && pattern.is_match(buffer)
    }

    /// Returns what finds the text, if that is ready and can be used.
    fn pattern(&self) -> Option<&Regex> {
        self.pattern.as_ref()?.as_ref().ok()
    }
}

/// Returns the regular expression for `typed`: its pieces between `*` in their order with any text between them, also over the ends of lines.
fn expression_of(typed: &str) -> String {
    let pieces = typed.trim().split('*').filter(|piece| !piece.is_empty());
    pieces.map(regex::escape).collect::<Vec<_>>().join("(?s:.*?)")
}

#[cfg(test)]
#[path = "../tests/unit/text_search.rs"]
mod tests;
