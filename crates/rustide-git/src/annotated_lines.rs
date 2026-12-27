//! The [`AnnotatedLines`] type: what Git says of the last change of some lines of a file (GITLINK-040).

use std::{ops::Range, sync::Arc, time::SystemTime};

use crate::{CommitPerson, RepositoryPath};

/// Lines of a file that follow each other and that one commit changed last.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnnotatedLines {
    /// The commit.
    pub commit: Arc<AnnotatedCommit>,
    /// The path that the file has in that commit, which is another one when it was moved since.
    pub path: RepositoryPath,
    /// The number of the first of the lines in the file as that commit has it, from 0.
    pub original_first_line: usize,
    /// The lines in the version that was asked about, from 0. Git counts line feeds and nothing else.
    pub lines: Range<usize>,
    /// The version that the commit has changed, or `None` when the file begins with it, or the history on this computer does.
    pub previous: Option<PreviousVersion>,
}

/// The version of a file before a commit changed it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviousVersion {
    /// The id of the parent that has it.
    pub commit: String,
    /// The path that the file has there.
    pub path: RepositoryPath,
}

/// What the note beside a line says of its commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnnotatedCommit {
    /// The whole id.
    pub id: String,
    /// Who wrote it.
    pub author: CommitPerson,
    /// When it was written, unless Git tells no date that this computer knows.
    pub author_date: Option<SystemTime>,
    /// The first line of its message.
    pub summary: String,
    /// Whether the history that is on this computer begins here although there is more on the server, so that the lines can be older (GITLINK-044).
    pub is_history_cut_off: bool,
}

/// Which version of a file Git is asked about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnnotationRequest {
    /// The commit that has the version.
    pub commit: String,
    /// The path of the file in it, spelled as the commit has it.
    pub path: RepositoryPath,
    /// How many lines the version has, as Git counts them.
    pub line_count: usize,
    /// The lines to ask about before all others, from 0, such as those in view, or `None` when there is no need to hurry with any.
    pub first_lines: Option<Range<usize>>,
}
