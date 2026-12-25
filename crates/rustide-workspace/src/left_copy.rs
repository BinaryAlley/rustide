//! The [`LeftCopy`] type.

use std::{
    fs::{self, File},
    io::{self, BufReader},
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use crate::{
    CopiedDocument, CopyCondition, RecoveryError,
    copy_content::{CopyContent, CopyHeader},
};

/// One of the copies in [`LeftCopies`](crate::LeftCopies), as long as these live.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LeftCopyId(usize);

impl LeftCopyId {
    /// Creates the id with the number `number`.
    pub(crate) const fn new(number: usize) -> Self {
        Self(number)
    }
}

/// The copy of a document's unsaved changes that a Rustide has left behind which runs no more.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeftCopy {
    /// Tells it from the others.
    id: LeftCopyId,
    /// Its file.
    file: PathBuf,
    /// Everything in it but the text, when that part is as it was written.
    header: Option<CopyHeader>,
    /// What the check has found.
    condition: CopyCondition,
    /// When the user decided against it.
    declined_at: Option<SystemTime>,
}

impl LeftCopy {
    /// Reads and checks the copy in `file`, against which the user decided at `declined_at`.
    pub(crate) fn read(id: LeftCopyId, file: PathBuf, declined_at: Option<SystemTime>) -> Self {
        let (header, condition) = match content_of(&file) {
            Ok(CopyContent::Whole { header, .. }) => (Some(header), CopyCondition::Whole),
            Ok(CopyContent::Damaged { header, reason }) => (header, CopyCondition::Damaged { reason: reason.to_owned() }),
            Ok(CopyContent::Newer) => (None, CopyCondition::Newer),
            Err(error) => (None, CopyCondition::Unreadable { reason: error.to_string() }),
        };
        Self { id, file, header, condition, declined_at }
    }

    /// Returns what tells it from the others.
    pub const fn id(&self) -> LeftCopyId {
        self.id
    }

    /// Returns the document, or `None` when the copy does not say it any more. It can be known although the text is damaged.
    pub fn document(&self) -> Option<&CopiedDocument> {
        self.header.as_ref().map(|header| &header.document)
    }

    /// Returns when the copy was written, or `None` when it does not say it any more.
    pub fn written_at(&self) -> Option<SystemTime> {
        self.header.as_ref().map(|header| header.written_at)
    }

    /// Returns what the check has found.
    pub const fn condition(&self) -> &CopyCondition {
        &self.condition
    }

    /// Returns when the user decided against it, or `None` when the user has not (RECOVER-043).
    pub const fn declined_at(&self) -> Option<SystemTime> {
        self.declined_at
    }

    /// Returns what tells it from all others for as long as it is there, also when it is found again. It says nothing about the document.
    pub fn mark(&self) -> String {
        let name_of = |path: Option<&Path>| path.and_then(Path::file_name).unwrap_or_default().to_string_lossy().into_owned();
        // What follows the first dot changes when the user decides against it.
        let number = name_of(Some(&self.file)).split('.').next().unwrap_or_default().to_owned();
        format!("{}/{number}", name_of(self.file.parent()))
    }

    /// Returns its file.
    pub(crate) const fn file(&self) -> &PathBuf {
        &self.file
    }

    /// Says that the user decided against it at `declined_at`, for which it has got the name `file`.
    pub(crate) fn set_declined(&mut self, declined_at: SystemTime, file: PathBuf) {
        self.declined_at = Some(declined_at);
        self.file = file;
    }

    /// Returns whether at `now` it was `days` days ago or more that the user decided against it. A time after `now` is no time ago.
    pub(crate) fn is_expired(&self, now: SystemTime, days: u32) -> bool {
        let kept_for = Duration::from_hours(24).saturating_mul(days);
        self.declined_at.is_some_and(|declined_at| now.duration_since(declined_at).is_ok_and(|age| age >= kept_for))
    }

    /// Reads and checks the copy again, and returns its text.
    ///
    /// # Errors
    ///
    /// Returns [`RecoveryError::Damaged`] when the file does not hold the copy that was found, [`RecoveryError::Newer`] for one of a newer Rustide, and
    /// [`RecoveryError::Unreadable`] when it cannot be read.
    pub(crate) fn text(&self) -> Result<String, RecoveryError> {
        match content_of(&self.file).map_err(|error| RecoveryError::Unreadable { reason: error.to_string() })? {
            CopyContent::Whole { header, text } if self.header.as_ref() == Some(&header) => Ok(text),
            CopyContent::Whole { .. } => Err(RecoveryError::Damaged { reason: "another copy has taken its place".to_owned() }),
            CopyContent::Damaged { reason, .. } => Err(RecoveryError::Damaged { reason: reason.to_owned() }),
            CopyContent::Newer => Err(RecoveryError::Newer),
        }
    }
}

/// Reads and checks the copy in `file`, which must be a file and no link.
///
/// # Errors
///
/// Returns the error of the operating system when it cannot be read.
fn content_of(file: &PathBuf) -> io::Result<CopyContent> {
    if !fs::symlink_metadata(file)?.is_file() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "this is not a file"));
    }
    let opened = File::open(file)?;
    let length = opened.metadata()?.len();
    CopyContent::read(BufReader::new(opened), length)
}
