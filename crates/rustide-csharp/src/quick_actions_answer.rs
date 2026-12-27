//! What the language host says about quick actions, checked and turned into what the editor works with. An answer is used as a whole or not at all, and the log
//! has the reason (QUICKACT-028, RENAME-033).

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

use rustide_host_protocol::{
    DocumentChange, FileEdits, QuickAction as ProtocolQuickAction, QuickActionChangesOutcome, QuickActionDiagnostic as ProtocolQuickActionDiagnostic,
    QuickActionKind as ProtocolQuickActionKind, QuickActionListId as ProtocolQuickActionListId, QuickActionNumber,
    QuickActionObstacle as ProtocolQuickActionObstacle, QuickActionsOutcome,
};
use rustide_language::{
    ChangedFile, ChangedPlace, ChangedText, LanguageServiceError, QuickAction, QuickActionChanges, QuickActionDiagnostic, QuickActionId, QuickActionKind,
    QuickActionList, QuickActionListId, QuickActionObstacle, Utf16Place,
};
use rustide_text::{TextSnapshot, TextVersion};

use crate::csharp_language_service::exact_range;

/// How many actions a list has at most, those of submenus counted (QUICKACT-023).
const MAX_ACTIONS: usize = 200;

/// How many levels of actions a list has at most (QUICKACT-023).
const MAX_LEVELS: usize = 3;

/// How long a title is at most, in UTF-16 code units (QUICKACT-023).
const MAX_TITLE_LENGTH: usize = 1_000;

/// How long the message of a diagnostic is at most, in UTF-16 code units (QUICKACT-023).
const MAX_MESSAGE_LENGTH: usize = 10_000;

/// How many files an action changes at most (QUICKACT-025).
const MAX_FILES: usize = 10_000;

/// How many edits an action makes at most, in all files together (QUICKACT-025).
const MAX_EDITS: usize = 100_000;

/// How many characters a SHA-256 has in hexadecimal.
const HASH_LENGTH: usize = 64;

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
/// or there are more than the limits allow.
pub(crate) fn action_changes(path: &Path, snapshot: &TextSnapshot, outcome: QuickActionChangesOutcome) -> Result<QuickActionChanges, LanguageServiceError> {
    match outcome {
        QuickActionChangesOutcome::Changes { files, .. } => accepted_files(path, snapshot, files).map(QuickActionChanges::Files).map_err(refused),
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

/// Returns `files` as changes, or why they are refused. The edits of the document at `path` are for `snapshot`.
fn accepted_files(path: &Path, snapshot: &TextSnapshot, files: Vec<FileEdits>) -> Result<Vec<ChangedFile>, String> {
    if files.len() > MAX_FILES {
        return Err(format!("more than {MAX_FILES} files would change"));
    }
    if files.iter().fold(0_usize, |count, file| count.saturating_add(file.edits.len())) > MAX_EDITS {
        return Err(format!("there are more than {MAX_EDITS} edits"));
    }
    let mut paths = HashSet::with_capacity(files.len());
    files
        .into_iter()
        .map(|FileEdits { path: named, version, text_hash, edits }| {
            let named = PathBuf::from(named);
            if !named.is_absolute() {
                return Err("a path is not absolute".to_owned());
            }
            if !paths.insert(named.clone()) {
                return Err("a file comes twice".to_owned());
            }
            let text = match (version, text_hash) {
                (Some(version), None) => ChangedText::Open(TextVersion::new(version)),
                (None, Some(hash)) if is_hash(&hash) => ChangedText::Closed(hash),
                (None, Some(_)) => return Err("a hash has another form than a SHA-256 in lower-case hexadecimal".to_owned()),
                (Some(_), Some(_)) | (None, None) => return Err("a file has not one of a version and a hash".to_owned()),
            };
            let own_text = (named == path).then_some(snapshot);
            if own_text.is_some() && text != ChangedText::Open(snapshot.version()) {
                return Err("the edits of the document are for another text".to_owned());
            }
            Ok(ChangedFile { path: named, text, edits: accepted_edits(own_text, edits)? })
        })
        .collect()
}

/// Returns `edits`, which are for `snapshot` when that text is known, or why they are refused.
fn accepted_edits(snapshot: Option<&TextSnapshot>, edits: Vec<DocumentChange>) -> Result<Vec<ChangedPlace>, String> {
    let mut behind = 0_u32;
    edits
        .into_iter()
        .map(|DocumentChange { start, end, text }| {
            if start > end || start.get() < behind {
                return Err(format!("the edit of {start}..{end} is out of order"));
            }
            if snapshot.is_some_and(|known| exact_range(known, start, end).is_none()) {
                return Err(format!("the edit of {start}..{end} does not fit the text"));
            }
            behind = end.get();
            Ok(ChangedPlace { range: Utf16Place::new(start.get())..Utf16Place::new(end.get()), text })
        })
        .collect()
}

/// Returns whether `hash` has the form of a SHA-256 in lower-case hexadecimal.
fn is_hash(hash: &str) -> bool {
    hash.len() == HASH_LENGTH && hash.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

/// Returns whether `text` has more than `length` UTF-16 code units.
fn is_longer_than(text: &str, length: usize) -> bool {
    // A text has at least as many bytes as code units.
    text.len() > length && text.encode_utf16().count() > length
}

#[cfg(test)]
#[path = "../tests/unit/quick_actions_answer.rs"]
mod tests;
