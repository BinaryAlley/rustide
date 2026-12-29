//! What a quick action changes (specs/editor/quick-actions.md): [`QuickActionChanges`].

use std::{ops::Range, path::PathBuf};

use rustide_text::TextVersion;

/// What a [`crate::QuickAction`] would do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QuickActionChanges {
    /// It changes the texts of these files, each of which is named once.
    Files(Vec<ChangedFile>),
    /// It does the same, and makes a name that the user may want to choose, as when a method is extracted (QUICKACT-028).
    FilesWithNewName {
        /// The files.
        files: Vec<ChangedFile>,
        /// Where the name is.
        new_name: NewName,
    },
    /// It leaves the code as it is.
    Nothing,
    /// It does something that Rustide does not support.
    NotPossible(QuickActionObstacle),
    /// The list or the action is not known any more, or other code has changed since the list was made. A new list is needed.
    Expired,
}

/// Where the name is that a quick action has made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewName {
    /// The path of the file, which is one of those that change.
    pub path: PathBuf,
    /// Where the name begins in the text after the change.
    pub position: Utf16Place,
}

/// Why the changes of a quick action cannot be made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum QuickActionObstacle {
    /// It would make, remove or rename files.
    Files,
    /// It would change a project, its references or a file of another language.
    Project,
    /// It does something besides changing code.
    Other,
    /// It would change too much.
    TooMany,
}

/// What a change of several files does to one of them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangedFile {
    /// The absolute path of the file.
    pub path: PathBuf,
    /// The text that the edits are for.
    pub text: ChangedText,
    /// The edits, in order and not overlapping. Whether they fit the text is only known for the document that the action was asked for.
    pub edits: Vec<ChangedPlace>,
}

/// Which text of a [`ChangedFile`] its edits are for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChangedText {
    /// That of the open document at this version, as the language service was given it.
    Open(TextVersion),
    /// That of the file, which is not open, with this SHA-256 of the text in UTF-8, in lower-case hexadecimal.
    Closed(String),
}

/// An edit of a file whose text may not be known yet, so its place is counted as the language service counts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangedPlace {
    /// The replaced range.
    pub range: Range<Utf16Place>,
    /// The new text.
    pub text: String,
}

/// A place in a text, counted in UTF-16 code units from its start.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Utf16Place(u32);

impl Utf16Place {
    /// Creates a place `units` UTF-16 code units from the start of a text.
    pub const fn new(units: u32) -> Self {
        Self(units)
    }

    /// Returns the number of UTF-16 code units from the start of the text.
    pub const fn get(self) -> u32 {
        self.0
    }
}
