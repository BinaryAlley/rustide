//! What the language host is asked to format, and what its answer makes of a text (FORMAT-019 to FORMAT-022).

use std::ops::Range;

use rustide_host_protocol::{DocumentChange, FormatLineEnding, FormatScope, FormatStyle, Utf16Offset};
use rustide_language::{FormattedCode, FormattingScope, FormattingStyle, LanguageServiceError};
use rustide_text::{ByteOffset, LineEnding, TextEdit, TextSnapshot};

use crate::csharp_language_service::{exact_range, utf16_offset};

/// The largest size of an indentation or a tab that a request can have (FORMAT-019).
const LARGEST_SIZE: usize = 64;

/// Returns `scope` of `snapshot` as the host counts.
pub(crate) fn scope_of(snapshot: &TextSnapshot, scope: &FormattingScope) -> FormatScope {
    let ends = |range: &Range<ByteOffset>| (utf16_offset(snapshot, range.start), utf16_offset(snapshot, range.end));
    match scope {
        FormattingScope::Document => FormatScope::Document,
        FormattingScope::Range(range) => {
            let (start, end) = ends(range);
            FormatScope::Range { start, end }
        }
        FormattingScope::Pasted(range) => {
            let (start, end) = ends(range);
            FormatScope::Pasted { start, end }
        }
        FormattingScope::Typed { character, end } => FormatScope::Typed { character: *character, end: utf16_offset(snapshot, *end) },
    }
}

/// Returns `style` as the host is told it, with the sizes within their limits.
pub(crate) fn style_of(style: FormattingStyle) -> FormatStyle {
    let size = |columns: usize| u32::try_from(columns.clamp(1, LARGEST_SIZE)).unwrap_or(1);
    FormatStyle {
        indent_size: size(style.indent_size),
        tab_size: size(style.tab_size),
        uses_tabs: style.uses_tabs,
        line_ending: match style.line_ending {
            LineEnding::LineFeed => FormatLineEnding::LineFeed,
            LineEnding::CarriageReturnLineFeed => FormatLineEnding::CarriageReturnLineFeed,
            LineEnding::CarriageReturn => FormatLineEnding::CarriageReturn,
        },
    }
}

/// Returns the host's `edits` of `snapshot` in byte offsets.
///
/// # Errors
///
/// Returns [`LanguageServiceError::Failed`] when one edit does not fit the text, overlaps the one before it or comes before it, lies inside a character, or
/// changes anything but white space. The whole answer is refused then (FORMAT-022).
pub(crate) fn formatted_code(snapshot: &TextSnapshot, edits: Vec<DocumentChange>) -> Result<FormattedCode, LanguageServiceError> {
    let code_of = |part: &str| part.chars().filter(|character| !matches!(character, ' ' | '\t' | '\r' | '\n')).collect::<String>();
    let edits = accepted_edits(snapshot, edits, |old, new| (code_of(old) != code_of(new)).then_some("is more than white space"))?;
    Ok(FormattedCode { version: snapshot.version(), edits })
}

/// Returns the host's `edits` of `snapshot` in byte offsets. `wrong_in` is given the old and the new text of each, and says what else is wrong with it.
///
/// # Errors
///
/// Returns [`LanguageServiceError::Failed`] when one edit does not fit the text, overlaps the one before it or comes before it, lies inside a character, or
/// is wrong as `wrong_in` says. The whole answer is refused then.
pub(crate) fn accepted_edits(
    snapshot: &TextSnapshot,
    edits: Vec<DocumentChange>,
    wrong_in: impl Fn(&str, &str) -> Option<&'static str>,
) -> Result<Vec<TextEdit>, LanguageServiceError> {
    let refused = |reason: &str, start: Utf16Offset, end: Utf16Offset| LanguageServiceError::Failed {
        message: format!("the language host wants to change {start}..{end}, which {reason}"),
    };
    let mut accepted: Vec<TextEdit> = Vec::with_capacity(edits.len());
    for DocumentChange { start, end, text } in edits {
        let range = exact_range(snapshot, start, end).ok_or_else(|| refused("does not fit the text", start, end))?;
        if accepted.last().is_some_and(|before| range.start < before.range.end) {
            return Err(refused("is not behind the change before it", start, end));
        }
        let old = snapshot.text_in(range.clone()).map_err(|_| refused("does not fit the text", start, end))?;
        if let Some(reason) = wrong_in(&old, &text) {
            return Err(refused(reason, start, end));
        }
        accepted.push(TextEdit::new(range, text));
    }
    Ok(accepted)
}

#[cfg(test)]
#[path = "../tests/unit/formatting_answer.rs"]
mod tests;
