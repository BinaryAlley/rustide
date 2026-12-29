//! The [`FileRename`] type, and how a file that was renamed on disk is followed in the rest of Rustide (RENAME-037).

use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

use gpui::{App, AsyncApp};
use rustide_platform::{PathDestination, is_name_taken, is_same_path, rename_without_replacing};
use rustide_workspace::{AgentWriting, check_item_name};

use crate::{
    DocumentEdits, DocumentEntry, FileRenameError, GlobalActions, OpenFiles, RenamedFiles, SolutionService,
    document_editors::main_document_well,
    files_in_change::{FileKey, file_key},
    loading_from_disk::opened,
};

/// A new name for a file in its folder, which a change of several files gives it together with the texts ([`GlobalActions::change_files_and_rename`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileRename {
    /// The path that the file has.
    old: PathBuf,
    /// The path that it gets.
    new: PathBuf,
}

impl FileRename {
    /// Creates the rename of the file at `old` to `new`, both absolute.
    pub const fn new(old: PathBuf, new: PathBuf) -> Self {
        Self { old, new }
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
        let placed = PlacedRename { names: self.clone(), real: Self::new(real_old, real_new) };
        PlacedRename::check_all(&[&placed])?;
        Ok(placed)
    }

    /// Returns the rename that takes this one back.
    fn reversed(&self) -> Self {
        Self { old: self.new.clone(), new: self.old.clone() }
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

    /// Returns the rename that takes this one back.
    pub(crate) fn reversed(&self) -> Self {
        Self { names: self.names.reversed(), real: self.real.reversed() }
    }

    /// Goes on to where `next` leads, which begins where this one ends.
    pub(crate) fn go_on_with(&mut self, next: Self) {
        self.names.new = next.names.new;
        self.real.new = next.real.new;
    }

    /// Returns whether the file has another name afterwards.
    pub(crate) fn changes_name(&self) -> bool {
        self.real.old != self.real.new
    }

    /// Checks whether each of `renames` can be made on the disk, one after the other. This reads the disk, so it belongs on a background thread.
    ///
    /// # Errors
    ///
    /// Returns which file is not there or is none, or which name is taken.
    pub(crate) fn check_all(renames: &[&Self]) -> Result<(), FileRenameError> {
        for (place, rename) in renames.iter().enumerate() {
            let old = &rename.names.old;
            match fs::symlink_metadata(&rename.real.old) {
                Ok(metadata) if metadata.is_file() => {}
                Ok(_) => return Err(FileRenameError::NoFile { path: old.clone() }),
                Err(error) if error.kind() == ErrorKind::NotFound => return Err(FileRenameError::Missing { path: old.clone() }),
                Err(error) => return Err(FileRenameError::Failed { path: old.clone(), reason: error.to_string() }),
            }
            let is_free_by_then = renames.iter().take(place).any(|earlier| earlier.old_key() == rename.new_key());
            let is_taken = is_name_taken(&rename.real.old, &rename.real.new);
            if !is_free_by_then && is_taken.map_err(|error| FileRenameError::Failed { path: old.clone(), reason: error.to_string() })? {
                return Err(FileRenameError::AlreadyExists { path: rename.names.new.clone() });
            }
        }
        Ok(())
    }

    /// Renames the file on the disk, and never replaces another one, however late that appeared. This belongs on a background thread.
    ///
    /// # Errors
    ///
    /// Returns why the file has its old name still.
    pub(crate) fn make(&self) -> Result<(), FileRenameError> {
        let FileRename { old, new } = &self.names;
        rename_without_replacing(&self.real.old, &self.real.new).map_err(|error| {
            if error.kind() == ErrorKind::AlreadyExists {
                FileRenameError::AlreadyExists { path: new.clone() }
            } else if error.kind() == ErrorKind::NotFound {
                FileRenameError::Missing { path: old.clone() }
            } else {
                FileRenameError::Failed { path: old.clone(), reason: error.to_string() }
            }
        })
    }
}

/// A rename with the document of its file, which goes along (FILEOP-078).
#[derive(Debug, Clone)]
pub(crate) struct FollowedRename {
    /// The rename.
    pub(crate) placed: PlacedRename,
    /// The document of the file, when it is open.
    document: Option<DocumentEntry>,
}

impl FollowedRename {
    /// Finds the document of the file that `placed` renames.
    ///
    /// # Errors
    ///
    /// Returns that the document cannot go along: it is still loading, its editor cannot give it another name, or another tab has the new name.
    pub(crate) fn new(placed: PlacedRename, app: &App) -> Result<Self, FileRenameError> {
        let document = document_at(&placed.old_key(), &placed.names.old, app);
        let in_the_way = |reason| Err(FileRenameError::Document { path: placed.names.old.clone(), reason });
        if document.as_ref().is_some_and(|entry| entry.is_loading(app)) {
            return in_the_way("is still loading");
        }
        if document.as_ref().is_some_and(|entry| !entry.can_follow_rename(app)) {
            return in_the_way("is open in an editor that cannot give it another name");
        }
        Ok(Self { placed, document })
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
            rename.check_document(app)?;
            if is_free_by_then { Ok(()) } else { rename.check_no_other_document(app) }
        })
    }

    /// Checks that the file is open, or not, as it was at first.
    ///
    /// # Errors
    ///
    /// Returns what has become of its document.
    fn check_document(&self, app: &App) -> Result<(), FileRenameError> {
        let PlacedRename { names, .. } = &self.placed;
        let view_of = |entry: &DocumentEntry| entry.view().entity_id();
        let known = self.document.as_ref().map(view_of);
        let now = document_at(&self.placed.old_key(), &names.old, app).as_ref().map(view_of);
        if known == now {
            return Ok(());
        }
        let is_open = |view| OpenFiles::now(app).with_view(view).is_some();
        let reason = match known {
            None => "was opened meanwhile",
            Some(view) if is_open(view) => "was saved under another name",
            Some(_) => "was closed meanwhile",
        };
        Err(FileRenameError::Document { path: names.old.clone(), reason })
    }

    /// Checks that no other document has the new name.
    ///
    /// # Errors
    ///
    /// Returns that one has it.
    fn check_no_other_document(&self, app: &App) -> Result<(), FileRenameError> {
        let new = &self.placed.names.new;
        let known = self.document.as_ref().map(|entry| entry.view().entity_id());
        match document_at(&self.placed.new_key(), new, app) {
            Some(other) if Some(other.view().entity_id()) != known => Err(FileRenameError::Document { path: new.clone(), reason: "is open in another tab" }),
            Some(_) | None => Ok(()),
        }
    }

    /// Waits until the document is not being saved any more. A save that is wanted from then on waits for the rename as long as both names are held.
    pub(crate) async fn wait_for_save(&self) {
        if let Some(document) = &self.document {
            document.save_ended().await;
        }
    }

    /// Notes that both files are being written until the returned values are dropped, when an agent is behind that or its text is in the document
    /// (MCPOPTIONS-061).
    pub(crate) fn note_writing(&self, app: &mut App) -> Vec<AgentWriting> {
        let has_text_of_agents = self.document.is_some() && DocumentEdits::holds_text_of_agents(app, &self.placed.names.old);
        let FileRename { old, new } = &self.placed.names;
        [old, new].into_iter().filter_map(|path| DocumentEntry::note_writing((path, None), has_text_of_agents, app)).collect()
    }

    /// Lets everybody follow the file, which has its new name on the disk now: its document with its unsaved edits, its steps and its place among the tabs
    /// (FILEOP-078), the actions that changed it before, the projects and the Solution Explorer, and whoever follows [`RenamedFiles`], such as Git and the
    /// breakpoints (FILEOP-191). The language host is told by who has changed the files. [`Self::check_all`] was asked in the same turn.
    pub(crate) fn follow(&self, app: &mut App) {
        let FileRename { old, new } = &self.placed.names;
        // How many edits the document had belongs to its new name before anybody asks.
        DocumentEdits::follow_rename(app, old, new);
        RenamedFiles::report(app, old, new);
        if let Some(document) = &self.document {
            let renewed = document.follow_rename(new.clone(), self.placed.new_destination(), app);
            if let Some(well) = main_document_well(app) {
                well.update(app, |documents, context| documents.replace(renewed, context));
            }
        }
        GlobalActions::follow_rename(app, &self.placed);
        if let Some(solution) = SolutionService::main(app) {
            solution.update(app, |service, context| service.follow_files([old.clone(), new.clone()].into(), context));
        }
    }
}

/// Waits until the document of the file at `path`, which leads to a file with the key `key`, has its text, if it is open.
pub(crate) async fn wait_until_opened(path: &Path, key: &FileKey, app: &mut AsyncApp) {
    let loading = app.update(|read_app| document_at(key, path, read_app).filter(|entry| entry.is_loading(read_app)));
    if let Some(entry) = loading {
        opened(&entry, app).await;
    }
}

/// Returns the open document of the file with the key `key`, also one that a tab shows beside something else, or one that is still being read and has the path
/// `path`.
fn document_at(key: &FileKey, path: &Path, app: &App) -> Option<DocumentEntry> {
    let (open_files, beside) = (OpenFiles::now(app), OpenFiles::shown_beside(app));
    let known = open_files.of_key(key).or_else(|| beside.of_key(key)).cloned();
    known.or_else(|| main_document_well(app)?.read(app).find(path).cloned())
}
