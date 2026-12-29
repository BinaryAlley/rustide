//! The [`LiveReport`] type.

use std::{path::Path, sync::Arc};

use rustide_language::{Diagnostic, DiagnosticSeverity, DocumentDiagnostics};
use rustide_text::TextSnapshot;

use crate::{EntryPlace, EntryProject, ErrorListEntry, Severity, SourcePosition};

/// What is wrong in an open document now, for the Error List (DIAG-050). Making one costs next to nothing: the text and what was found in it are shared, and
/// the entries are made of them in the background.
#[derive(Debug, Clone)]
pub struct LiveReport {
    /// The text of the document.
    pub snapshot: TextSnapshot,
    /// What was found in it, with places in this text.
    pub found: Arc<DocumentDiagnostics>,
    /// The project of the file, or `None` when it is in none or in several (DIAG-052).
    pub project: Option<EntryProject>,
}

impl LiveReport {
    /// Returns whether the compiler has said everything that it finds in the document, so that what it said in a build is out of date (DIAG-053).
    pub(crate) fn replaces_build(&self) -> bool {
        !self.found.is_syntax_only && self.found.omitted_count == 0
    }

    /// Returns the entries for the document at `path`, in the order of the text.
    pub(crate) fn entries(&self, path: &Path) -> impl Iterator<Item = ErrorListEntry> {
        self.found.diagnostics.iter().map(move |diagnostic| self.entry(path, diagnostic))
    }

    /// Returns the entry of `diagnostic` of the document at `path`.
    fn entry(&self, path: &Path, diagnostic: &Diagnostic) -> ErrorListEntry {
        let position = |offset| Some(SourcePosition::of(offset, &self.snapshot));
        ErrorListEntry {
            severity: match diagnostic.severity {
                DiagnosticSeverity::Error => Severity::Error,
                DiagnosticSeverity::Warning => Severity::Warning,
                DiagnosticSeverity::Message => Severity::Message,
            },
            code: Some(diagnostic.id.to_string()),
            description: diagnostic.message.to_string(),
            project: self.project.clone(),
            place: Some(EntryPlace { path: path.to_path_buf(), start: position(diagnostic.range.start), end: position(diagnostic.range.end) }),
            tool: None,
            help_address: diagnostic.help_address.as_deref().map(str::to_owned),
            explanation: None,
        }
    }
}
