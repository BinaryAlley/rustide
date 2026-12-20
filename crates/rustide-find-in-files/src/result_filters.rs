//! The [`ResultFilters`] type.

use std::{
    collections::HashSet,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use regex::Regex;
use rustide_text_search::{TextPattern, TextQuery};

use crate::{column_filters::ColumnFilters, file_filter::FileFilter, path_key::PathKey, search_result::SearchResult, searched_file::FoundFile};

/// The most characters that the search box for the results takes. What is typed there is made ready for searching while one types.
const MAXIMUM_TEXT_LENGTH: usize = 1_000;

/// What decides which results are shown (FINDFILES-072). A clone shares it.
#[derive(Debug, Clone, Default)]
pub(crate) struct ResultFilters {
    /// Whose results are shown.
    files: FileFilter,
    /// The keys of these files, or `None` when all are shown.
    file_keys: Option<Arc<HashSet<PathKey>>>,
    /// The text in the search box.
    text: String,
    /// The same ready for searching, or `None` while the box is empty.
    pattern: Option<Regex>,
    /// What is not shown of the columns.
    columns: ColumnFilters,
}

/// Which results of a file are shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ShownResults {
    /// Every one.
    All,
    /// Those at these indexes, which are in order.
    Only(Arc<[usize]>),
}

impl ResultFilters {
    /// Returns whose results are shown.
    pub(crate) const fn files(&self) -> FileFilter {
        self.files
    }

    /// Returns the text that the shown results have in their line or path.
    pub(crate) fn text(&self) -> &str {
        &self.text
    }

    /// Returns whether anything is filtered.
    pub(crate) fn is_active(&self) -> bool {
        self.has_more_than_text() || self.has_text()
    }

    /// Returns whether anything but the text in the search box filters, which Clear All Filters can take back then.
    pub(crate) fn has_more_than_text(&self) -> bool {
        self.files != FileFilter::AllFiles || self.columns.is_active()
    }

    /// Returns what is not shown of the columns.
    pub(crate) const fn columns(&self) -> &ColumnFilters {
        &self.columns
    }

    /// Returns what is not shown of the columns, to change it.
    pub(crate) const fn columns_mut(&mut self) -> &mut ColumnFilters {
        &mut self.columns
    }

    /// Returns whether a text is filtered by, which takes longer for each result than everything else.
    pub(crate) const fn has_text(&self) -> bool {
        self.pattern.is_some()
    }

    /// Shows only the results in the files that `filter` names, which are those with the keys `file_keys`. Returns whether these are others than before.
    pub(crate) fn set_files(&mut self, filter: FileFilter, file_keys: Option<HashSet<PathKey>>) -> bool {
        self.files = filter;
        let is_changed = self.file_keys.as_deref() != file_keys.as_ref();
        if is_changed {
            self.file_keys = file_keys.map(Arc::new);
        }
        is_changed
    }

    /// Shows only the results with `text` in their line or path, or all when it is empty. Capitals do not matter, and every character stands for itself.
    ///
    /// # Errors
    ///
    /// Returns that the text is too long.
    pub(crate) fn set_text(&mut self, text: &str) -> Result<(), String> {
        if text.chars().nth(MAXIMUM_TEXT_LENGTH).is_some() {
            return Err(format!("The text is too long: the results can be searched for up to {MAXIMUM_TEXT_LENGTH} characters."));
        }
        let query = TextQuery { text: text.to_owned(), should_match_case: false, should_match_whole_word: false, should_use_expressions: false };
        self.pattern = if text.is_empty() { None } else { Some(TextPattern::new(&query)?.compile()?) };
        self.text = query.text;
        Ok(())
    }

    /// Returns which results of `file` are shown, or `None` when none is, or when `is_stopped` was set meanwhile. Call it off the user interface thread for
    /// many results with a text.
    pub(crate) fn shown_in(&self, file: &FoundFile, is_stopped: &AtomicBool) -> Option<ShownResults> {
        if self.file_keys.as_ref().is_some_and(|keys| !keys.contains(&file.key)) {
            return None;
        }
        if self.columns.hide(file) {
            return None;
        }
        let Some(pattern) = self.pattern.as_ref().filter(|pattern| !pattern.is_match(&file.path.to_string_lossy())) else {
            return Some(ShownResults::All);
        };
        let results = &file.lines.results;
        let fits = |(index, result): (usize, &SearchResult)| pattern.is_match(&result.text).then_some(index);
        let fitting: Vec<usize> = results.iter().enumerate().take_while(|_| !is_stopped.load(Ordering::Relaxed)).filter_map(fits).collect();
        match fitting.len() {
            0 => None,
            count if count == results.len() => Some(ShownResults::All),
            _ => Some(ShownResults::Only(fitting.into())),
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/result_filters.rs"]
mod tests;
