//! What the language host says about a rename, checked and turned into what the editor works with. An answer is used as a whole or not at all, and the log has
//! the reason (RENAME-033).

use std::path::Path;

use rustide_host_protocol::{
    FilePlaces, RenameConflict as ProtocolRenameConflict, RenameObstacle as ProtocolRenameObstacle, RenameOutcome, RenameOverloads as ProtocolRenameOverloads,
    RenamePlace as ProtocolRenamePlace, RenamePlaceKind as ProtocolRenamePlaceKind, RenamePlacesOutcome, RenameTypeFile as ProtocolRenameTypeFile,
};
use rustide_language::{
    LanguageServiceError, RenameChanges, RenameConflict, RenameObstacle, RenameOverloads, RenamePlace, RenamePlaceKind, RenamePlaces, RenameTypeFile,
    RenamedFile, RenamedSymbol, Utf16Place,
};
use rustide_text::{ByteOffset, TextSnapshot};

use crate::{
    answered_files::{FileEntries, PlacesInOrder, absolute_path, accepted_files, check_count},
    csharp_language_service::exact_range,
};

/// How many conflicts an answer has at most (RENAME-029).
const MAX_CONFLICTS: usize = 1_000;

/// Returns the places that `outcome` has for a rename at `position` of `snapshot`, the text of the document at `path`.
///
/// # Errors
///
/// Returns [`LanguageServiceError::Outdated`] for a cancelled request, and [`LanguageServiceError::Failed`] when the host failed or when the answer is refused:
/// a path is not absolute or comes twice, an entry does not say which text it is for, places are out of order or do not fit the text of the document, the name
/// at `position` is not among them, or there are more than the limits allow.
pub(crate) fn rename_places(
    path: &Path,
    (snapshot, position): (&TextSnapshot, ByteOffset),
    outcome: RenamePlacesOutcome,
) -> Result<RenamePlaces, LanguageServiceError> {
    match outcome {
        RenamePlacesOutcome::Found { name, start, end, overloads, type_file, files } => {
            let range = exact_range(snapshot, start, end)
                .filter(|range| range.start <= position && position <= range.end)
                .ok_or_else(|| refused(format!("the name at {start}..{end} is not where it was asked about")))?;
            let files = files_with_places(path, snapshot, files).map_err(refused)?;
            let own = Utf16Place::new(start.get())..Utf16Place::new(end.get());
            if !files.iter().any(|file| file.path == path && file.places.iter().any(|place| place.range == own)) {
                return Err(refused("the name that was asked about is not among the places".to_owned()));
            }
            Ok(RenamePlaces::Found(RenamedSymbol {
                name,
                range,
                overloads: accepted_overloads(overloads),
                type_file: type_file.map(accepted_type_file),
                files,
            }))
        }
        RenamePlacesOutcome::NotRenamable { reason, name } => obstacle(reason, name).map(RenamePlaces::NotRenamable),
        RenamePlacesOutcome::TooMany {} => Ok(RenamePlaces::TooMany),
        RenamePlacesOutcome::Cancelled {} => Err(LanguageServiceError::Outdated),
        RenamePlacesOutcome::Failed { message } => Err(LanguageServiceError::Failed { message }),
    }
}

/// Returns the edits that `outcome` has for a rename in the document at `path`, whose text is `snapshot`.
///
/// # Errors
///
/// Returns [`LanguageServiceError::Outdated`] for a cancelled request, and [`LanguageServiceError::Failed`] when the host failed or when the answer is refused,
/// for the reasons that [`rename_places`] has, or since the place of a conflict cannot be right.
pub(crate) fn rename_changes(path: &Path, snapshot: &TextSnapshot, outcome: RenameOutcome) -> Result<RenameChanges, LanguageServiceError> {
    match outcome {
        RenameOutcome::Renamed { files, conflicts, has_more_conflicts } => {
            let files = accepted_files(path, snapshot, files).map_err(refused)?;
            if conflicts.len() > MAX_CONFLICTS {
                return Err(refused(format!("there are more than {MAX_CONFLICTS} conflicts")));
            }
            let conflicts = conflicts.into_iter().map(|conflict| accepted_conflict(path, snapshot, conflict)).collect::<Result<_, _>>().map_err(refused)?;
            Ok(RenameChanges::Renamed { files, conflicts, has_more_conflicts })
        }
        RenameOutcome::InvalidName {} => Ok(RenameChanges::InvalidName),
        RenameOutcome::NotRenamable { reason, name } => obstacle(reason, name).map(RenameChanges::NotRenamable),
        RenameOutcome::TooMany {} => Ok(RenameChanges::TooMany),
        RenameOutcome::Cancelled {} => Err(LanguageServiceError::Outdated),
        RenameOutcome::Failed { message } => Err(LanguageServiceError::Failed { message }),
    }
}

/// Logs that an answer is refused for `reason`, and returns the failure.
fn refused(reason: String) -> LanguageServiceError {
    tracing::warn!(%reason, "an answer of the language host about a rename was refused");
    LanguageServiceError::Failed { message: reason }
}

/// Returns why nothing can be renamed.
///
/// # Errors
///
/// Returns that the answer is refused, for a symbol of a library without a `name`.
fn obstacle(reason: ProtocolRenameObstacle, name: Option<String>) -> Result<RenameObstacle, LanguageServiceError> {
    match (reason, name) {
        (ProtocolRenameObstacle::NoName, _) => Ok(RenameObstacle::NoName),
        (ProtocolRenameObstacle::Library, Some(name)) => Ok(RenameObstacle::Library(name)),
        (ProtocolRenameObstacle::Library, None) => Err(refused("a symbol of a library has no name".to_owned())),
    }
}

/// Returns what the editor calls `overloads`.
const fn accepted_overloads(overloads: ProtocolRenameOverloads) -> RenameOverloads {
    match overloads {
        ProtocolRenameOverloads::None => RenameOverloads::None,
        ProtocolRenameOverloads::Optional => RenameOverloads::Optional,
        ProtocolRenameOverloads::Always => RenameOverloads::Always,
    }
}

/// Returns what the editor calls `type_file`.
const fn accepted_type_file(type_file: ProtocolRenameTypeFile) -> RenameTypeFile {
    match type_file {
        ProtocolRenameTypeFile::Same => RenameTypeFile::Same,
        ProtocolRenameTypeFile::Different => RenameTypeFile::Different,
    }
}

/// Returns `files` with their places, or why they are refused. The places of the document at `path` are in `snapshot`.
fn files_with_places(path: &Path, snapshot: &TextSnapshot, files: Vec<FilePlaces>) -> Result<Vec<RenamedFile>, String> {
    check_count(files.len(), files.iter().map(|file| file.places.len()))?;
    let mut entries = FileEntries::new(path, snapshot);
    files
        .into_iter()
        .map(|FilePlaces { path: named, version, text_hash, places }| {
            let entry = entries.accept(named, version, text_hash)?;
            let mut in_order = PlacesInOrder::new(entry.known_text);
            let places = places.into_iter().map(|place| accepted_place(&mut in_order, place)).collect::<Result<_, _>>()?;
            Ok(RenamedFile { path: entry.path, text: entry.text, places })
        })
        .collect()
}

/// Returns `place`, the next one in its file, or why it is refused.
fn accepted_place(in_order: &mut PlacesInOrder<'_>, ProtocolRenamePlace { start, end, kind }: ProtocolRenamePlace) -> Result<RenamePlace, String> {
    if start == end {
        return Err(format!("the name at {start} is empty"));
    }
    let kind = match kind {
        ProtocolRenamePlaceKind::Code => RenamePlaceKind::Code,
        ProtocolRenamePlaceKind::Comment => RenamePlaceKind::Comment,
        ProtocolRenamePlaceKind::String => RenamePlaceKind::String,
    };
    Ok(RenamePlace { range: in_order.accept(start, end)?, kind })
}

/// Returns `conflict`, or why it is refused. The places of the document at `own_path` are in `snapshot`.
fn accepted_conflict(own_path: &Path, snapshot: &TextSnapshot, conflict: ProtocolRenameConflict) -> Result<RenameConflict, String> {
    let ProtocolRenameConflict { path, start, end } = conflict;
    let path = absolute_path(path)?;
    // Conflicts come in no certain order.
    let known_text = (path == own_path).then_some(snapshot);
    Ok(RenameConflict { path, range: PlacesInOrder::new(known_text).accept(start, end)? })
}

#[cfg(test)]
#[path = "../tests/unit/rename_answer.rs"]
mod tests;
