//! The [`ProjectChoices`] and [`UsedProjectKind`] types.

/// What the user chose for the projects that were created last, with which the dialog for the next one begins (NEWPROJ-030, NEWPROJ-112).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ProjectChoices {
    /// The folders in which new solutions were created, as full paths, the last one first.
    pub locations: Vec<String>,
    /// Whether the last new solution and its project went into the same directory.
    pub is_same_directory: bool,
    /// The kinds that projects were created of, the last one first.
    pub kinds: Vec<UsedProjectKind>,
}

/// A kind of project that a project was created of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsedProjectKind {
    /// The short name of the kind.
    pub kind: String,
    /// The language, or `None` when the kind is for none.
    pub language: Option<String>,
    /// What the .NET SDK names the kind by together with the language, or `None` when that is not known.
    pub group: Option<String>,
}
