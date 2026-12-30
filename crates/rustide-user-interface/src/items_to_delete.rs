//! The [`ItemsToDelete`], [`FoundItem`] and [`FoundEntry`] types.

use std::{
    fs::{self, Metadata},
    io::{self, ErrorKind},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::SystemTime,
};

use gpui::App;
use rustide_platform::{PathDestination, RecycleBin, path_after_rename};
use rustide_workspace::{DeletedItem, DeletionPlan, FailureReason};

use crate::{
    DocumentEntry, FileAccess, FileChangesError, OpenFiles,
    document_editors::open_documents,
    files_in_change::{FileKey, file_key},
};

/// A plan of what is deleted, with what the disk has at each of its paths. The question before a deletion shows this, and [`crate::delete_items`] deletes
/// nothing that is not the same any more.
#[derive(Debug, Clone)]
pub struct ItemsToDelete {
    /// The plan.
    plan: DeletionPlan,
    /// What the disk has, for each item of the plan in its order: at the path of the item itself, then at those of the files tied to it.
    found: Vec<Vec<FoundItem>>,
}

/// What the disk has at a path that is to be deleted.
#[derive(Debug, Clone)]
pub struct FoundItem {
    /// The path.
    path: PathBuf,
    /// What tells it from others. Links above it are followed, but not itself when it is one.
    key: FileKey,
    /// What is there, itself first, and then everything below it. Nothing when it is gone.
    entries: Vec<FoundEntry>,
    /// Whether the recycle bin takes it as far as anybody knows.
    has_bin: bool,
}

/// A file, a folder or a link on the disk, with what tells whether it is still the same later.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundEntry {
    /// The path.
    path: PathBuf,
    /// What it is.
    kind: EntryKind,
    /// How many bytes a file has.
    length: u64,
    /// When a file was written last.
    written: Option<SystemTime>,
    /// When it was made, where the disk knows it.
    created: Option<SystemTime>,
    /// Whether it is write-protected.
    is_write_protected: bool,
}

/// What an entry of a folder is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EntryKind {
    /// A file.
    File,
    /// A folder.
    Folder,
    /// A link, wherever it leads. It is never followed (FILEOP-056).
    Link,
}

impl ItemsToDelete {
    /// Looks at everything that `plan` deletes, for somebody with `access`, and at whether `bin` takes it. This reads the disk, so it belongs on a background
    /// thread. Setting `stop` ends it.
    ///
    /// # Errors
    ///
    /// Returns that something may not be used, which is asked before anything is told, what cannot be read, or that it was stopped.
    pub fn look(plan: DeletionPlan, access: &FileAccess, bin: &RecycleBin, stop: &AtomicBool) -> Result<Self, FileChangesError> {
        

        let refused = |refusal| FileChangesError::Refused { refusal };
        plan.items().iter().flat_map(DeletedItem::paths).try_for_each(|path| access.check_itself_on_disk(path)).map_err(refused)?;
        plan.project_files().iter().try_for_each(|change| access.check_on_disk(change.path())).map_err(refused)?;
        let found_of = |item: &DeletedItem| item.paths().map(|path| FoundItem::look(path, access, bin, stop)).collect::<Result<Vec<_>, _>>();
        let found = plan.items().iter().map(found_of).collect::<Result<_, _>>()?;
        Ok(Self { plan, found })
    }

    /// Returns the plan.
    pub const fn plan(&self) -> &DeletionPlan {
        &self.plan
    }

    /// Returns what the disk has at every path that is deleted, in the order of the plan.
    pub fn found(&self) -> impl Iterator<Item = &FoundItem> {
        self.found.iter().flatten()
    }

    /// Returns what the disk has, in a group for each item of the plan: the item itself, then the files tied to it.
    pub(crate) fn groups(&self) -> impl Iterator<Item = &[FoundItem]> {
        self.found.iter().map(Vec::as_slice)
    }

    /// Returns whether the recycle bin takes everything as far as anybody knows. What is gone already needs none.
    pub fn has_bin_for_all(&self) -> bool {
        self.found().all(|item| item.has_bin || item.is_gone())
    }

    /// Returns the same items as ones that the recycle bin does not take, because it has refused them (FILEOP-053).
    #[must_use]
    pub fn without_bin(mut self) -> Self {
        self.found.iter_mut().flatten().for_each(|item| item.has_bin = false);
        self
    }

    /// Returns whether `other` has the same items, with the same on the disk and the same recycle bins, so that an answer about these holds for it too.
    pub fn has_same(&self, other: &Self) -> bool {
        self.found().count() == other.found().count() && self.found().zip(other.found()).all(|(one, another)| one.is_same(another))
    }

    /// Returns the open documents of the files that are deleted, each once.
    pub fn documents(&self, app: &App) -> Vec<DocumentEntry> {
        let mut documents: Vec<DocumentEntry> = Vec::new();
        for entry in self.found().flat_map(|item| item.documents(app)) {
            if !documents.iter().any(|known| known.view().entity_id() == entry.view().entity_id()) {
                documents.push(entry);
            }
        }
        documents
    }
}

impl FoundItem {
    /// Looks at what is at `path`, as [`ItemsToDelete::look`] does it.
    ///
    /// # Errors
    ///
    /// Returns what [`ItemsToDelete::look`] does.
    fn look(path: &Path, access: &FileAccess, bin: &RecycleBin, stop: &AtomicBool) -> Result<Self, FileChangesError> {
        let entries = FoundEntry::all_at(path, stop).map_err(|(place, error)| unreadable(&place, &error))?;
        if stop.load(Ordering::Relaxed) {
            return Err(FileChangesError::GivenUp);
        }
        // A folder can hold something that is closed to an agent, such as the data of Git.
        let below = entries.iter().skip(1).map(FoundEntry::path);
        below.map(|entry| access.check(entry, None)).collect::<Result<(), _>>().map_err(|refusal| FileChangesError::Refused { refusal })?;
        let has_bin = !entries.is_empty() && bin.serves(path).unwrap_or(false);
        Ok(Self { path: path.to_path_buf(), key: key_of(path), entries, has_bin })
    }

    /// Looks at the file or link at `path`, which something else is to replace, and at whether `bin` takes it. This reads the disk, so it belongs on a
    /// background thread.
    ///
    /// # Errors
    ///
    /// Returns that it cannot be read.
    pub(crate) fn of_replaced(path: &Path, bin: &RecycleBin) -> Result<Self, FileChangesError> {
        let entries = FoundEntry::all_at(path, &AtomicBool::new(false)).map_err(|(place, error)| unreadable(&place, &error))?;
        Ok(Self { path: path.to_path_buf(), key: key_of(path), entries, has_bin: bin.serves(path).unwrap_or(false) })
    }

    /// Returns whether `other` is the same, with the same on the disk and the same recycle bin.
    pub(crate) fn is_same(&self, other: &Self) -> bool {
        self.path == other.path && self.has_bin == other.has_bin && self.entries == other.entries
    }

    /// Returns the path.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Returns what tells it from others.
    pub(crate) const fn key(&self) -> &FileKey {
        &self.key
    }

    /// Returns whether nothing is there any more.
    pub const fn is_gone(&self) -> bool {
        self.entries.is_empty()
    }

    /// Returns whether it is a folder, and no link to one.
    pub fn is_folder(&self) -> bool {
        self.entries.first().is_some_and(|entry| entry.kind == EntryKind::Folder)
    }

    /// Returns whether it is a link, which goes without what it leads to (FILEOP-056).
    pub fn is_link(&self) -> bool {
        self.entries.first().is_some_and(|entry| entry.kind == EntryKind::Link)
    }

    /// Returns whether the recycle bin takes it as far as anybody knows.
    pub const fn has_bin(&self) -> bool {
        self.has_bin
    }

    /// Returns what is there, itself first, and then everything below it.
    pub fn entries(&self) -> &[FoundEntry] {
        &self.entries
    }

    /// Returns the files and links, without the folders: itself, or everything below it.
    pub fn files(&self) -> impl Iterator<Item = &FoundEntry> {
        self.entries.iter().filter(|entry| entry.kind != EntryKind::Folder)
    }

    /// Returns the open documents of the file, or of the files below the folder, also when their paths lead there only by their names.
    pub(crate) fn documents(&self, app: &App) -> Vec<DocumentEntry> {
        let (open_files, beside) = (OpenFiles::now(app), OpenFiles::shown_beside(app));
        let by_key = open_files.of_key(&self.key).into_iter().chain(beside.of_key(&self.key));
        let below = open_files.below(&self.key).chain(beside.below(&self.key));
        let by_path = open_documents(app).into_iter().filter(|entry| path_after_rename(entry.path(), &self.path, &self.path).is_some());
        let mut documents: Vec<DocumentEntry> = Vec::new();
        for entry in by_key.chain(below).cloned().chain(by_path) {
            if !documents.iter().any(|known| known.view().entity_id() == entry.view().entity_id()) {
                documents.push(entry);
            }
        }
        documents
    }
}

impl FoundEntry {
    /// Returns what is at `path`: itself first, and then everything below it, sorted, or nothing when it is gone. Links are not followed. Setting `stop` ends
    /// it early.
    ///
    /// # Errors
    ///
    /// Returns the path that cannot be read, with the error of the operating system.
    pub(crate) fn all_at(path: &Path, stop: &AtomicBool) -> Result<Vec<Self>, (PathBuf, io::Error)> {
        let metadata = match fs::symlink_metadata(path) {
            Ok(metadata) => metadata,
            Err(error) if is_missing(&error) && path.ancestors().last().is_some_and(Path::exists) => return Ok(Vec::new()),
            Err(error) => return Err((path.to_path_buf(), error)),
        };
        let mut entries = vec![Self::new(path.to_path_buf(), &metadata)];
        let mut place = 0;
        while let Some(folder) = entries.get(place).map(|entry| (entry.kind == EntryKind::Folder).then(|| entry.path.clone())) {
            if stop.load(Ordering::Relaxed) {
                break;
            }
            if let Some(folder) = folder {
                let failed = |error| (folder.clone(), error);
                for child in fs::read_dir(&folder).map_err(failed)? {
                    let child = child.map_err(failed)?;
                    let child_path = child.path();
                    let child_metadata = fs::symlink_metadata(&child_path).map_err(|error| (child_path.clone(), error))?;
                    entries.push(Self::new(child_path, &child_metadata));
                }
            }
            place += 1;
        }
        if let Some((_, below)) = entries.split_first_mut() {
            below.sort_unstable_by(|one, other| one.path.cmp(&other.path));
        }
        Ok(entries)
    }

    /// Returns the path.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Returns whether it is a folder, and no link to one.
    pub(crate) fn is_folder(&self) -> bool {
        self.kind == EntryKind::Folder
    }

    /// Returns whether it is a link.
    pub(crate) fn is_link(&self) -> bool {
        self.kind == EntryKind::Link
    }

    /// Returns whether it is write-protected (FILEOP-183).
    pub const fn is_write_protected(&self) -> bool {
        self.is_write_protected
    }

    /// Creates the entry at `path`, of which the disk says `metadata`.
    fn new(path: PathBuf, metadata: &Metadata) -> Self {
        let kind = if metadata.is_symlink() {
            EntryKind::Link
        } else if metadata.is_dir() {
            EntryKind::Folder
        } else {
            EntryKind::File
        };
        let is_file = kind == EntryKind::File;
        Self {
            path,
            kind,
            // Those of a folder change with what is in it, which is known one by one.
            length: if is_file { metadata.len() } else { 0 },
            written: metadata.modified().ok().filter(|_| is_file),
            created: metadata.created().ok(),
            is_write_protected: is_file && metadata.permissions().readonly(),
        }
    }
}

/// Returns whether `error` says that nothing is at a path.
fn is_missing(error: &io::Error) -> bool {
    matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory)
}

/// Returns what tells what is at `path` from others, with the links above it followed. This reads the disk.
pub(crate) fn key_of(path: &Path) -> FileKey {
    let real_folder = path.parent().map(PathDestination::of);
    let real_path = real_folder.as_ref().and_then(PathDestination::path).zip(path.file_name()).map(|(folder, name)| folder.join(name));
    file_key(real_path.as_deref().unwrap_or(path))
}

/// Returns the error that says that `path` could not be read because of `error`, which goes to the log.
pub(crate) fn unreadable(path: &Path, error: &io::Error) -> FileChangesError {
    tracing::warn!(path = %path.display(), %error, "something that is to be deleted could not be read");
    FileChangesError::File { path: path.to_path_buf(), reason: format!("cannot be read: {}", FailureReason::of(error)) }
}

#[cfg(test)]
#[path = "../tests/unit/items_to_delete.rs"]
mod tests;
