//! Marking the lines with bookmarks in the open documents: the icon in the indicator margin and the mark in the scroll bar (BOOKMARK-010).

use std::{
    collections::HashMap,
    ops::Range,
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::{App, AppContext as _, Context, Entity, EntityId, Global, Subscription};
use rustide_editor::TextMarks;
use rustide_platform::is_same_path;
use rustide_text::{ByteOffset, LineIndex, TextSnapshot};
use rustide_user_interface::{DocumentEntry, DocumentWell, TextMarkKind, TextSurfaceHandle};

use crate::{
    bookmark::Bookmark,
    bookmark_service::{BookmarkService, ChangedBookmarks},
};

/// A bookmark that is on. It lies over the icon of a breakpoint.
static ENABLED: TextMarkKind = TextMarkKind {
    id: "editor.bookmark",
    order: 12,
    fill: |colors| colors.breakpoint_no_fill,
    border: None,
    scroll_bar: None,
    text: None,
    margin_icon: Some("bookmark"),
    line_bar: None,
};

/// A bookmark that is off.
static DISABLED: TextMarkKind = TextMarkKind {
    id: "editor.bookmark-disabled",
    order: 12,
    fill: |colors| colors.breakpoint_no_fill,
    border: None,
    scroll_bar: None,
    text: None,
    margin_icon: Some("bookmark-disabled"),
    line_bar: None,
};

/// The place of any bookmark in the scroll bar, where it lies under the mark of a breakpoint, unlike its icon.
static IN_SCROLL_BAR: TextMarkKind = TextMarkKind {
    id: "editor.bookmark-in-scroll-bar",
    order: 9,
    fill: |colors| colors.breakpoint_no_fill,
    border: None,
    scroll_bar: Some(|colors| colors.bookmark_scroll_bar),
    text: None,
    margin_icon: None,
    line_bar: None,
};

/// The marks of the application, which live as long as it does.
struct MarksInUse {
    /// What makes the marks.
    _marks: Entity<BookmarkMarks>,
}

impl Global for MarksInUse {}

/// Marks the bookmarks in the open documents.
struct BookmarkMarks {
    /// The bookmarks.
    service: Entity<BookmarkService>,
    /// The open documents.
    documents: Entity<DocumentWell>,
    /// The path and the text of each document that shows one, by its view.
    texts: HashMap<EntityId, (PathBuf, TextSurfaceHandle)>,
    /// The subscriptions to the bookmarks and the documents.
    _subscriptions: [Subscription; 2],
}

impl BookmarkMarks {
    /// Creates what marks the bookmarks of `service` in `documents`.
    fn new(service: &Entity<BookmarkService>, documents: &Entity<DocumentWell>, context: &mut Context<'_, Self>) -> Self {
        let subscriptions = [
            context.subscribe(service, |this, _, changed, subscriber_context| match changed {
                ChangedBookmarks::InFile(path) => this.mark_where(|shown| shown == path || is_same_path(shown, path), subscriber_context),
                ChangedBookmarks::All => this.mark_where(|_| true, subscriber_context),
            }),
            context.observe(documents, |this, _, observer_context| this.follow_documents(observer_context)),
        ];
        Self { service: service.clone(), documents: documents.clone(), texts: HashMap::new(), _subscriptions: subscriptions }
    }

    /// Takes in documents that were opened, or have loaded, and forgets those that were closed. This runs with every change of an open document, so there it
    /// only looks each one up.
    fn follow_documents(&mut self, context: &mut Context<'_, Self>) {
        let documents = self.documents.read(context);
        let second_views = documents.second_views(context);
        let entries: Vec<&DocumentEntry> = documents.documents().into_iter().chain(&second_views).collect();
        self.texts.retain(|view, (path, _)| entries.iter().any(|entry| entry.view().entity_id() == *view && entry.path() == path));
        let mut opened = Vec::new();
        for entry in entries {
            let view = entry.view().entity_id();
            if self.texts.contains_key(&view) || entry.is_loading(context) {
                continue;
            }
            if let Ok(Some(surface)) = entry.text_surface(context) {
                opened.push((view, entry.path().to_path_buf(), surface));
            }
        }
        for (view, path, surface) in opened {
            self.mark(&path, &surface, context);
            self.texts.insert(view, (path, surface));
        }
    }

    /// Makes the marks of the documents again whose path `is_wanted` says yes to. This runs with every edit that moves a bookmark.
    fn mark_where(&self, is_wanted: impl Fn(&Path) -> bool, context: &mut Context<'_, Self>) {
        for (path, surface) in self.texts.values().filter(|(path, _)| is_wanted(path)) {
            self.mark(path, surface, context);
        }
    }

    /// Makes the marks of `surface`, which shows the file at `path`, again.
    fn mark(&self, path: &Path, surface: &TextSurfaceHandle, context: &mut Context<'_, Self>) {
        let Some(text) = surface.text_snapshot(context) else { return };
        let service = self.service.read(context);
        let ranges_of = |is_wanted: fn(&Bookmark) -> bool| -> Vec<Range<ByteOffset>> {
            let wanted = service.list().in_file(path).filter(|(_, bookmark)| is_wanted(bookmark));
            wanted.filter_map(|(_, bookmark)| range_of_line(bookmark.place.line, &text)).collect()
        };
        let places = [
            (&ENABLED, ranges_of(|bookmark| bookmark.is_enabled)),
            (&DISABLED, ranges_of(|bookmark| !bookmark.is_enabled)),
            (&IN_SCROLL_BAR, ranges_of(|_| true)),
        ];
        for (kind, ranges) in places {
            if ranges.is_empty() {
                surface.set_marks(kind, None, context);
                continue;
            }
            match TextMarks::new(Arc::from(ranges), text.version()) {
                Ok(marks) => surface.set_marks(kind, Some(marks), context),
                Err(error) => tracing::warn!(%error, "bookmarks cannot be marked"),
            }
        }
    }
}

/// Returns where `line`, counted from one, is in `text`, without its line break, or `None` when there is no such line.
fn range_of_line(line: u32, text: &TextSnapshot) -> Option<Range<ByteOffset>> {
    let index = LineIndex::new(usize::try_from(line).ok()?.checked_sub(1)?);
    Some(text.line_start(index)?..text.line_end(index)?)
}

/// Marks the bookmarks of `service` in `documents` from now on.
pub(crate) fn register_bookmark_marks(app: &mut App, service: &Entity<BookmarkService>, documents: &Entity<DocumentWell>) {
    let marks = app.new(|context| BookmarkMarks::new(service, documents, context));
    app.set_global(MarksInUse { _marks: marks });
}
