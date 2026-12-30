//! What the language host's answer about using directives makes of a text (USINGS-041 to USINGS-043).

use rustide_host_protocol::{OrganizeUsingsAction, OrganizeUsingsOutcome, UsingsLeftUndone};
use rustide_language::{FormattedCode, ImportsAction, ImportsLeftUndone, ImportsReport, LanguageServiceError, OrganizedImports};
use rustide_text::TextSnapshot;

use crate::formatting_answer::accepted_edits;

/// Returns `action` as the host is told it.
pub(crate) const fn action_of(action: ImportsAction) -> OrganizeUsingsAction {
    match action {
        ImportsAction::Sort => OrganizeUsingsAction::Sort,
        ImportsAction::RemoveAndSort => OrganizeUsingsAction::RemoveAndSort,
    }
}

/// Returns what `outcome` makes of `snapshot`, in byte offsets.
///
/// # Errors
///
/// Returns [`LanguageServiceError::Outdated`] when the host did not have the text, and [`LanguageServiceError::Failed`] when it could not do it or when one of
/// its edits does not fit the text, overlaps the one before it or comes before it, or lies inside a character. The whole answer is refused then.
pub(crate) fn organized_imports(snapshot: &TextSnapshot, outcome: OrganizeUsingsOutcome) -> Result<OrganizedImports, LanguageServiceError> {
    match outcome {
        OrganizeUsingsOutcome::Organized { edits, removed_count, left_undone } => {
            let edits = accepted_edits(snapshot, edits, |_, _| None)?;
            let left_undone = left_undone.into_iter().map(left_undone_of).collect();
            Ok(OrganizedImports { code: FormattedCode { version: snapshot.version(), edits }, report: ImportsReport { removed_count, left_undone } })
        }
        OrganizeUsingsOutcome::Cancelled => Err(LanguageServiceError::Outdated),
        OrganizeUsingsOutcome::Failed { message } => Err(LanguageServiceError::Failed { message }),
    }
}

/// Returns what the host left undone in the words of the editor.
const fn left_undone_of(left_undone: UsingsLeftUndone) -> ImportsLeftUndone {
    match left_undone {
        UsingsLeftUndone::NoProject => ImportsLeftUndone::NoProject,
        UsingsLeftUndone::MissingReferences => ImportsLeftUndone::MissingReferences,
        UsingsLeftUndone::Errors => ImportsLeftUndone::Errors,
        UsingsLeftUndone::OtherProjects => ImportsLeftUndone::OtherProjects,
        UsingsLeftUndone::PreprocessorDirectives => ImportsLeftUndone::PreprocessorDirectives,
    }
}

#[cfg(test)]
#[path = "../tests/unit/organize_usings_answer.rs"]
mod tests;
