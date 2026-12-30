//! The [`FileRename`] type, and how a file or folder that was renamed on disk is followed in the rest of Rustide (RENAME-037, FILEOP-078).

use std::{
    fs,
    io::{self, ErrorKind},
    path::{Path, PathBuf},
};

use gpui::{App, AsyncApp, EntityId};
use rustide_platform::{PathDestination, is_name_taken, is_same_path, path_after_rename, rename_without_replacing};
use rustide_workspace::{AgentWriting, FailureReason, check_item_name};

use crate::{
    DocumentEdits, DocumentEntry, FileRenameError, GlobalActions, OpenFiles, RenamedFiles, SolutionService,
    document_editors::{main_document_well, open_documents},
    files_in_change::{FileKey, file_key},
    loading_from_disk::opened,
};

/// A new name for a file in its folder, which a change of several files gives it together with the texts ([`GlobalActions::change_files_and_rename`]), or for a
/// file or folder that [`crate::rename_items`] renames.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileRename {
    /// The path that the file has.
    old: PathBuf,
    /// The path that it gets.
    new: PathBuf,
    /// Whether it is a folder.
    is_folder: bool,
}

impl FileRename {
    /// Creates the rename of the file at `old` to `new`, both absolute.
    pub const fn new(old: PathBuf, new: PathBuf) -> Self {
        Self { old, new, is_folder: false }
    }

    /// Creates the rename of the folder at `old` to `new`, both absolute.
    pub(crate) const fn of_folder(old: PathBuf, new: PathBuf) -> Self {
        Self { old, new, is_folder: true }
    }

    /// Returns the path that the file has.
    pub fn old_path(&self) -> &Path {
        &self.old
    }

    /// Returns the path that the file gets.
    pub fn new_path(&self) -> &Path {
        &self.new
    }

    /// Checks whether any file may have the new name (FILEOP-075). It goes by the name alone, which whoever chose it knows, and not by files.
    ///
    /// # Errors
    ///
    /// Returns what is wrong with the name.
    pub fn check_name(&self) -> Result<(), FileRenameError> {
        let name = self.new.file_name().unwrap_or_default().to_string_lossy();
        check_item_name(&name).map_err(|error| FileRenameError::Name { name: name.into_owned(), error })
    }

    /// Checks whether the file can get its new name as far as the disk tells now. The change asks all of this again by itself, so this is for saying it before.
    /// It reads the disk, so it belongs on a background thread. An agent may be told the answer only when it may use both paths (FILEOP-212).
    ///
    /// # Errors
    ///
    /// Returns what is in the way: the new path is in another folder, no file may have such a name (FILEOP-075), the file is a link, it is not there or no
    /// file, or something has the name already. A link to a folder above the file is followed. A name that differs in its letter case only is free
    /// (FILEOP-076).
    pub fn check(&self) -> Result<(), FileRenameError> {
        self.place().map(drop)
    }

    /// Checks what [`Self::check`] does, and returns the rename with the places on the disk.
    ///
    /// # Errors
    ///
    /// Returns what [`Self::check`] does.
    pub(crate) fn place(&self) -> Result<PlacedRename, FileRenameError> {
        let other_folder = || FileRenameError::OtherFolder { path: self.new.clone() };
        let (folder, _) = self.new.parent().zip(self.new.file_name()).ok_or_else(other_folder)?;
        if !self.old.parent().is_some_and(|old_folder| is_same_path(old_folder, folder)) {
            return Err(other_folder());
        }
        self.check_name()?;
        if fs::symlink_metadata(&self.old).is_ok_and(|metadata| metadata.is_symlink()) {
            return Err(FileRenameError::Link { path: self.old.clone() });
        }
        let destination = PathDestination::of(&self.old);
        let real_old = destination.path().unwrap_or(&self.old).to_path_buf();
        let real_new = real_old.with_file_name(self.new.file_name().unwrap_or_default());
        let placed = PlacedRename { names: self.clone(), real: Self { old: real_old, new: real_new, is_folder: self.is_folder } };
        PlacedRename::check_all(&[&placed])?;
        Ok(placed)
    }

    /// Returns the rename with the places on the disk, also when the new path is in another folder, for somebody who has made sure by other means that it can
    /// be made ([`crate::transfer_items`]). This reads the disk, so it belongs on a background thread.
    pub(crate) fn placed_elsewhere(self) -> PlacedRename {
        let real = |path: &Path| PathDestination::of(path).path().unwrap_or(path).to_path_buf();
        let new_folder = self.new.parent().map(real).unwrap_or_default();
        let real = Self { old: real(&self.old), new: new_folder.join(self.new.file_name().unwrap_or_default()), is_folder: self.is_folder };
        PlacedRename { names: self, real }
    }

    /// Returns the rename that takes this one back.
    fn reversed(&self) -> Self {
        Self { old: self.new.clone(), new: self.old.clone(), is_folder: self.is_folder }
    }

    /// Lets the paths that are below the folder that `folder` has renamed be those that they are now.
    fn follow_folder(&mut self, folder: &Self) {
        for path in [&mut self.old, &mut self.new] {
            if !is_same_path(path, &folder.old)
                && let Some(renamed) = path_after_rename(path, &folder.old, &folder.new)
            {
                *path = renamed;
            }
        }
    }

    /// Returns the error that says that the operating system did not rename the file or folder because of `error`, which goes to the log.
    fn failed(&self, error: &io::Error) -> FileRenameError {
        tracing::warn!(path = %self.old.display(), %error, "a file or folder could not be renamed");
        let told = FailureReason::of(error);
        // Windows says the same of a folder in which a program uses something (FILEOP-181).
        let reason = if self.is_folder && told == FailureReason::NoPermission { FailureReason::InUseOrNoPermission } else { told };
        FileRenameError::Failed { path: self.old.clone(), reason }
    }
}

/// A rename of which it is known where its paths lead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PlacedRename {
    /// The paths by which people know the file.
    names: FileRename,
    /// The paths without links.
    real: FileRename,
}

impl PlacedRename {
    /// Returns the paths by which people know the file.
    pub(crate) const fn names(&self) -> &FileRename {
        &self.names
    }

    /// Returns what tells the file from others before the rename.
    pub(crate) fn old_key(&self) -> FileKey {
        file_key(&self.real.old)
    }

    /// Returns what tells it from others afterwards.
    pub(crate) fn new_key(&self) -> FileKey {
        file_key(&self.real.new)
    }

    /// Returns where the new path leads.
    pub(crate) fn new_destination(&self) -> PathDestination {
        PathDestination::by_name(&self.real.new)
    }

    /// Returns the path by which people know the file of `document`, which goes along.
    fn path_of<'own>(&'own self, document: &'own DocumentEntry) -> &'own Path {
        if self.names.is_folder { document.path() } else { &self.names.old }
    }

    /// Returns the rename that takes this one back.
    pub(crate) fn reversed(&self) -> Self {
        Self { names: self.names.reversed(), real: self.real.reversed() }
    }

    /// Goes on to where `next` leads, which begins where this one ends.
    pub(crate) fn go_on_with(&mut self, next: Self) {
        self.names.new = next.names.new;
        self.real.new = next.real.new;
    }

    /// Returns what the path `path`, by which people know a file that `real` leads to, is after the rename, and where it leads then. It is `None` when the file
    /// neither is the renamed one nor is below it.
    pub(crate) fn place_after(&self, path: &Path, real: &Path) -> Option<(PathBuf, PathDestination)> {
        let real_after = path_after_rename(real, &self.real.old, &self.real.new)?;
        let is_itself = real_after == self.real.new;
        let shown = path_after_rename(path, &self.names.old, &self.names.new);
        let shown = shown.unwrap_or_else(|| if is_itself { self.names.new.clone() } else { real_after.clone() });
        Some((shown, PathDestination::by_name(&real_after)))
    }

    /// Lets this rename, which was made before or is to be made, find its file again after `folder` has renamed a folder above it.
    pub(crate) fn follow_folder(&mut self, folder: &Self) {
        self.names.follow_folder(&folder.names);
        self.real.follow_folder(&folder.real);
    }

    /// Returns whether the file has another name afterwards.
    pub(crate) fn changes_name(&self) -> bool {
        self.real.old != self.real.new
    }

    /// Checks whether each of `renames` can be made on the disk, one after the other. This reads the disk, so it belongs on a background thread.
    ///
    /// # Errors
    ///
    /// Returns which file or folder is not there or is none, or which name is taken.
    pub(crate) fn check_all(renames: &[&Self]) -> Result<(), FileRenameError> {
        for (place, rename) in renames.iter().enumerate() {
            let old = &rename.names.old;
            match fs::symlink_metadata(&rename.real.old) {
                Ok(metadata) if rename.names.is_folder && metadata.is_dir() => {}
                Ok(metadata) if !rename.names.is_folder && metadata.is_file() => {}
                Ok(_) if rename.names.is_folder => return Err(FileRenameError::NoFolder { path: old.clone() }),
                Ok(_) => return Err(FileRenameError::NoFile { path: old.clone() }),
                Err(error) if error.kind() == ErrorKind::NotFound => return Err(FileRenameError::Missing { path: old.clone() }),
                Err(error) => return Err(rename.names.failed(&error)),
            }
            let is_free_by_then = renames.iter().take(place).any(|earlier| earlier.old_key() == rename.new_key());
            let is_taken = is_name_taken(&rename.real.old, &rename.real.new);
            if !is_free_by_then && is_taken.map_err(|error| rename.names.failed(&error))? {
                return Err(FileRenameError::AlreadyExists { path: rename.names.new.clone() });
            }
        }
        Ok(())
    }

    /// Renames the file or folder on the disk, and never replaces another one, however late that appeared. This belongs on a background thread.
    ///
    /// # Errors
    ///
    /// Returns why the file has its old name still.
    pub(crate) fn make(&self) -> Result<(), FileRenameError> {
        let FileRename { old, new, .. } = &self.names;
        rename_without_replacing(&self.real.old, &self.real.new).map_err(|error| {
            if error.kind() == ErrorKind::AlreadyExists {
                FileRenameError::AlreadyExists { path: new.clone() }
            } else if error.kind() == ErrorKind::NotFound {
                FileRenameError::Missing { path: old.clone() }
            } else {
                self.names.failed(&error)
            }
        })
    }
}

/// A rename with the documents that go along (FILEOP-078).
#[derive(Debug, Clone)]
pub(crate) struct FollowedRename {
    /// The rename.
    pub(crate) placed: PlacedRename,
    /// The document of the file, when it is open, or those of all files below the folder that are.
    documents: Vec<DocumentEntry>,
}

impl FollowedRename {
    /// Finds the documents of the files that `placed` renames.
    ///
    /// # Errors
    ///
    /// Returns that a document cannot go along: it is still loading, or its editor cannot give it another name.
    pub(crate) fn new(placed: PlacedRename, app: &App) -> Result<Self, FileRenameError> {
        let documents = documents_of(&placed, app);
        for document in &documents {
            let path = placed.path_of(document).to_path_buf();
            if document.is_loading(app) {
                return Err(FileRenameError::Document { path, reason: "is still loading" });
            }
            if !document.can_follow_rename(app) {
                return Err(FileRenameError::Document { path, reason: "is open in an editor that cannot give it another name" });
            }
        }
        Ok(Self { placed, documents })
    }

    /// Checks that each file of `renames`, which are made in this order, is open, or not, as it was at first, and that no other tab has the new name by then.
    /// It holds for this turn of the user interface thread.
    ///
    /// # Errors
    ///
    /// Returns which document is in the way.
    pub(crate) fn check_all(renames: &[Self], app: &App) -> Result<(), FileRenameError> {
        renames.iter().enumerate().try_for_each(|(place, rename)| {
            let is_free_by_then = renames.iter().take(place).any(|earlier| earlier.placed.old_key() == rename.placed.new_key());
            rename.check_documents(app)?;
            if is_free_by_then { Ok(()) } else { rename.check_no_other_document(app) }
        })
    }

    /// Checks that the same files are open as at first.
    ///
    /// # Errors
    ///
    /// Returns what has become of a document.
    fn check_documents(&self, app: &App) -> Result<(), FileRenameError> {
        let now = documents_of(&self.placed, app);
        let is_among = |entry: &DocumentEntry, others: &[DocumentEntry]| others.iter().any(|other| view_of(other) == view_of(entry));
        if let Some(gone) = self.documents.iter().find(|known| !is_among(known, &now)) {
            let is_open = OpenFiles::now(app).with_view(view_of(gone)).is_some();
            let reason = if is_open { "was saved under another name" } else { "was closed meanwhile" };
            return Err(FileRenameError::Document { path: self.placed.path_of(gone).to_path_buf(), reason });
        }
        match now.iter().find(|entry| !is_among(entry, &self.documents)) {
            Some(opened) => Err(FileRenameError::Document { path: self.placed.path_of(opened).to_path_buf(), reason: "was opened meanwhile" }),
            None => Ok(()),
        }
    }

    /// Checks that no other document has the new name.
    ///
    /// # Errors
    ///
    /// Returns that one has it.
    fn check_no_other_document(&self, app: &App) -> Result<(), FileRenameError> {
        let back = self.placed.reversed();
        let is_known = |entry: &DocumentEntry| self.documents.iter().any(|known| view_of(known) == view_of(entry));
        match documents_of(&back, app).iter().find(|entry| !is_known(entry)) {
            Some(other) => Err(FileRenameError::Document { path: back.path_of(other).to_path_buf(), reason: "is open in another tab" }),
            None => Ok(()),
        }
    }

    /// Waits until no document is being saved any more. A save that is wanted from then on waits for the rename as long as both names are held.
    pub(crate) async fn wait_for_save(&self) {
        for document in &self.documents {
            document.save_ended().await;
        }
    }

    /// Notes that both files are being written until the returned values are dropped, when an agent is behind that or its text is in the document
    /// (MCPOPTIONS-061).
    pub(crate) fn note_writing(&self, app: &mut App) -> Vec<AgentWriting> {
        let has_text_of_agents = self.documents.iter().any(|document| DocumentEdits::holds_text_of_agents(app, self.placed.path_of(document)));
        let FileRename { old, new, .. } = &self.placed.names;
        [old, new].into_iter().filter_map(|path| DocumentEntry::note_writing((path, None), has_text_of_agents, app)).collect()
    }

    /// Lets everybody follow the file, which has its new name on the disk now, as [`Self::follow_with_documents`] says, and the projects too. The language host
    /// is told by who has changed the files. [`Self::check_all`] was asked in the same turn.
    pub(crate) fn follow(&self, app: &mut App) {
        self.follow_with_documents(app);
        let FileRename { old, new, .. } = &self.placed.names;
        if let Some(solution) = SolutionService::main(app) {
            solution.update(app, |service, context| service.follow_files([old.clone(), new.clone()].into(), context));
        }
    }

    /// Lets everybody but the projects and the language host follow the file or folder: its documents with their unsaved edits, their steps and their places
    /// among the tabs (FILEOP-078), the actions that changed the files before, the Solution Explorer, and whoever follows [`RenamedFiles`], such as Git and the
    /// breakpoints (FILEOP-191).
    pub(crate) fn follow_with_documents(&self, app: &mut App) {
        let FileRename { old, new, .. } = &self.placed.names;
        // How many edits a document had belongs to its new name before anybody asks.
        DocumentEdits::follow_rename(app, old, new);
        RenamedFiles::report(app, old, new);
        for document in &self.documents {
            let real = document.destination(app).and_then(|destination| destination.path().map(Path::to_path_buf));
            let real = real.unwrap_or_else(|| document.path().to_path_buf());
            let place = self.placed.place_after(document.path(), &real);
            let (path, destination) = place.unwrap_or_else(|| (new.clone(), self.placed.new_destination()));
            let renewed = document.follow_rename(path, destination, app);
            if let Some(well) = main_document_well(app) {
                well.update(app, |documents, context| documents.replace(renewed, context));
            }
        }
        GlobalActions::follow_rename(app, &self.placed);
    }
}

/// Returns the view of `entry`, which tells its document from others.
fn view_of(entry: &DocumentEntry) -> EntityId {
    entry.view().entity_id()
}

/// Waits until the documents of the files that `placed` renames have their texts, as far as they are open.
pub(crate) async fn wait_until_opened(placed: &PlacedRename, app: &mut AsyncApp) {
    let loading: Vec<DocumentEntry> = app.update(|read_app| documents_of(placed, read_app).into_iter().filter(|entry| entry.is_loading(read_app)).collect());
    for entry in loading {
        opened(&entry, app).await;
    }
}

/// Returns the open documents that go along with `placed`: that of the file, or those of all files below the folder.
fn documents_of(placed: &PlacedRename, app: &App) -> Vec<DocumentEntry> {
    let (key, path) = (placed.old_key(), &placed.names.old);
    if !placed.names.is_folder {
        return document_at(&key, path, app).into_iter().collect();
    }
    let (open_files, beside) = (OpenFiles::now(app), OpenFiles::shown_beside(app));
    let mut documents: Vec<DocumentEntry> = Vec::new();
    // One that is still being read is known by its path alone.
    let by_path = open_documents(app).into_iter().filter(|entry| entry.is_loading(app) && path_after_rename(entry.path(), path, path).is_some());
    for entry in open_files.below(&key).chain(beside.below(&key)).cloned().chain(by_path) {
        if !documents.iter().any(|known| view_of(known) == view_of(&entry)) {
            documents.push(entry);
        }
    }
    documents
}

/// Returns the open document of the file with the key `key`, also one that a tab shows beside something else, or one that is still being read and has the path
/// `path`.
fn document_at(key: &FileKey, path: &Path, app: &App) -> Option<DocumentEntry> {
    let (open_files, beside) = (OpenFiles::now(app), OpenFiles::shown_beside(app));
    let known = open_files.of_key(key).or_else(|| beside.of_key(key)).cloned();
    known.or_else(|| main_document_well(app)?.read(app).find(path).cloned())
}
