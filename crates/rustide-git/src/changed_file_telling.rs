//! The [`ChangedFileTelling`] type.

use std::{collections::BTreeSet, path::PathBuf, sync::Arc};

use gpui::{BackgroundExecutor, Task};
use rustide_workspace::LanguageHostClient;

use crate::{
    RepositoryPath, RepositoryReader, RepositoryReading, RepositorySnapshot,
    reading_guard::{LookedUp, ReadingGuard},
    untold_operations::UntoldOperation,
};

/// Tells the language host of the files that operations have changed (DIAG-016), next to the read of the repository that follows them. All of it happens in the
/// background, and Git is asked for the differences between commits while it reads, so that the read hardly takes longer.
pub(crate) struct ChangedFileTelling {
    /// The language host.
    client: LanguageHostClient,
    /// What reads the repository.
    reader: Arc<dyn RepositoryReader>,
    /// What says whether a repository may be read. Without one every repository may.
    guard: Option<Arc<ReadingGuard>>,
    /// The operations, each with the files in which the commits before and after it differ.
    operations: Vec<(UntoldOperation, Task<Vec<RepositoryPath>>)>,
}

/// What the language host was told of.
#[derive(Debug)]
pub(crate) struct ToldFiles {
    /// The numbers of the operations that changed the files.
    pub(crate) numbers: Vec<u64>,
    /// The files.
    pub(crate) paths: Arc<[PathBuf]>,
}

impl ChangedFileTelling {
    /// Begins to find the files that `operations`, which have ended, have changed.
    pub(crate) fn start(
        client: LanguageHostClient,
        reader: &Arc<dyn RepositoryReader>,
        operations: Vec<UntoldOperation>,
        executor: &BackgroundExecutor,
    ) -> Self {
        let begin = |operation: UntoldOperation| {
            let (before, asked_reader) = (Arc::clone(&operation.before), Arc::clone(reader));
            let differences = executor.spawn(async move { before.committed_differences(asked_reader.as_ref()) });
            (operation, differences)
        };
        Self { client, reader: Arc::clone(reader), guard: None, operations: operations.into_iter().map(begin).collect() }
    }

    /// Has `guard` say whether a repository that is not shown any more may be read (GITBASE-103).
    pub(crate) fn guarded_by(self, guard: Arc<ReadingGuard>) -> Self {
        Self { guard: Some(guard), ..self }
    }

    /// Tells the language host of the files, where `after` is the repository that was read, and returns them. An operation in another repository has that one
    /// read once more. One whose repository cannot be read right now, or waits for a person, is left for the next read.
    pub(crate) async fn finish(self, after: Option<&RepositorySnapshot>) -> ToldFiles {
        let Self { client, reader, guard, operations } = self;
        let mut numbers = Vec::new();
        let mut paths: BTreeSet<PathBuf> = BTreeSet::new();
        for (operation, differences) in operations {
            let Some(top_folder) = operation.before.top_folder() else { continue };
            let committed = differences.await;
            let changed = if let Some(snapshot) = after.filter(|snapshot| snapshot.top_folder == top_folder) {
                operation.before.changed_files(snapshot, &committed)
            } else {
                // The look-up runs Git and reads the disk, as the read after it does; all of this is in the background.
                if guard.as_ref().is_some_and(|asked| asked.has_to_look() && asked.look_up(top_folder) == LookedUp::Waits) {
                    continue;
                }
                let running = reader.start_read(top_folder);
                let reading = running.result.recv().await.ok();
                let Some(snapshot) = reading.as_ref().and_then(RepositoryReading::snapshot) else { continue };
                operation.before.changed_files(snapshot, &committed)
            };
            numbers.push(operation.number);
            paths.extend(changed);
            paths.extend(operation.told_since.iter().flat_map(|told| told.iter().cloned()));
        }
        let told: Arc<[PathBuf]> = paths.into_iter().collect();
        client.tell_of_changed_files(&told);
        ToldFiles { numbers, paths: told }
    }
}

#[cfg(test)]
#[path = "../tests/unit/changed_file_telling.rs"]
mod tests;
