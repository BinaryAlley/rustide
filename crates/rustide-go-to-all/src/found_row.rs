//! The [`FoundRow`] type.

use std::{ops::Range, path::PathBuf, sync::Arc};

use rustide_host_protocol::{CompletionEntryKind, Declaration};
use rustide_platform::PathDestination;
use rustide_user_interface::{FileAccess, OUTSIDE_PROJECT};
use rustide_workspace::SourcePosition;

use crate::solution_files::NamedProject;

/// What a row stands for. The order is that of matches of the same quality (GOTOALL-010).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum RowKind {
    /// A type.
    Type,
    /// A member of a type.
    Member,
    /// A file, or a line of one that was named.
    File,
    /// A line of text.
    Line,
    /// A file that was open last (GOTOALL-005).
    RecentFile,
}

/// A row of the results (GOTOALL-011).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FoundRow {
    /// What it stands for.
    pub(crate) kind: RowKind,
    /// The name of its icon.
    pub(crate) icon: &'static str,
    /// The first line: the name, with the types of the parameters, or the line of text.
    pub(crate) title: String,
    /// The parts of the first line that match, as bytes.
    pub(crate) title_marks: Vec<Range<usize>>,
    /// What is at the right end of the first line.
    pub(crate) detail: String,
    /// What the second line says.
    pub(crate) place: RowPlace,
    /// The file.
    pub(crate) path: PathBuf,
    /// Where the name or the match begins in the file; `None` for a file as a whole.
    pub(crate) position: Option<SourcePosition>,
    /// How long the name or the match is there, in UTF-16 code units.
    pub(crate) length: u32,
}

/// What the second line of a row says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RowPlace {
    /// The path of the file in the solution.
    Path {
        /// The path.
        text: String,
        /// The parts that match, as bytes.
        marks: Vec<Range<usize>>,
    },
    /// Where something is declared.
    Declared {
        /// The types around it; empty for a type that is in none.
        container: String,
        /// The project.
        project: Option<Arc<NamedProject>>,
    },
}

/// What tells a row from the others, also after another search.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RowIdentity {
    /// What the row stands for.
    kind: RowKind,
    /// The file.
    path: PathBuf,
    /// The first line.
    title: String,
    /// Where it is in the file. It counts only for a line, because a declaration moves while the user types above it.
    position: Option<SourcePosition>,
}

impl RowKind {
    /// Returns the name in the state.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Type => "type",
            Self::Member => "member",
            Self::File => "file",
            Self::Line => "line",
            Self::RecentFile => "recent-file",
        }
    }

    /// Returns whether a declaration with the icon `icon` is a type or a member.
    pub(crate) const fn of_declaration(icon: CompletionEntryKind) -> Self {
        match icon {
            CompletionEntryKind::Class
            | CompletionEntryKind::Structure
            | CompletionEntryKind::Interface
            | CompletionEntryKind::Enum
            | CompletionEntryKind::Delegate => Self::Type,
            CompletionEntryKind::Namespace
            | CompletionEntryKind::Constant
            | CompletionEntryKind::Field
            | CompletionEntryKind::Event
            | CompletionEntryKind::Property
            | CompletionEntryKind::Method
            | CompletionEntryKind::ExtensionMethod
            | CompletionEntryKind::LocalOrParameter
            | CompletionEntryKind::Keyword
            | CompletionEntryKind::Snippet
            | CompletionEntryKind::EnumMember
            | CompletionEntryKind::Other => Self::Member,
        }
    }
}

impl RowPlace {
    /// Returns what the second line says to somebody with `access`: an agent is not told the name of a project that it may not use.
    pub(crate) fn text(&self, access: &FileAccess) -> String {
        match self {
            Self::Path { text, .. } => text.clone(),
            Self::Declared { container, project } => {
                let project = project
                    .as_ref()
                    .map(|named| if access.check(&named.path, None).is_ok() { format!("project {}", named.name) } else { OUTSIDE_PROJECT.to_owned() });
                match (container.is_empty(), project) {
                    (true, project) => project.unwrap_or_default(),
                    (false, Some(project)) => format!("in {container} ({project})"),
                    (false, None) => format!("in {container}"),
                }
            }
        }
    }

    /// Returns the parts of the second line that match.
    pub(crate) fn marks(&self) -> &[Range<usize>] {
        match self {
            Self::Path { marks, .. } => marks,
            Self::Declared { .. } => &[],
        }
    }
}

impl FoundRow {
    /// Returns the row for `declaration` in the file at `path`, whose name is `file_name`, with `title_marks` in its name.
    pub(crate) fn of_declaration(
        declaration: &Declaration,
        title_marks: Vec<Range<usize>>,
        (path, file_name): (PathBuf, String),
        project: Option<Arc<NamedProject>>,
    ) -> Self {
        Self {
            kind: RowKind::of_declaration(declaration.icon),
            icon: declaration_icon(declaration.icon),
            title: format!("{}{}", declaration.name, declaration.signature),
            title_marks,
            detail: file_name,
            place: RowPlace::Declared { container: declaration.container.clone(), project },
            path,
            position: Some(SourcePosition { line: declaration.line, column: Some(declaration.column) }),
            length: length_of(&declaration.name),
        }
    }

    /// Returns what tells the row from the others.
    pub(crate) fn identity(&self) -> RowIdentity {
        let position = if self.kind == RowKind::Line { self.position } else { None };
        RowIdentity { kind: self.kind, path: self.path.clone(), title: self.title.clone(), position }
    }

    /// Returns whether somebody with `access` may know of the row. `destination` is where the path was found to lead; an agent is told nothing before somebody
    /// has looked (GOTOALL-021).
    pub(crate) fn is_for(&self, access: &FileAccess, destination: Option<&PathDestination>) -> bool {
        access.check_told_file(&self.path, destination).is_ok()
    }
}

/// Returns the length of `text` in UTF-16 code units.
pub(crate) fn length_of(text: &str) -> u32 {
    u32::try_from(text.encode_utf16().count()).unwrap_or(u32::MAX)
}

/// Returns the name of the icon of a declaration, which is the one that the completion list has for it.
const fn declaration_icon(icon: CompletionEntryKind) -> &'static str {
    match icon {
        CompletionEntryKind::Namespace => "completion-namespace",
        CompletionEntryKind::Class => "completion-class",
        CompletionEntryKind::Structure => "completion-structure",
        CompletionEntryKind::Interface => "completion-interface",
        CompletionEntryKind::Enum => "completion-enum",
        CompletionEntryKind::Delegate => "completion-delegate",
        CompletionEntryKind::Constant => "completion-constant",
        CompletionEntryKind::Field => "completion-field",
        CompletionEntryKind::Event => "completion-event",
        CompletionEntryKind::Property => "wrench",
        CompletionEntryKind::ExtensionMethod => "completion-extension-method",
        CompletionEntryKind::LocalOrParameter => "completion-local",
        CompletionEntryKind::Keyword => "completion-keyword",
        CompletionEntryKind::Snippet => "completion-snippet",
        CompletionEntryKind::EnumMember => "completion-enum-member",
        CompletionEntryKind::Method | CompletionEntryKind::Other => "completion-method",
    }
}
