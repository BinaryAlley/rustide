//! The [`OrganizedImports`] type and what belongs to it.

use crate::FormattedCode;

/// What [`crate::LanguageDocument::organize_imports`] does with the imports of a document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportsAction {
    /// They are sorted.
    Sort,
    /// Those that nothing needs are removed, and the rest is sorted.
    RemoveAndSort,
}

/// The edits that put the imports of a document in order, and what they do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrganizedImports {
    /// The edits. Unlike those of formatting they move and remove code, but only imports.
    pub code: FormattedCode,
    /// What the edits do, and what they do not.
    pub report: ImportsReport,
}

/// What became of the imports of a document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportsReport {
    /// How many were removed.
    pub removed_count: u32,
    /// What was not done.
    pub left_undone: Vec<ImportsLeftUndone>,
}

/// What was not done with the imports of a document, and why (USINGS-042).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportsLeftUndone {
    /// None was removed: the language service has not loaded a project with the file.
    NoProject,
    /// None was removed: the project lacks the library with the basic types.
    MissingReferences,
    /// Some were not removed: they are marked with an error themselves.
    Errors,
    /// None was removed: the projects of the file need different ones.
    OtherProjects,
    /// Some were not sorted: preprocessor directives stand between them.
    PreprocessorDirectives,
}
