//! The rule which remembered documents come back for whoever opened the solution (SOLSTATE-027).

use rustide_platform::PathDestination;
use rustide_workspace::{RememberedDocuments, SolutionStateFolder};

use crate::FileAccess;

/// Returns those of the documents remembered in `folder` that come back for whoever opened the solution, who has `access`: all of them for a person, and for an
/// agent, which could read what they hold, those that it may use.
///
/// This is the one place for that rule. The name of a document has to allow it first: the disk, or another computer, is not asked for a file whose name leads
/// out of the agent's folders. Then links are followed. All of it is done in one go, so an agent does not learn from what happens afterwards that there were
/// others. This reads the disk, so it belongs on a background thread.
pub(crate) fn documents_for_opener(folder: &SolutionStateFolder, access: &FileAccess) -> RememberedDocuments {
    let remembered = if access.is_unrestricted() {
        RememberedDocuments::read(folder)
    } else {
        // The folders are followed once for all documents.
        let followed = access.with_followed_folders();
        RememberedDocuments::read_where(folder, |path| followed.check(path, None).is_ok() && followed.check(path, Some(&PathDestination::of(path))).is_ok())
    };
    remembered.unwrap_or_default()
}

#[cfg(test)]
#[path = "../tests/unit/documents_for_opener.rs"]
mod tests;
