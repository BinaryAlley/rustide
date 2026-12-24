//! The [`FileOperation`] type.

use rustide_commands::Guarded;
use rustide_text_search::TextQuery;

use crate::{box_place::BoxPlace, searched_text::SearchedText};

/// Something that Find in Files does for a box which searches more than its document (QUICKFIND-035), until it has ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FileOperation {
    /// The number of the operation in Find in Files.
    pub(crate) operation: u64,
    /// The text whose box it is.
    pub(crate) text: SearchedText,
    /// What it looks for, with what an agent needs to read it.
    pub(crate) query: Guarded<TextQuery>,
    /// Where.
    pub(crate) place: BoxPlace,
    /// What it does.
    pub(crate) goal: FileGoal,
}

/// What an operation in files does with the matches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FileGoal {
    /// It goes to the next or the previous one.
    GoTo {
        /// The number of the step in Quick Find.
        step: u64,
        /// Where the focus was when it began.
        focus: FocusPlace,
        /// Whether it replaces the selected match before that.
        is_replacement: bool,
    },
    /// It lists them.
    List,
    /// It replaces them.
    Replace {
        /// The number of the step in Quick Find.
        step: u64,
    },
}

/// Where the keyboard focus is, as far as a step from file to file has to know it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FocusPlace {
    /// In the text of a document.
    Document,
    /// In the search text of the box.
    SearchText,
    /// In the new text of the box.
    NewText,
    /// Somewhere else, such as in a tool window, where it stays (QUICKFIND-011).
    Elsewhere,
}

impl FileOperation {
    /// Returns the number of the step in Quick Find, or `None` for Find All, which is none.
    pub(crate) const fn step(&self) -> Option<u64> {
        match self.goal {
            FileGoal::GoTo { step, .. } | FileGoal::Replace { step } => Some(step),
            FileGoal::List => None,
        }
    }
}
