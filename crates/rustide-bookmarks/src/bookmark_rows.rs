//! The [`BookmarkRows`] type: the rows of the Bookmarks window (BOOKMARK-042).

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use rustide_user_interface::{CheckState, ListRows};

use crate::{
    bookmark::{Bookmark, BookmarkFolder, BookmarkId, FolderId},
    bookmark_column::BookmarkColumn,
};

/// What tells a row apart from every other.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum BookmarkRowKey {
    /// The row of a bookmark.
    Bookmark(BookmarkId),
    /// The row of a folder.
    Folder(FolderId),
}

/// What a row stands for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum BookmarkRow {
    /// A bookmark.
    Bookmark {
        /// What names it.
        id: BookmarkId,
        /// The bookmark.
        bookmark: Bookmark,
    },
    /// A folder.
    Folder {
        /// The folder.
        folder: BookmarkFolder,
        /// Whether all of its bookmarks are on, or some, or none.
        check: CheckState,
        /// Whether its bookmarks are shown.
        is_open: bool,
    },
}

/// The rows with their places.
#[derive(Debug, Default)]
struct PlacedRows {
    /// The rows, top down.
    rows: Vec<BookmarkRow>,
    /// Where each row is.
    positions: HashMap<BookmarkRowKey, usize>,
}

/// The rows that are shown at one moment.
#[derive(Debug, Clone, Default)]
pub(crate) struct BookmarkRows(Arc<PlacedRows>);

impl BookmarkRow {
    /// Returns what tells the row apart from every other.
    pub(crate) const fn key(&self) -> BookmarkRowKey {
        match self {
            Self::Bookmark { id, .. } => BookmarkRowKey::Bookmark(*id),
            Self::Folder { folder, .. } => BookmarkRowKey::Folder(folder.id),
        }
    }

    /// Returns what the row says in `column`.
    pub(crate) fn text(&self, column: BookmarkColumn) -> String {
        match (self, column) {
            (Self::Bookmark { bookmark, .. }, BookmarkColumn::Name) => bookmark.name.to_string(),
            (Self::Bookmark { bookmark, .. }, BookmarkColumn::File) => bookmark.path.to_string_lossy().into_owned(),
            (Self::Bookmark { bookmark, .. }, BookmarkColumn::Line) => bookmark.place.line.to_string(),
            (Self::Folder { folder, .. }, BookmarkColumn::Name) => folder.name.to_string(),
            (Self::Folder { .. }, BookmarkColumn::File | BookmarkColumn::Line) => String::new(),
        }
    }

    /// Returns whether all of what the row stands for is on, or some, or none.
    pub(crate) const fn check(&self) -> CheckState {
        match self {
            Self::Bookmark { bookmark, .. } if bookmark.is_enabled => CheckState::Checked,
            Self::Bookmark { .. } => CheckState::Unchecked,
            Self::Folder { check, .. } => *check,
        }
    }

    /// Returns what the check box of the row says: that of a folder is checked while a bookmark in it is on (BOOKMARK-042).
    pub(crate) const fn shown_check(&self) -> CheckState {
        match self.check() {
            CheckState::Checked | CheckState::Mixed => CheckState::Checked,
            CheckState::Unchecked => CheckState::Unchecked,
        }
    }

    /// Returns how far the row is indented: a bookmark in a folder stands below that.
    pub(crate) const fn level(&self) -> usize {
        match self {
            Self::Bookmark { bookmark, .. } if bookmark.folder.is_some() => 1,
            Self::Bookmark { .. } | Self::Folder { .. } => 0,
        }
    }
}

impl BookmarkRows {
    /// Returns the rows of `bookmarks`, which stand in the order of the window, and of `folders`, of which those in `closed` are closed.
    pub(crate) fn of(bookmarks: Vec<(BookmarkId, &Bookmark)>, folders: &[&BookmarkFolder], closed: &HashSet<FolderId>) -> Self {
        let mut members: HashMap<Option<FolderId>, Vec<BookmarkRow>> = HashMap::new();
        for (id, bookmark) in bookmarks {
            members.entry(bookmark.folder).or_default().push(BookmarkRow::Bookmark { id, bookmark: bookmark.clone() });
        }
        let mut rows = members.remove(&None).unwrap_or_default();
        for folder in folders {
            let inside = members.remove(&Some(folder.id)).unwrap_or_default();
            let enabled = inside.iter().filter(|row| row.check() == CheckState::Checked).count();
            let is_open = !closed.contains(&folder.id);
            rows.push(BookmarkRow::Folder { folder: (*folder).clone(), check: CheckState::of(enabled, inside.len()), is_open });
            if is_open {
                rows.extend(inside);
            }
        }
        let positions = rows.iter().enumerate().map(|(position, row)| (row.key(), position)).collect();
        Self(Arc::new(PlacedRows { rows, positions }))
    }

    /// Returns the row at `position`.
    pub(crate) fn row(&self, position: usize) -> Option<&BookmarkRow> {
        self.0.rows.get(position)
    }

    /// Returns the row `key`, when it is shown.
    pub(crate) fn row_of(&self, key: BookmarkRowKey) -> Option<&BookmarkRow> {
        self.row(self.position(key)?)
    }

    /// Returns whether these are the very rows that `other` has, and not only equal ones.
    pub(crate) fn is_same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl ListRows for BookmarkRows {
    type Key = BookmarkRowKey;

    fn row_count(&self) -> usize {
        self.0.rows.len()
    }

    fn key_at(&self, position: usize) -> Option<BookmarkRowKey> {
        self.0.rows.get(position).map(BookmarkRow::key)
    }

    fn position(&self, key: BookmarkRowKey) -> Option<usize> {
        self.0.positions.get(&key).copied()
    }

    fn can_be_moved(&self, _key: BookmarkRowKey) -> bool {
        true
    }
}
