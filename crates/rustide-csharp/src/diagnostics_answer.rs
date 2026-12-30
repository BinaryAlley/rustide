//! What the language host says is wrong in a text, checked and turned into the diagnostics of the editor (DIAG-041 to DIAG-043).

use std::{ops::Range, sync::Arc};

use rustide_host_protocol::{CodeDiagnostic, CodeDiagnosticSeverity, Utf16Offset};
use rustide_language::{Diagnostic, DiagnosticSeverity, DocumentDiagnostics};
use rustide_text::{ByteOffset, TextSnapshot};

use crate::csharp_language_service::exact_range;

/// How many diagnostics of a document are kept (DIAG-042).
const MAX_DIAGNOSTICS: usize = 1_000;

/// How long a message may be, in UTF-16 code units (DIAG-042).
const MAX_MESSAGE_LENGTH: usize = 10_000;

/// What ends a message that was cut. It is one code unit long.
const CUT: char = '…';

/// Returns what the host `found` in `snapshot`, in order, with places in bytes. A diagnostic whose place does not fit the text is left out. Of more than
/// [`MAX_DIAGNOSTICS`] the worst are kept, and of those the first in the text; the others are counted with the `omitted_count` of the host.
pub(crate) fn document_diagnostics(snapshot: &TextSnapshot, found: Vec<CodeDiagnostic>, omitted_count: u32, is_syntax_only: bool) -> DocumentDiagnostics {
    let mut diagnostics: Vec<Diagnostic> = found.into_iter().filter_map(|diagnostic| diagnostic_of(snapshot, diagnostic)).collect();
    let too_many = diagnostics.len().saturating_sub(MAX_DIAGNOSTICS);
    if too_many > 0 {
        diagnostics.sort_by(|first, second| (first.severity, first.order()).cmp(&(second.severity, second.order())));
        diagnostics.truncate(MAX_DIAGNOSTICS);
    }
    diagnostics.sort_by(|first, second| first.order().cmp(&second.order()));
    let omitted_count = usize::try_from(omitted_count).unwrap_or(usize::MAX).saturating_add(too_many);
    DocumentDiagnostics { diagnostics, omitted_count, is_syntax_only }
}

/// Returns the diagnostic that the host `found` in `snapshot`, or `None` when its place ends past the text or cuts a character.
fn diagnostic_of(snapshot: &TextSnapshot, found: CodeDiagnostic) -> Option<Diagnostic> {
    let severity = match found.severity {
        CodeDiagnosticSeverity::Error => DiagnosticSeverity::Error,
        CodeDiagnosticSeverity::Warning => DiagnosticSeverity::Warning,
        CodeDiagnosticSeverity::Message => DiagnosticSeverity::Message,
    };
    let range = place_of(snapshot, found.start, found.length)?;
    let help_address = found.help_address.filter(|address| address.starts_with("http://") || address.starts_with("https://")).map(Arc::from);
    Some(Diagnostic { range, severity, id: found.id.into(), message: cut_message(found.message).into(), help_address })
}

/// Returns the `length` code units from `start` of `snapshot` in bytes, or `None` when they do not fit the text.
fn place_of(snapshot: &TextSnapshot, start: Utf16Offset, length: u32) -> Option<Range<ByteOffset>> {
    exact_range(snapshot, start, Utf16Offset::new(start.get().checked_add(length)?))
}

/// Returns `message`, cut before a whole character when it is longer than [`MAX_MESSAGE_LENGTH`], with [`CUT`] behind it, which counts.
pub(crate) fn cut_message(mut message: String) -> String {
    // A text has at least as many bytes as code units.
    if message.len() <= MAX_MESSAGE_LENGTH || message.encode_utf16().count() <= MAX_MESSAGE_LENGTH {
        return message;
    }
    let mut units = 0_usize;
    let end = message.char_indices().find_map(|(offset, character)| {
        units = units.saturating_add(character.len_utf16());
        (units >= MAX_MESSAGE_LENGTH).then_some(offset)
    });
    message.truncate(end.unwrap_or_default());
    message.push(CUT);
    message
}

#[cfg(test)]
#[path = "../tests/unit/diagnostics_answer.rs"]
mod tests;
