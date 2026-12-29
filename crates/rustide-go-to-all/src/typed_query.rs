//! The [`TypedQuery`] type.

use crate::search_filter::SearchFilter;

/// How many bytes every prefix has ([`SearchFilter::prefix`]).
const PREFIX_LENGTH: usize = 2;

/// What the text in the field asks for: a filter, what to look for, and a line when it ends in one (GOTOALL-006, GOTOALL-009).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TypedQuery {
    /// The filter whose prefix the text begins with.
    pub(crate) filter: Option<SearchFilter>,
    /// The text behind the prefix, as it was typed.
    pub(crate) text: String,
}

/// A line of a file that the text names, as in `program:20` and `basket(12,5)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LinePlace {
    /// A part of the file's name; empty for the active document.
    pub(crate) file: String,
    /// The line, counted from 1.
    pub(crate) line: u32,
    /// The column, counted from 1.
    pub(crate) column: Option<u32>,
}

impl TypedQuery {
    /// Reads `typed`, the whole text of the field.
    pub(crate) fn of(typed: &str) -> Self {
        let start = typed.get(..PREFIX_LENGTH);
        let filter = SearchFilter::ALL.into_iter().find(|filter| start.is_some_and(|prefix| prefix.eq_ignore_ascii_case(filter.prefix())));
        let text = if filter.is_some() { typed.get(PREFIX_LENGTH..).unwrap_or_default() } else { typed };
        Self { filter, text: text.to_owned() }
    }

    /// Returns the whole text of the field for `text` under `filter`.
    pub(crate) fn typed(filter: Option<SearchFilter>, text: &str) -> String {
        format!("{}{text}", filter.map_or("", SearchFilter::prefix))
    }

    /// Returns where the text behind the prefix begins in the whole text of the field.
    pub(crate) const fn text_start(&self) -> usize {
        if self.filter.is_some() { PREFIX_LENGTH } else { 0 }
    }

    /// Returns whether nothing was typed that could be looked for. White space counts only for lines of text.
    pub(crate) fn is_empty(&self) -> bool {
        if self.filter == Some(SearchFilter::Text) { self.text.is_empty() } else { self.text.trim().is_empty() }
    }

    /// Returns whether what `filter` stands for is looked for.
    pub(crate) fn wants(&self, filter: SearchFilter) -> bool {
        match self.filter {
            None => true,
            Some(SearchFilter::Symbols) => matches!(filter, SearchFilter::Types | SearchFilter::Members | SearchFilter::Symbols),
            Some(limit) => limit == filter,
        }
    }

    /// Returns the line that the text names, if it ends in one and files are looked for.
    pub(crate) fn line_place(&self) -> Option<LinePlace> {
        if !self.wants(SearchFilter::Files) {
            return None;
        }
        let text = self.text.trim();
        if let Some((file, numbers)) = text.strip_suffix(')').and_then(|open| open.rsplit_once('(')) {
            let (line, column) = match numbers.split_once(',') {
                Some((line, column)) => (line, Some(number(column)?)),
                None => (numbers, None),
            };
            return Some(LinePlace { file: file.trim().to_owned(), line: number(line)?, column });
        }
        let (file, line) = text.rsplit_once(':')?;
        Some(LinePlace { file: file.trim().to_owned(), line: number(line)?, column: None })
    }
}

/// Returns the number, counted from 1, that `text` is. One that is too large is the largest.
fn number(text: &str) -> Option<u32> {
    let digits = text.trim();
    let is_number = !digits.is_empty() && digits.chars().all(|character| character.is_ascii_digit());
    is_number.then(|| digits.parse().unwrap_or(u32::MAX)).filter(|value| *value > 0)
}

#[cfg(test)]
#[path = "../tests/unit/typed_query.rs"]
mod tests;
