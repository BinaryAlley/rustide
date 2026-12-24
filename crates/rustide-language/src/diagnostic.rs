//! The [`Diagnostic`] and [`DocumentDiagnostics`] types.

use std::{cmp::Reverse, ops::Range, sync::Arc};

use rustide_text::ByteOffset;

/// An error, a warning or a message of the compiler about a place in a document (DIAG-004). Copies share its texts, so moving many of them along with an edit
/// is quick.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    /// Where it is, which can be empty.
    pub range: Range<ByteOffset>,
    /// How bad it is.
    pub severity: DiagnosticSeverity,
    /// The language's name for this kind of diagnostic, such as `CS0103`.
    pub id: Arc<str>,
    /// What is wrong, in the compiler's words.
    pub message: Arc<str>,
    /// The web address that explains this kind of diagnostic, if it has one.
    pub help_address: Option<Arc<str>>,
}

impl Diagnostic {
    /// Returns what orders the diagnostics of a document (DIAG-041): by where they begin, the longer before the shorter, the worse before the others, and by
    /// their id.
    pub fn order(&self) -> (ByteOffset, Reverse<ByteOffset>, DiagnosticSeverity, &str) {
        (self.range.start, Reverse(self.range.end), self.severity, &self.id)
    }
}

/// How bad a [`Diagnostic`] is, the worst first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DiagnosticSeverity {
    /// It stops a build.
    Error,
    /// It is likely wrong.
    Warning,
    /// It is only told.
    Message,
}

/// The diagnostics of a document, as a language service finds them (DIAG-041).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DocumentDiagnostics {
    /// The diagnostics, in [`Diagnostic::order`].
    pub diagnostics: Vec<Diagnostic>,
    /// How many more there are, which were too many to tell (DIAG-042).
    pub omitted_count: usize,
    /// Whether only the syntax was looked at, because it is not known what the document may refer to (DIAG-007).
    pub is_syntax_only: bool,
}
