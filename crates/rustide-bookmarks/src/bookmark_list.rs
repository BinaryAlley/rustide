//! The [`BookmarkList`] type.

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::Arc,
};

use rustide_platform::{PathMap, is_same_path};
use rustide_workspace::{DocumentEdit, MOST_BOOKMARK_FOLDERS, MOST_BOOKMARKS, RememberedBookmark, RememberedBookmarks, SourcePosition, group_name};

use crate::bookmark::{Bookmark, BookmarkFolder, BookmarkId, FolderId};

/// What a new bookmark is called, before its number.
const NEW_BOOKMARK: &str = "Bookmark";

/// What a new folder is called, before its number.
const NEW_FOLDER: &str = "Folder";

/// Why a name cannot be used.
pub(crate) const UNUSABLE_NAME: &str = "A name has to be one line with 1 to 100 characters.";

/// What an edit did to the bookmarks of its document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BookmarkMovement {
    /// Each is on its line.
    Nothing,
    /// One is on another line, or gone.
    Moved,
}

/// The bookmarks and their folders, in the order of the Bookmarks window (BOOKMARK-042). There is at most one on a line.
///
/// What an edit asks for is found by the file, so that it costs nothing for the bookmarks of others (BOOKMARK-052).
#[derive(Debug, Clone, Default)]
pub(crate) struct BookmarkList {
    /// The bookmarks.
    entries: HashMap<BookmarkId, Bookmark>,
    /// Their order among those that are in the same folder, or in none.
    order: Vec<BookmarkId>,
    /// The bookmarks of each file, by line.
    files: PathMap<Vec<BookmarkId>>,
    /// The folders, in their order.
    folders: Vec<BookmarkFolder>,
    /// The number of the last bookmark or folder.
    last_number: u64,
}

impl BookmarkList {
    /// Returns whether there is neither a bookmark nor a folder.
    pub(crate) fn is_empty(&self) -> bool {
        self.entries.is_empty() && self.folders.is_empty()
    }

    /// Returns the bookmark `id`, or `None` when it is gone.
    pub(crate) fn get(&self, id: BookmarkId) -> Option<&Bookmark> {
        self.entries.get(&id)
    }

    /// Returns all bookmarks, in no particular order.
    pub(crate) fn all(&self) -> impl Iterator<Item = (BookmarkId, &Bookmark)> {
        self.entries.iter().map(|(id, bookmark)| (*id, bookmark))
    }

    /// Returns the bookmarks in the file at `path`, by line.
    pub(crate) fn in_file(&self, path: &Path) -> impl Iterator<Item = (BookmarkId, &Bookmark)> {
        self.files.get(path).into_iter().flatten().filter_map(|id| Some((*id, self.entries.get(id)?)))
    }

    /// Returns the bookmark on `line` of the file at `path`.
    pub(crate) fn on_line(&self, path: &Path, line: u32) -> Option<BookmarkId> {
        let in_file = self.files.get(path)?;
        let id = in_file.get(self.count_above(in_file, line))?;
        self.entries.get(id).filter(|bookmark| bookmark.place.line == line).map(|_| *id)
    }

    /// Returns how many of the bookmarks `in_file`, which are those of a file, stand above `line`.
    fn count_above(&self, in_file: &[BookmarkId], line: u32) -> usize {
        in_file.partition_point(|id| self.entries.get(id).is_some_and(|bookmark| bookmark.place.line < line))
    }

    /// Returns the paths of the files with bookmarks.
    pub(crate) fn files(&self) -> impl Iterator<Item = &Path> {
        self.files.paths()
    }

    /// Returns the folders, in their order.
    pub(crate) fn folders(&self) -> &[BookmarkFolder] {
        &self.folders
    }

    /// Returns the folder `id`.
    pub(crate) fn folder(&self, id: FolderId) -> Option<&BookmarkFolder> {
        self.folders.iter().find(|folder| folder.id == id)
    }

    /// Returns the folder that is called `name`, whatever its capitals.
    pub(crate) fn folder_called(&self, name: &str) -> Option<&BookmarkFolder> {
        let wanted = name.trim().to_lowercase();
        self.folders.iter().find(|folder| folder.name.to_lowercase() == wanted)
    }

    /// Returns the bookmarks in the order of the window: those in no folder, and then those of each folder.
    pub(crate) fn in_order(&self) -> Vec<(BookmarkId, &Bookmark)> {
        let ranks: HashMap<Option<FolderId>, usize> = self.folders.iter().map(|folder| Some(folder.id)).zip(1..).collect();
        let mut ordered: Vec<(BookmarkId, &Bookmark)> = self.order.iter().filter_map(|id| Some((*id, self.entries.get(id)?))).collect();
        // The order within a folder stays as it is.
        ordered.sort_by_key(|(_, bookmark)| ranks.get(&bookmark.folder).copied().unwrap_or_default());
        ordered
    }

    /// Adds `bookmark` behind the others of its folder, or returns `None` when its line has one, or when there is no room for more.
    pub(crate) fn add(&mut self, mut bookmark: Bookmark) -> Option<BookmarkId> {
        if self.entries.len() >= MOST_BOOKMARKS || self.on_line(&bookmark.path, bookmark.place.line).is_some() {
            return None;
        }
        let id = BookmarkId::new(self.next_number());
        // Every way to write the path of a file means the same file, so all its bookmarks have the first one.
        let known = self.in_file(&bookmark.path).next().map(|(_, other)| Arc::clone(&other.path));
        if let Some(known) = known {
            bookmark.path = known;
        }
        let line = bookmark.place.line;
        let position = self.files.get(&bookmark.path).map_or(0, |in_file| self.count_above(in_file, line));
        if let Some(in_file) = self.files.get_mut(&bookmark.path) {
            in_file.insert(position.min(in_file.len()), id);
        } else {
            self.files.insert(&bookmark.path, vec![id]);
        }
        self.order.push(id);
        self.entries.insert(id, bookmark);
        Some(id)
    }

    /// Removes the bookmarks `ids`, and returns whether one was there.
    pub(crate) fn remove(&mut self, ids: &HashSet<BookmarkId>) -> bool {
        let count = self.entries.len();
        let gone: Vec<Bookmark> = ids.iter().filter_map(|id| self.entries.remove(id)).collect();
        let files: HashSet<Arc<Path>> = gone.into_iter().map(|bookmark| bookmark.path).collect();
        for path in files {
            self.forget_in_file(&path, ids);
        }
        self.order.retain(|id| !ids.contains(id));
        self.entries.len() != count
    }

    /// Takes the bookmarks `ids` out of those of the file at `path`.
    fn forget_in_file(&mut self, path: &Path, ids: &HashSet<BookmarkId>) {
        let is_empty = self.files.get_mut(path).is_some_and(|in_file| {
            in_file.retain(|id| !ids.contains(id));
            in_file.is_empty()
        });
        if is_empty {
            self.files.remove(path);
        }
    }

    /// Lets `change` change each of the bookmarks `ids`, and returns whether one is another one then. It leaves the path, the place and the folder alone.
    pub(crate) fn change_each(&mut self, ids: &[BookmarkId], change: impl Fn(&mut Bookmark)) -> bool {
        let mut has_changed = false;
        for id in ids {
            if let Some(bookmark) = self.entries.get_mut(id) {
                let before = bookmark.clone();
                change(bookmark);
                has_changed |= *bookmark != before;
            }
        }
        has_changed
    }

    /// Returns what a new bookmark is called: one more than the highest number among those that `is_known` says yes to (BOOKMARK-002).
    pub(crate) fn new_name(&self, is_known: impl Fn(&Bookmark) -> bool) -> Arc<str> {
        let names = self.entries.values().filter(|bookmark| is_known(bookmark)).map(|bookmark| &*bookmark.name);
        numbered_name(NEW_BOOKMARK, names).into()
    }

    /// Adds a folder called `name`, or one that is called by its number without a name, behind the others.
    ///
    /// # Errors
    ///
    /// Returns that the name cannot be used or is taken, or that there is no room.
    pub(crate) fn add_folder(&mut self, name: Option<&str>) -> Result<FolderId, String> {
        let written = match name {
            Some(given) => self.check_folder_name(given, None)?.to_owned(),
            None => numbered_name(NEW_FOLDER, self.folders.iter().map(|folder| &*folder.name)),
        };
        if self.folders.len() >= MOST_BOOKMARK_FOLDERS {
            return Err(format!("There can be no more than {MOST_BOOKMARK_FOLDERS} folders for bookmarks."));
        }
        let id = FolderId::new(self.next_number());
        self.folders.push(BookmarkFolder { id, name: written.into() });
        Ok(id)
    }

    /// Calls the folder `id` `name`.
    ///
    /// # Errors
    ///
    /// Returns that the name cannot be used or is taken.
    pub(crate) fn rename_folder(&mut self, id: FolderId, name: &str) -> Result<(), String> {
        let written: Arc<str> = self.check_folder_name(name, Some(id))?.into();
        if let Some(folder) = self.folders.iter_mut().find(|folder| folder.id == id) {
            folder.name = written;
        }
        Ok(())
    }

    /// Returns `name` as a folder can be called, which is the folder `own` if there is one.
    ///
    /// # Errors
    ///
    /// Returns that it cannot be used, or that another folder is called so.
    fn check_folder_name<'name>(&self, name: &'name str, own: Option<FolderId>) -> Result<&'name str, String> {
        let written = group_name(name).ok_or(UNUSABLE_NAME)?;
        if self.folder_called(written).is_some_and(|folder| Some(folder.id) != own) {
            return Err("There is a folder with this name already.".to_owned());
        }
        Ok(written)
    }

    /// Removes the folder `id`. The bookmarks in it are in none then, behind the others (BOOKMARK-044).
    pub(crate) fn remove_folder(&mut self, id: FolderId) {
        self.folders.retain(|folder| folder.id != id);
        let members: HashSet<BookmarkId> = self.all().filter(|(_, bookmark)| bookmark.folder == Some(id)).map(|(member, _)| member).collect();
        for member in &members {
            if let Some(bookmark) = self.entries.get_mut(member) {
                bookmark.folder = None;
            }
        }
        let (mut others, freed): (Vec<BookmarkId>, Vec<BookmarkId>) = self.order.iter().partition(|other| !members.contains(other));
        others.extend(freed);
        self.order = others;
    }

    /// Puts the bookmarks `ids` into `folder`, or into none, in their own order: behind the bookmark `after` there, or before all others without one
    /// (BOOKMARK-045).
    pub(crate) fn place(&mut self, ids: &HashSet<BookmarkId>, folder: Option<FolderId>, after: Option<BookmarkId>) {
        let moved: Vec<BookmarkId> = self.in_order().into_iter().map(|(id, _)| id).filter(|id| ids.contains(id)).collect();
        for id in &moved {
            if let Some(bookmark) = self.entries.get_mut(id) {
                bookmark.folder = folder;
            }
        }
        // One of the moved ones can be the one that they are put behind: then it is the next one above that stays.
        let end = after.and_then(|wanted| self.order.iter().position(|id| *id == wanted)).map_or(0, |position| position.saturating_add(1));
        let kept_before = self.order.iter().take(end).filter(|id| !ids.contains(id)).count();
        let mut order: Vec<BookmarkId> = self.order.iter().copied().filter(|id| !ids.contains(id)).collect();
        order.splice(kept_before..kept_before, moved);
        self.order = order;
    }

    /// Puts the folder `id` before the folder `before`, or behind all others without one.
    pub(crate) fn place_folder(&mut self, id: FolderId, before: Option<FolderId>) {
        if before == Some(id) {
            return;
        }
        let Some(position) = self.folders.iter().position(|folder| folder.id == id) else { return };
        let folder = self.folders.remove(position);
        let target = before.and_then(|other| self.folders.iter().position(|folder| folder.id == other)).unwrap_or(self.folders.len());
        self.folders.insert(target, folder);
    }

    /// Moves the bookmarks in the file at `path` as `edits` do, one after the other (BOOKMARK-011). Two that come together on a line become one, the upper one.
    /// This looks at the bookmarks of that file alone.
    pub(crate) fn follow_edits(&mut self, path: &Path, edits: &[DocumentEdit]) -> BookmarkMovement {
        let Some(in_file) = self.files.get(path) else { return BookmarkMovement::Nothing };
        let ids = in_file.clone();
        let (mut gone, mut has_moved, mut last_line) = (HashSet::new(), false, None);
        for id in ids {
            let Some(bookmark) = self.entries.get_mut(&id) else { continue };
            let place = edits.iter().try_fold(bookmark.place, |place, edit| place_after(place, edit));
            match place.filter(|new| last_line.is_none_or(|last| new.line > last)) {
                Some(new) => {
                    has_moved |= new.line != bookmark.place.line;
                    last_line = Some(new.line);
                    bookmark.place = new;
                }
                None => {
                    gone.insert(id);
                }
            }
        }
        if !gone.is_empty() {
            self.remove(&gone);
            has_moved = true;
        }
        if has_moved { BookmarkMovement::Moved } else { BookmarkMovement::Nothing }
    }

    /// Takes that the file or folder at `old` is called `new` now, and returns whether one of the files has bookmarks. Those of a file that was replaced go.
    pub(crate) fn rename(&mut self, old: &Path, new: &Path) -> bool {
        let moved: Vec<(PathBuf, PathBuf)> = self.files.paths().filter_map(|path| Some((path.to_path_buf(), renamed(path, old, new)?))).collect();
        for (from, to) in &moved {
            let Some(ids) = self.files.remove(from) else { continue };
            if let Some(replaced) = self.files.get(to).cloned() {
                self.remove(&replaced.into_iter().collect());
            }
            let path: Arc<Path> = to.as_path().into();
            for id in &ids {
                if let Some(bookmark) = self.entries.get_mut(id) {
                    bookmark.path = Arc::clone(&path);
                }
            }
            self.files.insert(to, ids);
        }
        !moved.is_empty()
    }

    /// Returns them as the solution keeps them.
    pub(crate) fn to_remembered(&self) -> RememberedBookmarks {
        let name_of = |id: FolderId| self.folder(id).map(|folder| folder.name.to_string());
        let kept = |(_, bookmark): (BookmarkId, &Bookmark)| RememberedBookmark {
            path: bookmark.path.to_path_buf(),
            place: bookmark.place,
            name: bookmark.name.to_string(),
            is_enabled: bookmark.is_enabled,
            folder: bookmark.folder.and_then(name_of),
        };
        RememberedBookmarks {
            folders: self.folders.iter().map(|folder| folder.name.to_string()).collect(),
            bookmarks: self.in_order().into_iter().map(kept).collect(),
        }
    }

    /// Adds what a solution `kept`, before what is here already. A line that has a bookmark keeps it.
    pub(crate) fn add_remembered(&mut self, kept: RememberedBookmarks) {
        let count_before = self.folders.len();
        for name in &kept.folders {
            if self.folder_called(name).is_none()
                && let Err(error) = self.add_folder(Some(name))
            {
                tracing::debug!(%error, "a folder for bookmarks that the solution kept is left out");
            }
        }
        self.folders.rotate_left(count_before);
        let folders: HashMap<String, FolderId> = self.folders.iter().map(|folder| (folder.name.to_lowercase(), folder.id)).collect();
        let order_before = self.order.len();
        for bookmark in kept.bookmarks {
            self.add(Bookmark {
                path: bookmark.path.into(),
                place: bookmark.place,
                name: bookmark.name.into(),
                is_enabled: bookmark.is_enabled,
                folder: bookmark.folder.and_then(|name| folders.get(&name.to_lowercase()).copied()),
            });
        }
        self.order.rotate_left(order_before);
    }

    /// Takes everything away, and lets no later bookmark or folder have the number of an earlier one.
    pub(crate) fn clear(&mut self) {
        *self = Self { last_number: self.last_number, ..Self::default() };
    }

    /// Returns the number of the next bookmark or folder.
    const fn next_number(&mut self) -> u64 {
        self.last_number = self.last_number.saturating_add(1);
        self.last_number
    }
}

/// Returns where a bookmark at `place` is after `edit`, or `None` when it is gone with its line (BOOKMARK-011).
fn place_after(place: SourcePosition, edit: &DocumentEdit) -> Option<SourcePosition> {
    let line_start = SourcePosition { line: place.line, column: Some(1) };
    let next_line = SourcePosition { line: place.line.saturating_add(1), column: Some(1) };
    let Some(changed) = edit.place_deleting(line_start) else { return Some(edit.map(place)) };
    let replaced = &changed.replaced;
    let is_whole_line = at_column(replaced.end) >= at_column(next_line);
    let new_line_count = changed.new.end.line.saturating_sub(changed.new.start.line);
    let is_empty = at_column(changed.new.start) == at_column(changed.new.end);
    // The line can be the last one: then it goes with the line break before it.
    let is_with_break_before = at_column(replaced.start) < at_column(line_start) && at_column(place) < at_column(replaced.end);
    if is_empty && (is_whole_line || is_with_break_before) {
        return None;
    }
    if !is_whole_line {
        return Some(edit.map(place));
    }
    let first = edit.map(replaced.start).line;
    Some(SourcePosition { line: first.saturating_add(place.line.saturating_sub(replaced.start.line).min(new_line_count)), ..place })
}

/// Returns the line and the column of `position`, by which places are compared.
fn at_column(position: SourcePosition) -> (u32, u32) {
    (position.line, position.column.unwrap_or(1))
}

/// Returns `word` with one more than the highest number that one of `names` has behind it.
fn numbered_name<'name>(word: &str, names: impl Iterator<Item = &'name str>) -> String {
    let number_of = |name: &str| name.strip_prefix(word)?.strip_prefix(' ')?.parse::<u32>().ok();
    let highest = names.filter_map(number_of).max().unwrap_or_default();
    format!("{word} {}", highest.saturating_add(1))
}

/// Returns the path that `path` has once `old` is called `new`, or `None` when it is neither that nor inside.
fn renamed(path: &Path, old: &Path, new: &Path) -> Option<PathBuf> {
    let mut parts = path.components();
    let above: PathBuf = parts.by_ref().take(old.components().count()).collect();
    if !is_same_path(&above, old) {
        return None;
    }
    let rest = parts.as_path();
    Some(if rest.as_os_str().is_empty() { new.to_path_buf() } else { new.join(rest) })
}

#[cfg(test)]
#[path = "../tests/unit/bookmark_list.rs"]
mod tests;
