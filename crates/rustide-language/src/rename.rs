//! What is asked and answered about renaming a symbol (specs/editor/rename.md): [`RenameTarget`], [`RenamePlaces`] and [`RenameChanges`].

use std::{ops::Range, path::PathBuf};

use rustide_text::ByteOffset;

use crate::{ChangedFile, ChangedText, Utf16Place};

/// Which symbol is renamed, and where besides its uses in code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct RenameTarget {
    /// A place in the name, directly before it or directly behind it.
    pub position: ByteOffset,
    /// Whether the other methods of the same name in the type are renamed too (RENAME-009).
    pub has_overloads: bool,
    /// Whether the name is renamed in comments too.
    pub has_comments: bool,
    /// Whether the name is renamed in strings too.
    pub has_strings: bool,
}

/// What a rename would change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RenamePlaces {
    /// The symbol can be renamed.
    Found(RenamedSymbol),
    /// Nothing at the position can be renamed.
    NotRenamable(RenameObstacle),
    /// It would change too much at once (RENAME-027).
    TooMany,
}

/// A symbol that can be renamed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenamedSymbol {
    /// Its present name, without the sign that makes a keyword a name.
    pub name: String,
    /// Where the name stands at the position asked about, with that sign if it has one. It is one of the places in `files`.
    pub range: Range<ByteOffset>,
    /// Whether other methods with the same name can be renamed too.
    pub overloads: RenameOverloads,
    /// Whether the file asked about has the name of the symbol, when that is a type (RENAME-008).
    pub type_file: Option<RenameTypeFile>,
    /// The files that would change, each named once.
    pub files: Vec<RenamedFile>,
}

/// What is known about the other methods of the same name in the type (RENAME-009).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RenameOverloads {
    /// There are none.
    None,
    /// They are renamed too when [`RenameTarget::has_overloads`] says so.
    Optional,
    /// The name stands for all of them, so they are always renamed too.
    Always,
}

/// How the name of a type and that of its file go together (RENAME-008).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RenameTypeFile {
    /// The file has the name of the type.
    Same,
    /// It has another one.
    Different,
}

/// The places of a symbol's name in one file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenamedFile {
    /// The absolute path of the file.
    pub path: PathBuf,
    /// The text that the places are in.
    pub text: ChangedText,
    /// The places, in order and not overlapping. Whether they fit the text is only known for the document that was asked about.
    pub places: Vec<RenamePlace>,
}

/// A place where a name stands that a rename would change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenamePlace {
    /// Where the name is.
    pub range: Range<Utf16Place>,
    /// What it is part of.
    pub kind: RenamePlaceKind,
}

/// What the name at a [`RenamePlace`] is part of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RenamePlaceKind {
    /// Code, or a reference in a documentation comment.
    Code,
    /// The words of a comment.
    Comment,
    /// A string.
    String,
}

/// Why nothing at a position can be renamed (RENAME-003).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum RenameObstacle {
    /// There is no name, or it means nothing that can be renamed.
    NoName,
    /// The symbol with this name comes from a library, or belongs together with one that does.
    Library(String),
}

/// How a symbol gets a new name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RenameChanges {
    /// These edits rename it.
    Renamed {
        /// What changes in each file, each named once. A place of [`RenamePlaces`] can be without an edit, where its text stays right.
        files: Vec<ChangedFile>,
        /// The places in the texts before the rename whose meaning would change or become unclear.
        conflicts: Vec<RenameConflict>,
        /// Whether there are more conflicts than `conflicts` has.
        has_more_conflicts: bool,
    },
    /// The new name cannot be a name (RENAME-013).
    InvalidName,
    /// Nothing at the position can be renamed.
    NotRenamable(RenameObstacle),
    /// It would change too much at once (RENAME-027).
    TooMany,
}

/// A place that a new name brings into conflict (RENAME-016).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenameConflict {
    /// The absolute path of the file.
    pub path: PathBuf,
    /// Where it is, in the text before the rename.
    pub range: Range<Utf16Place>,
}
