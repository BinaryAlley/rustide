//! What the language host's answer about using directives makes of a text (USINGS-041 to USINGS-043).

use rustide_host_protocol::{OrganizeUsingsAction, OrganizeUsingsOutcome, UsingsLeftUndone};
use rustide_language::{FormattedCode, ImportsAction, ImportsLeftUndone, ImportsReport, LanguageServiceError, OrganizedImports};
use rustide_text::TextSnapshot;

use crate::{diagnostics_answer::cut_message, formatting_answer::accepted_edits};

/// Why an answer is refused whose parts cannot all be true.
const CONTRADICTION: &str = "The answer of the language host contradicts itself.";

/// Returns `action` as the host is told it.
pub(crate) const fn action_of(action: ImportsAction) -> OrganizeUsingsAction {
    match action {
        ImportsAction::Sort => OrganizeUsingsAction::Sort,
        ImportsAction::RemoveAndSort => OrganizeUsingsAction::RemoveAndSort,
    }
}

/// Returns what `outcome`, the answer to a request for `action`, makes of `snapshot`, in byte offsets.
///
/// # Errors
///
/// Returns [`LanguageServiceError::Outdated`] when the host did not have the text, and [`LanguageServiceError::Failed`] with one line when it could not do it,
/// when the answer contradicts itself, or when one of its edits does not fit the text, overlaps the one before it or comes before it, or lies inside a
/// character. The whole answer is refused then (USINGS-043).
pub(crate) fn organized_imports(
    snapshot: &TextSnapshot,
    action: OrganizeUsingsAction,
    outcome: OrganizeUsingsOutcome,
) -> Result<OrganizedImports, LanguageServiceError> {
    match outcome {
        OrganizeUsingsOutcome::Organized { edits, removed_count, left_undone } => {
            if is_contradiction(action, removed_count, &left_undone) {
                return Err(LanguageServiceError::Failed { message: CONTRADICTION.to_owned() });
            }
            let edits = accepted_edits(snapshot, edits, |_, _| None)?;
            let left_undone = left_undone.into_iter().map(left_undone_of).collect();
            Ok(OrganizedImports { code: FormattedCode { version: snapshot.version(), edits }, report: ImportsReport { removed_count, left_undone } })
        }
        OrganizeUsingsOutcome::Cancelled => Err(LanguageServiceError::Outdated),
        OrganizeUsingsOutcome::Failed { message } => {
            // The status bar has one line (USINGS-032).
            let first_line = message.trim_start().split(['\r', '\n']).next().unwrap_or_default();
            Err(LanguageServiceError::Failed { message: cut_message(first_line.to_owned()) })
        }
    }
}

/// Returns whether an answer to `action` cannot be true: it removed directives though it was only asked to sort them or says why it removed none, says more
/// than once why some stayed, or does not have its reasons in the order of the protocol, each once (USINGS-042, USINGS-043).
fn is_contradiction(action: OrganizeUsingsAction, removed_count: u32, left_undone: &[UsingsLeftUndone]) -> bool {
    let kept = left_undone.iter().filter(|reason| **reason != UsingsLeftUndone::PreprocessorDirectives).count();
    let kept_all = kept > 0 && !left_undone.contains(&UsingsLeftUndone::Errors);
    let removes = match action {
        OrganizeUsingsAction::Sort => false,
        OrganizeUsingsAction::RemoveAndSort => true,
    };
    let is_in_order = left_undone.is_sorted_by(|first, second| place_in_list(*first) < place_in_list(*second));
    kept > 1 || (kept > 0 && !removes) || (removed_count > 0 && (kept_all || !removes)) || !is_in_order
}

/// Returns at which place the list of an answer has `reason`.
const fn place_in_list(reason: UsingsLeftUndone) -> u8 {
    match reason {
        UsingsLeftUndone::NoProject => 0,
        UsingsLeftUndone::MissingReferences => 1,
        UsingsLeftUndone::Errors => 2,
        UsingsLeftUndone::OtherProjects => 3,
        UsingsLeftUndone::PreprocessorDirectives => 4,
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
