//! The [`DeclarationIndex`] type.

use std::{path::Path, sync::Arc};

use parking_lot::RwLock;
use rustide_host_protocol::{DeclaringFile, ListDeclarationsOutcome};
use rustide_platform::{PathMap, PathSet};

/// The types and members that the files of the solution declare, as the language host has told them (GOTOALL-022). It is filled and read off the user
/// interface thread. A search takes the files that are there when it begins, without a copy of what they declare.
#[derive(Debug, Default)]
pub(crate) struct DeclarationIndex {
    /// What is known.
    content: RwLock<IndexContent>,
}

/// What an index knows.
#[derive(Debug, Default)]
struct IndexContent {
    /// The files that declare something.
    files: PathMap<Arc<DeclaringFile>>,
    /// The revision of the host's list, once it was told to its end.
    revision: Option<u64>,
    /// The files that were told since the list began, to tell which of the others are gone.
    told: PathSet,
}

impl DeclarationIndex {
    /// Returns every file that declares something, in no order.
    pub(crate) fn files(&self) -> Vec<Arc<DeclaringFile>> {
        self.content.read().files.entries().map(|(_, file)| Arc::clone(file)).collect()
    }

    /// Begins to take a list, and returns the revision that is known already.
    pub(crate) fn begin(&self) -> Option<u64> {
        let mut content = self.content.write();
        content.told = PathSet::default();
        content.revision
    }

    /// Takes a batch: each file in place of what was known of it.
    pub(crate) fn take(&self, files: Vec<DeclaringFile>) {
        let mut content = self.content.write();
        for file in files {
            let shared = Arc::new(file);
            let path = Path::new(&shared.path);
            content.told.extend([path.to_path_buf()]);
            if shared.declarations.is_empty() {
                content.files.remove(path);
            } else {
                content.files.insert(path, Arc::clone(&shared));
            }
        }
    }

    /// Takes how the list ended. After a whole one, the files that were not told declare nothing any more. After one that did not come to its end, what was
    /// told stays, and the next list begins where this one did.
    pub(crate) fn finish(&self, outcome: &ListDeclarationsOutcome) {
        let mut content = self.content.write();
        let IndexContent { files, revision, told } = &mut *content;
        if let ListDeclarationsOutcome::Completed { revision: new_revision, is_whole } = outcome {
            if *is_whole {
                files.retain(|path, _| told.contains(path));
            }
            *revision = Some(*new_revision);
        }
        *told = PathSet::default();
    }
}

#[cfg(test)]
#[path = "../tests/unit/declaration_index.rs"]
mod tests;
