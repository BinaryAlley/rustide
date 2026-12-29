//! What the language host says about quick actions, checked and turned into what the editor works with. An answer is used as a whole or not at all, and the log
//! has the reason (QUICKACT-028, RENAME-033).

use std::{collections::HashSet, path::Path};

use rustide_host_protocol::{
    NewNamePlace, QuickAction as ProtocolQuickAction, QuickActionChangesOutcome, QuickActionDiagnostic as ProtocolQuickActionDiagnostic,
    QuickActionKind as ProtocolQuickActionKind, QuickActionListId as ProtocolQuickActionListId, QuickActionNumber,
    QuickActionObstacle as ProtocolQuickActionObstacle, QuickActionsOutcome,
};
use rustide_language::{
    ChangedFile, ChangedPlace, LanguageServiceError, NewName, QuickAction, QuickActionChanges, QuickActionDiagnostic, QuickActionId, QuickActionKind,
    QuickActionList, QuickActionListId, QuickActionObstacle, Utf16Place,
};
use rustide_text::TextSnapshot;

use crate::{answered_files::accepted_files, csharp_language_service::exact_range};

/// How many actions a list has at most, those of submenus counted (QUICKACT-023).
const MAX_ACTIONS: usize = 200;

/// How many levels of actions a list has at most (QUICKACT-023).
const MAX_LEVELS: usize = 3;

/// How long a title is at most, in UTF-16 code units (QUICKACT-023).
const MAX_TITLE_LENGTH: usize = 1_000;

/// How long the message of a diagnostic is at most, in UTF-16 code units (QUICKACT-023).
const MAX_MESSAGE_LENGTH: usize = 10_000;

/// Returns the list that `outcome` has for `snapshot`.
///
/// # Errors
///
/// Returns [`LanguageServiceError::Outdated`] for a cancelled request, and [`LanguageServiceError::Failed`] when the host failed or when the list is refused: a
/// number comes twice, the place of a diagnostic does not fit the text, or something is beyond the limits.
pub(crate) fn action_list(snapshot: &TextSnapshot, outcome: QuickActionsOutcome) -> Result<QuickActionList, LanguageServiceError> {
    match outcome {
        QuickActionsOutcome::Listed { list, actions } => {
            let mut numbers = HashSet::new();
            let actions = accepted_actions(snapshot, actions, 1, &mut numbers).map_err(refused)?;
            Ok(QuickActionList { id: QuickActionListId::new(list.get()), version: snapshot.version(), actions })
        }
        QuickActionsOutcome::Cancelled {} => Err(LanguageServiceError::Outdated),
        QuickActionsOutcome::Failed { message } => Err(LanguageServiceError::Failed { message }),
    }
}

/// Returns the changes that `outcome` has for an action of the document at `path`, whose text is `snapshot`.
///
/// # Errors
///
/// Returns [`LanguageServiceError::Outdated`] for a cancelled request, and [`LanguageServiceError::Failed`] when the host failed or when the changes are
/// refused: a path is not absolute or comes twice, an entry does not say which text it is for, edits are out of order or do not fit the text of the document,
/// there are more than the limits allow, or the place of a new name cannot be right.
pub(crate) fn action_changes(path: &Path, snapshot: &TextSnapshot, outcome: QuickActionChangesOutcome) -> Result<QuickActionChanges, LanguageServiceError> {
    match outcome {
        QuickActionChangesOutcome::Changes { files, new_name, .. } => {
            let files = accepted_files(path, snapshot, files).map_err(refused)?;
            Ok(match new_name {
                Some(place) => QuickActionChanges::FilesWithNewName { new_name: accepted_name(path, snapshot, &files, place).map_err(refused)?, files },
                None => QuickActionChanges::Files(files),
            })
        }
        QuickActionChangesOutcome::Nothing {} => Ok(QuickActionChanges::Nothing),
        QuickActionChangesOutcome::NotPossible { reason } => Ok(QuickActionChanges::NotPossible(match reason {
            ProtocolQuickActionObstacle::Files => QuickActionObstacle::Files,
            ProtocolQuickActionObstacle::Project => QuickActionObstacle::Project,
            ProtocolQuickActionObstacle::Other => QuickActionObstacle::Other,
            ProtocolQuickActionObstacle::TooMany => QuickActionObstacle::TooMany,
        })),
        QuickActionChangesOutcome::Expired {} => Ok(QuickActionChanges::Expired),
        QuickActionChangesOutcome::Cancelled {} => Err(LanguageServiceError::Outdated),
        QuickActionChangesOutcome::Failed { message } => Err(LanguageServiceError::Failed { message }),
    }
}

/// Returns `place` as that of the name that a change of `files` makes, or why it is refused: it is in none of them, or outside the new text of the document at
/// `path`, which has the text `snapshot` before the change.
fn accepted_name(path: &Path, snapshot: &TextSnapshot, files: &[ChangedFile], place: NewNamePlace) -> Result<NewName, String> {
    let NewNamePlace { path: named, position } = place;
    let file = files.iter().find(|file| file.path == Path::new(&named)).ok_or_else(|| "the new name is in a file that does not change".to_owned())?;
    if file.path == path && usize::try_from(position.get()).is_ok_and(|units| units >= length_after(snapshot, &file.edits)) {
        return Err(format!("the place {position} of the new name does not fit the new text"));
    }
    Ok(NewName { path: file.path.clone(), position: Utf16Place::new(position.get()) })
}

/// Returns how many UTF-16 code units the text of `snapshot` has after `edits`, which fit it.
fn length_after(snapshot: &TextSnapshot, edits: &[ChangedPlace]) -> usize {
    let units = |place: Utf16Place| usize::try_from(place.get()).unwrap_or(usize::MAX);
    edits.iter().fold(snapshot.utf16_of(snapshot.length()), |length, edit| {
        let replaced = units(edit.range.end).saturating_sub(units(edit.range.start));
        length.saturating_sub(replaced).saturating_add(edit.text.encode_utf16().count())
    })
}

/// Returns `list` as the host knows it.
pub(crate) const fn list_of_host(list: QuickActionListId) -> ProtocolQuickActionListId {
    ProtocolQuickActionListId::new(list.get())
}

/// Returns `action` as the host knows it.
pub(crate) const fn action_of_host(action: QuickActionId) -> QuickActionNumber {
    QuickActionNumber::new(action.get())
}

/// Logs that an answer is refused for `reason`, and returns the failure.
fn refused(reason: String) -> LanguageServiceError {
    tracing::warn!(%reason, "an answer of the language host about quick actions was refused");
    LanguageServiceError::Failed { message: reason }
}

/// Returns `actions`, which are on the 1-based `level`, with the places of their diagnostics in bytes, and adds their numbers to `numbers`; or why they are
/// refused.
fn accepted_actions(
    snapshot: &TextSnapshot,
    actions: Vec<ProtocolQuickAction>,
    level: usize,
    numbers: &mut HashSet<QuickActionNumber>,
) -> Result<Vec<QuickAction>, String> {
    if level > MAX_LEVELS && !actions.is_empty() {
        return Err(format!("the actions have more than {MAX_LEVELS} levels"));
    }
    if actions.len() > MAX_ACTIONS.saturating_sub(numbers.len()) {
        return Err(format!("there are more than {MAX_ACTIONS} actions"));
    }
    let mut accepted = Vec::with_capacity(actions.len());
    for action in actions {
        let number = action.action;
        if numbers.len() >= MAX_ACTIONS {
            return Err(format!("there are more than {MAX_ACTIONS} actions"));
        }
        if !numbers.insert(number) {
            return Err(format!("the action {number} comes twice"));
        }
        if is_longer_than(&action.title, MAX_TITLE_LENGTH) {
            return Err(format!("the title of the action {number} is longer than {MAX_TITLE_LENGTH} code units"));
        }
        accepted.push(QuickAction {
            id: QuickActionId::new(number.get()),
            title: action.title,
            group: action.group,
            kind: match action.kind {
                ProtocolQuickActionKind::Error => QuickActionKind::Error,
                ProtocolQuickActionKind::Warning => QuickActionKind::Warning,
                ProtocolQuickActionKind::Suggestion => QuickActionKind::Suggestion,
                ProtocolQuickActionKind::Refactoring => QuickActionKind::Refactoring,
            },
            diagnostic: action.diagnostic.map(|diagnostic| accepted_diagnostic(snapshot, diagnostic)).transpose()?,
            children: accepted_actions(snapshot, action.children, level.saturating_add(1), numbers)?,
        });
    }
    Ok(accepted)
}

/// Returns `diagnostic` with its place in bytes, or why it is refused.
fn accepted_diagnostic(snapshot: &TextSnapshot, diagnostic: ProtocolQuickActionDiagnostic) -> Result<QuickActionDiagnostic, String> {
    let ProtocolQuickActionDiagnostic { id, message, start, end } = diagnostic;
    if is_longer_than(&message, MAX_MESSAGE_LENGTH) {
        return Err(format!("a message is longer than {MAX_MESSAGE_LENGTH} code units"));
    }
    let range = exact_range(snapshot, start, end).ok_or_else(|| format!("the place {start}..{end} of a diagnostic does not fit the text"))?;
    Ok(QuickActionDiagnostic { id, message, range })
}

/// Returns whether `text` has more than `length` UTF-16 code units.
fn is_longer_than(text: &str, length: usize) -> bool {
    // A text has at least as many bytes as code units.
    text.len() > length && text.encode_utf16().count() > length
}

#[cfg(test)]
#[path = "../tests/unit/quick_actions_answer.rs"]
mod tests;
