//! Reading a [`TestRepository`] with the installed Git, for the tests of [`rustide_git::GitProgram`].

use std::path::Path;

use rustide_git::{
    ChangeKind, ChangeSection, GitProgram, RepositoryPath, RepositoryReader as _, RepositoryReading, RepositorySnapshot, fixtures::TestRepository,
};

/// A file as the tests compare it: path, the path it had before, section and kind.
pub(crate) type File = (String, Option<String>, ChangeSection, ChangeKind);

/// Reads the repository that `folder` is in and waits for the result, which is `None` when the read ended without one.
pub(crate) fn read(program: &GitProgram, folder: &Path) -> Option<RepositoryReading> {
    let running = program.start_read(folder);
    running.result.recv_blocking().ok()
}

/// Returns the snapshot of `repository`, read from its top folder.
///
/// # Errors
///
/// Returns what was read instead when the repository is not ready.
pub(crate) fn snapshot(repository: &TestRepository) -> Result<RepositorySnapshot, String> {
    snapshot_from(repository, &repository.folder())
}

/// Returns the snapshot of the repository that `folder` is in.
///
/// # Errors
///
/// Returns what was read instead when the repository is not ready.
pub(crate) fn snapshot_from(repository: &TestRepository, folder: &Path) -> Result<RepositorySnapshot, String> {
    match read(&repository.program(), folder) {
        Some(RepositoryReading::Ready(snapshot)) => Ok(*snapshot),
        other => Err(format!("the repository is not ready: {other:?}")),
    }
}

/// Returns the files of `snapshot` in their order.
pub(crate) fn files(snapshot: &RepositorySnapshot) -> Vec<File> {
    snapshot.files.iter().map(|file| (file.path.to_text(), file.old_path.as_ref().map(RepositoryPath::to_text), file.section, file.kind)).collect()
}

/// Returns a file that was not renamed, as [`files`] returns it.
pub(crate) fn file(path: &str, section: ChangeSection, kind: ChangeKind) -> File {
    (path.to_owned(), None, section, kind)
}
