//! The [`SearchProgress`] type.

use std::{collections::BTreeMap, mem};

use crate::{
    matching_lines::{MAXIMUM_RESULT_COUNT, MAXIMUM_RESULT_SIZE},
    searched_file::{FoundFile, SearchedFile, UnreadFile},
};

/// The most unread files that are named (FINDFILES-041).
const MAXIMUM_UNREAD_NAME_COUNT: usize = 1_000;

/// The most bytes that the names and reasons of unread files take together: 1 MiB. They are in every answer to an agent, whatever part of the results it asks
/// for.
const MAXIMUM_UNREAD_NAME_SIZE: usize = 1024 * 1024;

/// What the threads of a search have found out, put in order.
///
/// Files are searched several at a time and end in any order. Their results are handed out in the order of the files: those of a file wait until every file
/// before it has ended, so that a result that shows never moves. As many results are kept as fit, always the first ones of the whole list, whichever file was
/// ready first.
#[derive(Debug, Default)]
pub(crate) struct SearchProgress {
    /// The files that have ended while one before them has not, by their position.
    waiting: BTreeMap<usize, SearchedFile>,
    /// The position of the first file that has not ended.
    next_position: usize,
    /// How many results are kept, those that were handed out included.
    kept_count: usize,
    /// The memory that they take.
    kept_size: usize,
    /// The position of the first file from which results were left out, so that those of later files are too.
    first_cut: Option<usize>,
    /// What is ready to be handed out.
    ready: SearchBatch,
    /// How many unread files were named, and the bytes that took.
    named_unread: (usize, usize),
}

/// The results that came since the last time, in their order, with the numbers that belong to them.
#[derive(Debug, Default)]
pub(crate) struct SearchBatch {
    /// The files with results.
    pub(crate) files: Vec<FoundFile>,
    /// What these and the files without results add to the numbers.
    pub(crate) counts: SearchCounts,
    /// The unread files that are named.
    pub(crate) unread_files: Vec<UnreadFile>,
}

/// The numbers of a search (FINDFILES-031).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SearchCounts {
    /// How many lines have a match.
    pub(crate) matching_lines: u64,
    /// How many files do.
    pub(crate) matching_files: u64,
    /// How many files were searched.
    pub(crate) searched_files: u64,
    /// How many files could not be read.
    pub(crate) unread_files: u64,
}

impl SearchProgress {
    /// Returns whether results in the file at `position` can still be among those that are kept.
    pub(crate) fn can_keep_results_at(&self, position: usize) -> bool {
        self.first_cut.is_none_or(|cut| position < cut)
    }

    /// Takes note of what was found out about the file at `position`.
    pub(crate) fn add(&mut self, position: usize, mut file: SearchedFile) {
        if !self.can_keep_results_at(position) {
            file.drop_results();
        }
        if let Some(found) = file.found() {
            self.kept_count = self.kept_count.saturating_add(found.lines.results.len());
            self.kept_size = self.kept_size.saturating_add(found.lines.size);
        }
        self.waiting.insert(position, file);
        self.leave_out_the_last();
        while let Some(next) = self.waiting.remove(&self.next_position) {
            self.next_position = self.next_position.saturating_add(1);
            self.hand_out(next);
        }
    }

    /// Returns whether there is something that was not taken yet.
    pub(crate) fn has_news(&self) -> bool {
        self.ready.counts != SearchCounts::default()
    }

    /// Takes what came since the last time.
    pub(crate) fn take(&mut self) -> SearchBatch {
        mem::take(&mut self.ready)
    }

    /// Leaves out results from the end of the list until the others fit. Those that were handed out stay: they are the first ones, and they fitted.
    fn leave_out_the_last(&mut self) {
        for (position, file) in self.waiting.iter_mut().rev() {
            if self.kept_count <= MAXIMUM_RESULT_COUNT && self.kept_size <= MAXIMUM_RESULT_SIZE {
                return;
            }
            let Some(found) = file.found_mut() else { continue };
            while self.kept_count > MAXIMUM_RESULT_COUNT || self.kept_size > MAXIMUM_RESULT_SIZE {
                let Some(last) = found.lines.results.pop() else { break };
                self.kept_count = self.kept_count.saturating_sub(1);
                self.kept_size = self.kept_size.saturating_sub(last.size());
            }
            self.first_cut = Some(*position);
            if found.lines.results.is_empty() {
                file.drop_results();
            }
        }
    }

    /// Makes `file`, the next one in order, ready to be taken.
    fn hand_out(&mut self, file: SearchedFile) {
        let counts = &mut self.ready.counts;
        match file {
            SearchedFile::Searched { matching_line_count, found } => {
                counts.searched_files = counts.searched_files.saturating_add(1);
                counts.matching_lines = counts.matching_lines.saturating_add(matching_line_count);
                counts.matching_files = counts.matching_files.saturating_add(u64::from(matching_line_count > 0));
                self.ready.files.extend(found.map(|boxed| *boxed));
            }
            SearchedFile::Unread(unread) => {
                counts.unread_files = counts.unread_files.saturating_add(1);
                let (name_count, name_size) = self.named_unread;
                let size = name_size.saturating_add(unread.path.as_os_str().len()).saturating_add(unread.reason.len());
                if name_count < MAXIMUM_UNREAD_NAME_COUNT && size <= MAXIMUM_UNREAD_NAME_SIZE {
                    self.named_unread = (name_count.saturating_add(1), size);
                    self.ready.unread_files.push(unread);
                }
            }
            SearchedFile::LeftOut => {}
        }
    }
}

impl SearchCounts {
    /// Returns the sum of these numbers and `others`.
    pub(crate) const fn plus(self, others: Self) -> Self {
        Self {
            matching_lines: self.matching_lines.saturating_add(others.matching_lines),
            matching_files: self.matching_files.saturating_add(others.matching_files),
            searched_files: self.searched_files.saturating_add(others.searched_files),
            unread_files: self.unread_files.saturating_add(others.unread_files),
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/search_progress.rs"]
mod tests;
