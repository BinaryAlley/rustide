//! The [`RecoveryFolder`] type.

use std::{
    fs, io,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use tempfile::TempDir;

use crate::{LeftCopies, RecoveryStore, fixtures::CopiedDocumentFixture};

/// A settings folder on the disk in which Rustides leave copies of unsaved work behind. It is removed with this value.
///
/// Every method panics when the disk refuses what the test needs, which makes the test fail.
#[derive(Debug)]
pub struct RecoveryFolder {
    /// The temporary folder.
    root: TempDir,
}

impl RecoveryFolder {
    /// When the newest copy of [`Self::leave`] was written, in seconds after 1970 began.
    pub const WRITTEN_AT: u64 = 1_700_000_000;

    /// Creates a settings folder in which nothing is.
    pub fn new() -> Self {
        Self { root: done(tempfile::tempdir()) }
    }

    /// Returns the settings folder.
    pub fn path(&self) -> &Path {
        self.root.path()
    }

    /// Leaves a copy of a document behind for each of `texts`, as a Rustide does that crashes. The first one is the newest, and each other one a second older.
    pub fn leave(&self, texts: &[&str]) {
        let mut document_fixture = CopiedDocumentFixture::default();
        let mut store = RecoveryStore::new(self.path());
        for (text, age) in texts.iter().zip(0_u64..) {
            let id = store.open_copy();
            let written_at = SystemTime::UNIX_EPOCH + Duration::from_secs(Self::WRITTEN_AT.saturating_sub(age));
            done(store.write(id, &document_fixture.create(), text, written_at).map_err(io::Error::other));
        }
    }

    /// Looks for the copies that are left behind.
    pub fn find(&self) -> LeftCopies {
        done(RecoveryStore::new(self.path()).find_left().map_err(io::Error::other))
    }

    /// Returns the folders that there are for copies, one for each Rustide.
    pub fn folders(&self) -> Vec<PathBuf> {
        done(fs::read_dir(RecoveryStore::new(self.path()).folder())).filter_map(Result::ok).map(|entry| entry.path()).collect()
    }
}

impl Default for RecoveryFolder {
    fn default() -> Self {
        Self::new()
    }
}

/// Returns what `result` holds.
#[expect(clippy::expect_used, reason = "a fixture that cannot prepare the disk must fail the test that asked for it")]
fn done<T>(result: io::Result<T>) -> T {
    result.expect("the disk can be prepared for the test")
}
