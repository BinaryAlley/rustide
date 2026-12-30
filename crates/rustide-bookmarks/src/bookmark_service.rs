//! The [`BookmarkService`] type.

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    rc::Rc,
    slice,
    sync::Arc,
    time::Duration,
};

use gpui::{App, AppContext as _, Context, Entity, EventEmitter, Subscription, Task};
use rustide_platform::PathDestination;
use rustide_user_interface::{DocumentEdits, DocumentEditsEvent, ExitWork, FileAccess, RegistrationError, RenamedFiles, SolutionState, register_exit_work};
use rustide_workspace::{DocumentEdit, EditLog, MOST_BOOKMARKS, RememberedBookmarks, SolutionStateFolder, SourcePosition, group_name};

use crate::{
    bookmark::{Bookmark, BookmarkId, FolderId},
    bookmark_list::{BookmarkList, BookmarkMovement, UNUSABLE_NAME},
    bookmark_memory::BookmarkMemory,
};

/// The longest time that an exiting Rustide waits for the bookmarks to be written.
const WRITING_PATIENCE: Duration = Duration::from_secs(5);

/// The bookmarks of the user, whether or not a window shows them (specs/editor/bookmarks.md). This is the one place that knows them.
///
/// Whoever shows them observes the entity, which notifies once for all that changed together, and not when nothing did. Whoever does something for the
/// bookmarks of each file subscribes to [`ChangedBookmarks`]. They follow every edit of an open document and every rename by themselves. The functions that
/// change them do not know on whose behalf they are called: whoever calls them asks [`BookmarkService::may_use`] first (BOOKMARK-061).
#[derive(Debug)]
pub(crate) struct BookmarkService {
    /// The bookmarks and the folders, where their text is in the open documents.
    bookmarks: BookmarkList,
    /// The edits that are not in a file yet.
    edits: EditLog,
    /// The open solution, which keeps them.
    solution: Option<KeepingSolution>,
    /// What reads and writes what a solution keeps.
    memory: BookmarkMemory,
    /// The bookmark that a command went to last (BOOKMARK-020).
    last_visited: Option<BookmarkId>,
    /// Where the paths of the files with bookmarks lead, as far as that is known.
    destinations: HashMap<PathBuf, PathDestination>,
    /// Finds out where the others lead.
    following: Option<Task<()>>,
    /// The subscription to the open solution.
    _subscription: Subscription,
}

/// The state folder of the open solution.
#[derive(Debug)]
struct KeepingSolution {
    /// The folder.
    folder: SolutionStateFolder,
    /// Reads what was kept; `None` once that is done. Nothing is written before.
    reading: Option<Task<()>>,
}

/// Which bookmarks have changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ChangedBookmarks {
    /// Those in the file at this path, whose bookmarks can have it written in another way.
    InFile(PathBuf),
    /// Any of them.
    All,
}

impl EventEmitter<ChangedBookmarks> for BookmarkService {}

impl BookmarkService {
    /// Creates the service of `app`, which keeps the bookmarks with the open solution.
    ///
    /// # Errors
    ///
    /// Returns the error of [`register_exit_work`] when this was called before.
    pub(crate) fn register(app: &mut App) -> Result<Entity<Self>, RegistrationError> {
        let service = app.new(|context: &mut Context<'_, Self>| Self {
            bookmarks: BookmarkList::default(),
            edits: EditLog::default(),
            solution: None,
            memory: BookmarkMemory::new(context),
            last_visited: None,
            destinations: HashMap::new(),
            following: None,
            _subscription: context.observe_global::<SolutionState>(Self::follow_solution),
        });
        let finished = service.clone();
        let finish = Rc::new(move |finish_app: &mut App| {
            let written = finished.update(finish_app, |this, _| {
                this.keep_at_end();
                this.memory.finish()
            });
            finish_app.background_spawn(async move { written.recv().await.map_err(|_| "the bookmarks are not remembered any more".to_owned()) })
        });
        register_exit_work(app, ExitWork { name: "Bookmarks", limit: WRITING_PATIENCE, finish })?;
        let edited = service.clone();
        DocumentEdits::follow(app, Rc::new(move |event, follower_app| edited.update(follower_app, |this, context| this.follow_edits(event, context))));
        let renamed = service.clone();
        RenamedFiles::follow(app, move |old, new, follower_app| renamed.update(follower_app, |this, context| this.follow_rename(old, new, context)));
        service.update(app, Self::follow_solution);
        Ok(service)
    }

    /// Returns the bookmarks and the folders.
    pub(crate) const fn list(&self) -> &BookmarkList {
        &self.bookmarks
    }

    /// Returns the bookmark that a command went to last, if it is still there.
    pub(crate) fn last_visited(&self) -> Option<BookmarkId> {
        self.last_visited.filter(|id| self.bookmarks.get(*id).is_some())
    }

    /// Takes that a command went to the bookmark `id`.
    pub(crate) const fn visit(&mut self, id: BookmarkId) {
        self.last_visited = Some(id);
    }

    /// Returns whether the one with `access` may be told of `bookmark` and may change it. Where a path leads is only known a moment after its first bookmark
    /// was set. Until then an agent may not use it, since the path can go through a link.
    pub(crate) fn may_use(&self, bookmark: &Bookmark, access: &FileAccess) -> bool {
        access.is_unrestricted() || self.destinations.get(&*bookmark.path).is_some_and(|known| access.check(&bookmark.path, Some(known)).is_ok())
    }

    /// Sets a bookmark at `place` in the file at `path`, for the one with `access`, whose other bookmarks decide what it is called.
    ///
    /// # Errors
    ///
    /// Returns that the line has one, or that there are too many.
    pub(crate) fn set(&mut self, path: &Path, place: SourcePosition, access: &FileAccess, context: &mut Context<'_, Self>) -> Result<BookmarkId, String> {
        let name = self.bookmarks.new_name(|bookmark| self.may_use(bookmark, access));
        let bookmark = Bookmark { path: path.into(), place, name, is_enabled: true, folder: None };
        let id = self.bookmarks.add(bookmark).ok_or_else(|| format!("The line has a bookmark, or there are {MOST_BOOKMARKS} already."))?;
        self.finish_change(context);
        Ok(id)
    }

    /// Removes the bookmarks `ids`, as far as they are there.
    pub(crate) fn remove(&mut self, ids: &[BookmarkId], context: &mut Context<'_, Self>) {
        if self.bookmarks.remove(&ids.iter().copied().collect()) {
            self.finish_change(context);
        }
    }

    /// Removes the bookmarks `ids`, and the folders `folders` with what is in them, as far as they are there.
    pub(crate) fn delete(&mut self, ids: &HashSet<BookmarkId>, folders: &HashSet<FolderId>, context: &mut Context<'_, Self>) {
        self.bookmarks.remove(ids);
        self.bookmarks.remove_folders(folders);
        self.finish_change(context);
    }

    /// Switches the bookmarks `ids` on or off, as far as they are there.
    pub(crate) fn set_enabled(&mut self, ids: &[BookmarkId], is_enabled: bool, context: &mut Context<'_, Self>) {
        if self.bookmarks.change_each(ids, |bookmark| bookmark.is_enabled = is_enabled) {
            self.finish_change(context);
        }
    }

    /// Calls the bookmark `id` `name`.
    ///
    /// # Errors
    ///
    /// Returns that the name cannot be used.
    pub(crate) fn rename(&mut self, id: BookmarkId, name: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        let written: Arc<str> = group_name(name).ok_or(UNUSABLE_NAME)?.into();
        if self.bookmarks.change_each(&[id], |bookmark| bookmark.name = Arc::clone(&written)) {
            self.finish_change(context);
        }
        Ok(())
    }

    /// Lets `change` change the folders and what is in them.
    ///
    /// # Errors
    ///
    /// Returns what `change` does. Nothing has changed then.
    pub(crate) fn change_folders<R>(
        &mut self,
        change: impl FnOnce(&mut BookmarkList) -> Result<R, String>,
        context: &mut Context<'_, Self>,
    ) -> Result<R, String> {
        let changed = change(&mut self.bookmarks)?;
        self.finish_change(context);
        Ok(changed)
    }

    /// Keeps what the user has changed, and tells of it.
    fn finish_change(&mut self, context: &mut Context<'_, Self>) {
        self.follow_paths(context);
        self.write();
        Self::tell(ChangedBookmarks::All, context);
    }

    /// Tells the observers that something has changed, and the subscribers what.
    fn tell(changed: ChangedBookmarks, context: &mut Context<'_, Self>) {
        context.emit(changed);
        context.notify();
    }

    /// Finds out in the background where the paths lead that are new in the list.
    fn follow_paths(&mut self, context: &Context<'_, Self>) {
        let wanted: HashSet<&Path> = self.bookmarks.files().collect();
        self.destinations.retain(|path, _| wanted.contains(path.as_path()));
        let unknown: Vec<PathBuf> = wanted.into_iter().filter(|path| !self.destinations.contains_key(*path)).map(Path::to_path_buf).collect();
        if unknown.is_empty() {
            return;
        }
        let finding = context.background_spawn(async move {
            let follow = |path: PathBuf| {
                let destination = PathDestination::of(&path);
                (path, destination)
            };
            unknown.into_iter().map(follow).collect::<Vec<_>>()
        });
        self.following = Some(context.spawn(async move |service, task_context| {
            let found = finding.await;
            if service.update(task_context, |this, _| this.destinations.extend(found)).is_err() {
                tracing::debug!("the paths of the bookmarks were followed after Rustide had let go of them");
            }
        }));
    }

    /// Returns whether the bookmarks that the open solution kept are still being read.
    pub(crate) fn is_reading(&self) -> bool {
        self.solution.as_ref().is_some_and(|solution| solution.reading.is_some())
    }

    /// Writes the bookmarks for the open solution. Without one they are not kept, and until the kept ones are read, writing would lose those.
    fn write(&self) {
        if let Some(solution) = self.solution.as_ref().filter(|solution| solution.reading.is_none()) {
            self.memory.write(solution.folder.clone(), self.as_in_files());
        }
    }

    /// Writes the bookmarks because the solution closes or Rustide ends. While the kept ones are not known, what was set is added to them.
    fn keep_at_end(&self) {
        let Some(solution) = &self.solution else { return };
        if solution.reading.is_none() {
            self.write();
        } else if !self.bookmarks.is_empty() {
            self.memory.add(solution.folder.clone(), self.as_in_files());
        }
    }

    /// Returns the bookmarks where they stand in the files on the disk (BOOKMARK-050). One whose line is in no file is left out.
    fn as_in_files(&self) -> RememberedBookmarks {
        let edited: Vec<&Path> = self.bookmarks.files().filter(|path| self.unsaved_edits(path).next().is_some()).collect();
        if edited.is_empty() {
            return self.bookmarks.to_remembered();
        }
        let (mut in_files, mut taken_back) = (self.bookmarks.clone(), self.edits.clone());
        for path in edited {
            let before = taken_back.next_number();
            taken_back.take_back_unsaved(path);
            let steps: Vec<DocumentEdit> = taken_back.steps(path, before..taken_back.next_number()).collect();
            in_files.follow_edits(path, &steps);
        }
        in_files.to_remembered()
    }

    /// Returns the edits of the document at `path` that are not in its file, in order.
    fn unsaved_edits(&self, path: &Path) -> impl Iterator<Item = DocumentEdit> {
        self.edits.steps(path, self.edits.first_unsaved(path)..self.edits.next_number())
    }

    /// Takes over which solution is open. The bookmarks of the one before go, and those of the new one are read.
    fn follow_solution(&mut self, context: &mut Context<'_, Self>) {
        let folder = SolutionState::folder(context);
        if folder.as_ref().map(SolutionStateFolder::path) == self.solution.as_ref().map(|solution| solution.folder.path()) {
            return;
        }
        self.keep_at_end();
        self.bookmarks.clear();
        self.last_visited = None;
        self.solution = folder.map(|folder| {
            let stored = self.memory.read(folder.clone());
            let reading = context.spawn(async move |service, task_context| {
                // The channel closes without a word only when Rustide ends.
                let Ok(kept) = stored.recv().await else { return };
                if service.update(task_context, |this, update_context| this.take_kept(kept, update_context)).is_err() {
                    tracing::debug!("the bookmarks of a solution were read after Rustide had let go of them");
                }
            });
            KeepingSolution { folder, reading: Some(reading) }
        });
        Self::tell(ChangedBookmarks::All, context);
    }

    /// Takes `kept`, what the open solution has, before what was set meanwhile.
    fn take_kept(&mut self, kept: RememberedBookmarks, context: &mut Context<'_, Self>) {
        let reading = self.solution.as_mut().and_then(|solution| solution.reading.take());
        let has_new = !self.bookmarks.is_empty();
        let mut read = BookmarkList::default();
        read.add_remembered(kept);
        // The file has them where they stand on the disk, and the documents can have edits.
        let edited: Vec<PathBuf> = read.files().map(Path::to_path_buf).collect();
        for path in edited {
            let steps: Vec<DocumentEdit> = self.unsaved_edits(&path).collect();
            read.follow_edits(&path, &steps);
        }
        self.bookmarks.add_remembered(read.to_remembered());
        if has_new {
            self.write();
        }
        self.follow_paths(context);
        Self::tell(ChangedBookmarks::All, context);
        // It is what runs this, so it goes last.
        if let Some(task) = reading {
            task.detach();
        }
    }

    /// Follows what happened to the text of a document (BOOKMARK-011, BOOKMARK-012).
    fn follow_edits(&mut self, event: DocumentEditsEvent<'_>, context: &mut Context<'_, Self>) {
        match event {
            DocumentEditsEvent::Edited { path, edit, .. } => {
                self.edits.record(path, slice::from_ref(edit));
                self.move_in(path, slice::from_ref(edit), context);
            }
            DocumentEditsEvent::Saved { path, unsaved_count } => {
                self.edits.mark_saved(path, unsaved_count);
                self.edits.forget_saved_in(path, self.edits.next_number());
                // They stand elsewhere in the file now, and one that was gone with its line is gone there too.
                self.write();
            }
            DocumentEditsEvent::Discarded { path } => {
                let before = self.edits.next_number();
                self.edits.take_back_unsaved(path);
                let steps: Vec<DocumentEdit> = self.edits.steps(path, before..self.edits.next_number()).collect();
                self.move_in(path, &steps, context);
                self.edits.forget_saved_in(path, self.edits.next_number());
                self.write();
            }
        }
    }

    /// Moves the bookmarks in the file at `path` as `edits` do, one after the other. This runs with every key that is typed, so it looks at the bookmarks of
    /// that file alone (BOOKMARK-052).
    fn move_in(&mut self, path: &Path, edits: &[DocumentEdit], context: &mut Context<'_, Self>) {
        match self.bookmarks.follow_edits(path, edits) {
            BookmarkMovement::Nothing => {}
            BookmarkMovement::Moved => Self::tell(ChangedBookmarks::InFile(path.to_path_buf()), context),
        }
    }

    /// Takes that the file or folder at `old` is called `new` now.
    fn follow_rename(&mut self, old: &Path, new: &Path, context: &mut Context<'_, Self>) {
        // The document can be open with unsaved edits, which the bookmarks follow back when it is closed without saving.
        self.edits.follow_rename(old, new);
        if self.bookmarks.rename(old, new) {
            self.finish_change(context);
        }
    }
}
