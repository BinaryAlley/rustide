//! The [`BookmarksView`] type.

use std::{cell::RefCell, collections::HashSet, mem};

use gpui::{App, AppContext as _, Context, Entity, FocusHandle, Focusable as _, Subscription};
use rustide_user_interface::{
    ClosedGroups, CommandDispatcher, FileAccess, ListSelection, SelectionChange, TextField, TextFieldEvent, dialog_text_field_style, drop_in_background,
};

use crate::{
    bookmark::{Bookmark, BookmarkFolder, BookmarkId, FolderId},
    bookmark_rows::{BookmarkRow, BookmarkRowKey, BookmarkRows},
    bookmark_service::BookmarkService,
    row_argument::RowArgument,
    window_commands::{CANCEL_RENAME, NAME, RENAME},
};

/// What a command says about a row that is not there, or that the agent who runs it is not given (BOOKMARK-061).
const NO_SUCH_ROW: &str = "The Bookmarks window does not show that row now.";

/// What a command for the selected rows says when it finds none.
pub(crate) const NOTHING_SELECTED: &str = "Nothing is selected in the Bookmarks window.";

/// What the Bookmarks window shows of the bookmarks and what is selected there. It works without a window, and the commands act on it.
///
/// Everything that it tells or gives is for whoever is behind what happens now: an agent is given only the bookmarks that it may use, and only the folders that
/// hold such a one or none at all (BOOKMARK-061).
#[derive(Debug)]
pub(crate) struct BookmarksView {
    /// The bookmarks.
    service: Entity<BookmarkService>,
    /// The rows as the user sees them, from when somebody asks for them until something changes.
    rows: RefCell<Option<BookmarkRows>>,
    /// The folders that are closed.
    closed: HashSet<FolderId>,
    /// The folders that are closed again once the bookmarks were read that the solution kept (SOLSTATE-043).
    awaited_closed: Option<ClosedGroups>,
    /// The selected rows.
    selection: ListSelection<BookmarkRows>,
    /// The open text box with a name.
    renaming: Option<NameBox>,
    /// The subscription to the bookmarks.
    _subscription: Subscription,
}

/// The text box in place of the name of a row, which only the user types into (BOOKMARK-044).
#[derive(Debug)]
struct NameBox {
    /// The row.
    key: BookmarkRowKey,
    /// The text.
    field: Entity<TextField>,
    /// Whether it was just opened and gets the focus with the next drawing.
    wants_focus: bool,
    /// The subscription to its keys.
    _subscription: Subscription,
}

impl BookmarksView {
    /// Creates the view of the bookmarks of `service`.
    pub(crate) fn new(service: &Entity<BookmarkService>, context: &mut Context<'_, Self>) -> Self {
        let subscription = context.observe(service, |this, _, observer_context| this.change(observer_context));
        Self {
            service: service.clone(),
            rows: RefCell::default(),
            closed: HashSet::new(),
            awaited_closed: None,
            selection: ListSelection::default(),
            renaming: None,
            _subscription: subscription,
        }
    }

    /// Returns the bookmarks.
    pub(crate) const fn service(&self) -> &Entity<BookmarkService> {
        &self.service
    }

    /// Returns which rows are selected.
    pub(crate) const fn selection(&self) -> &ListSelection<BookmarkRows> {
        &self.selection
    }

    /// Returns the bookmarks that are given, in the order of the window.
    pub(crate) fn given<'app>(&self, app: &'app App) -> Vec<(BookmarkId, &'app Bookmark)> {
        let (service, access) = (self.service.read(app), FileAccess::now(app));
        service.list().in_order().into_iter().filter(|(_, bookmark)| service.may_use(bookmark, &access)).collect()
    }

    /// Returns the folders that are given, in their order.
    pub(crate) fn folders<'app>(&self, app: &'app App) -> Vec<&'app BookmarkFolder> {
        let (service, access) = (self.service.read(app), FileAccess::now(app));
        let folders = service.list().folders().iter();
        if access.is_unrestricted() {
            return folders.collect();
        }
        let (mut used, mut given) = (HashSet::new(), HashSet::new());
        for (_, bookmark) in service.list().all() {
            if let Some(folder) = bookmark.folder {
                used.insert(folder);
                if service.may_use(bookmark, &access) {
                    given.insert(folder);
                }
            }
        }
        folders.filter(|folder| given.contains(&folder.id) || !used.contains(&folder.id)).collect()
    }

    /// Returns the rows. Those of the user are kept until something changes; for an agent this looks at every bookmark.
    pub(crate) fn rows(&self, app: &App) -> BookmarkRows {
        if !FileAccess::now(app).is_unrestricted() {
            return self.new_rows(app);
        }
        self.rows.borrow_mut().get_or_insert_with(|| self.new_rows(app)).clone()
    }

    /// Returns the rows as they are now.
    fn new_rows(&self, app: &App) -> BookmarkRows {
        BookmarkRows::of(self.given(app), &self.folders(app), &self.closed)
    }

    /// Returns the selected rows that are there and are given, top down.
    pub(crate) fn selected(&self, app: &App) -> Vec<BookmarkRow> {
        if self.selection.count() == 0 {
            return Vec::new();
        }
        let rows = self.rows(app);
        self.selection.positions(&rows).into_iter().filter_map(|position| rows.row(position).cloned()).collect()
    }

    /// Returns the bookmarks that are meant by `rows`: those themselves, and those in the folders.
    pub(crate) fn bookmarks_of(&self, rows: &[BookmarkRow], app: &App) -> Vec<BookmarkId> {
        let keys: HashSet<BookmarkRowKey> = rows.iter().map(BookmarkRow::key).collect();
        let is_meant = |id: BookmarkId, bookmark: &Bookmark| {
            keys.contains(&BookmarkRowKey::Bookmark(id)) || bookmark.folder.is_some_and(|folder| keys.contains(&BookmarkRowKey::Folder(folder)))
        };
        self.given(app).into_iter().filter(|(id, bookmark)| is_meant(*id, bookmark)).map(|(id, _)| id).collect()
    }

    /// Returns the row that was selected last, when it still is.
    pub(crate) fn current(&self, app: &App) -> Option<BookmarkRow> {
        let rows = self.rows(app);
        rows.row_of(self.selection.current_selected(&rows)?).cloned()
    }

    /// Selects the row `key` as `change` says.
    ///
    /// # Errors
    ///
    /// Returns that there is no such row.
    pub(crate) fn select(&mut self, key: BookmarkRowKey, change: SelectionChange, context: &mut Context<'_, Self>) -> Result<(), String> {
        let rows = self.rows(context);
        if rows.row_of(key).is_none() {
            return Err(NO_SUCH_ROW.to_owned());
        }
        let replaced = self.selection.select(&rows, key, change);
        drop_in_background((rows, replaced), context);
        context.notify();
        Ok(())
    }

    /// Selects every row.
    pub(crate) fn select_all(&mut self, context: &mut Context<'_, Self>) {
        let rows = self.rows(context);
        let replaced = self.selection.select_all(&rows);
        drop_in_background((rows, replaced), context);
        context.notify();
    }

    /// Closes the folder `id` if it is open, and opens it if it is closed. When rows go, nothing stays selected but the row of the folder, so that no command
    /// acts on what cannot be seen.
    pub(crate) fn toggle_folder(&mut self, id: FolderId, context: &mut Context<'_, Self>) {
        if self.closed.remove(&id) {
            self.change(context);
            return;
        }
        self.closed.insert(id);
        let key = BookmarkRowKey::Folder(id);
        let was_selected = self.selection.contains(key);
        drop_in_background(self.selection.clear(), context);
        self.change(context);
        if was_selected && let Err(error) = self.select(key, SelectionChange::Only, context) {
            tracing::debug!(%error, "a folder for bookmarks was closed");
        }
    }

    /// Returns the names of the closed folders, or of those that are still to be closed again (SOLSTATE-043).
    pub(crate) fn closed_groups(&self, app: &App) -> ClosedGroups {
        if let Some(awaited) = &self.awaited_closed {
            return awaited.clone();
        }
        let folders = self.service.read(app).list().folders().iter();
        ClosedGroups { names: folders.filter(|folder| self.closed.contains(&folder.id)).map(|folder| folder.name.to_string()).collect() }
    }

    /// Closes the folders that `closed` names and opens all others, once the bookmarks were read that the solution kept (SOLSTATE-043).
    pub(crate) fn put_back(&mut self, closed: ClosedGroups, context: &mut Context<'_, Self>) {
        self.awaited_closed = Some(closed);
        self.change(context);
    }

    /// Closes the folders that wait for that, when the bookmarks were read.
    fn close_awaited(&mut self, app: &App) {
        let service = self.service.read(app);
        if service.is_reading() {
            return;
        }
        if let Some(awaited) = self.awaited_closed.take() {
            let folders = service.list().folders().iter();
            self.closed = folders.filter(|folder| awaited.names.contains(&*folder.name)).map(|folder| folder.id).collect();
        }
    }

    /// Returns which of `rows` can be deleted: all bookmarks, and the folders without a bookmark that is not given (BOOKMARK-061).
    pub(crate) fn deletable(&self, rows: Vec<BookmarkRow>, app: &App) -> Vec<BookmarkRow> {
        let (service, access) = (self.service.read(app), FileAccess::now(app));
        let mut deletable = rows;
        if !access.is_unrestricted() {
            let hidden = service.list().all().filter(|(_, bookmark)| !service.may_use(bookmark, &access));
            let kept: HashSet<FolderId> = hidden.filter_map(|(_, bookmark)| bookmark.folder).collect();
            deletable.retain(|row| match row {
                BookmarkRow::Bookmark { .. } => true,
                BookmarkRow::Folder { folder, .. } => !kept.contains(&folder.id),
            });
        }
        deletable
    }

    /// Deletes the bookmarks and the folders of `rows` that are still there, the folders with what is in them (BOOKMARK-044).
    pub(crate) fn delete(&mut self, rows: Vec<BookmarkRow>, context: &mut Context<'_, Self>) {
        let (mut bookmarks, mut folders) = (HashSet::new(), HashSet::new());
        // Something can have been put into a folder since the question was asked.
        for row in self.deletable(rows, context) {
            match row {
                BookmarkRow::Bookmark { id, .. } => bookmarks.insert(id),
                BookmarkRow::Folder { folder, .. } => folders.insert(folder.id),
            };
        }
        drop_in_background(self.selection.clear(), context);
        self.service.update(context, |service, service_context| service.delete(&bookmarks, &folders, service_context));
    }

    /// Calls the row `key` `name`, and closes the text box.
    ///
    /// # Errors
    ///
    /// Returns why it cannot be called that. The old name stays then.
    pub(crate) fn rename(&mut self, key: BookmarkRowKey, name: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        if self.renaming.as_ref().is_some_and(|open| open.key == key) {
            self.renaming = None;
            context.notify();
        }
        self.service.update(context, |service, service_context| match key {
            BookmarkRowKey::Bookmark(id) => service.rename(id, name, service_context),
            BookmarkRowKey::Folder(id) => service.change_folders(|list| list.rename_folder(id, name), service_context),
        })
    }

    /// Opens a text box with the name of the row `key`, selected, in place of the one that is open.
    ///
    /// # Errors
    ///
    /// Returns that the window does not show the row.
    pub(crate) fn begin_renaming(&mut self, key: BookmarkRowKey, context: &mut Context<'_, Self>) -> Result<(), String> {
        // A folder that the same command has just made is not in the rows that were kept before it.
        drop_in_background(self.rows.take(), context);
        let rows = self.rows(context);
        let row = rows.row_of(key).ok_or(NO_SUCH_ROW)?;
        let name = match row {
            BookmarkRow::Bookmark { bookmark, .. } => bookmark.name.to_string(),
            BookmarkRow::Folder { folder, .. } => folder.name.to_string(),
        };
        let style = dialog_text_field_style(context);
        let field = context.new(|field_context| {
            let mut field = TextField::new(&name, style, field_context).keeping_focus().for_user_only();
            field.select_all(field_context);
            field
        });
        let subscription = context.subscribe(&field, |this, _, event: &TextFieldEvent, event_context| match event {
            TextFieldEvent::Submitted(_) => this.apply_renaming(event_context),
            TextFieldEvent::Cancelled => event_context.defer(|app| {
                let outcome = CommandDispatcher::run(CANCEL_RENAME, &rustide_commands::CommandArguments::default(), app);
                tracing::debug!(?outcome, "the text box of a bookmark");
            }),
            TextFieldEvent::Changed => {}
        });
        self.renaming = Some(NameBox { key, field, wants_focus: true, _subscription: subscription });
        self.select(key, SelectionChange::Only, context)
    }

    /// Runs the command that takes what stands in the open text box as the name, as Enter and leaving the box do.
    pub(crate) fn apply_renaming(&self, context: &mut Context<'_, Self>) {
        let Some(open) = &self.renaming else { return };
        let Some(row) = self.rows(context).row_of(open.key).cloned() else { return };
        let arguments = RowArgument::arguments_for(&row).with(NAME, open.field.read(context).text());
        context.defer(move |app| {
            let outcome = CommandDispatcher::run(RENAME, &arguments, app);
            tracing::debug!(?outcome, "the text box of a bookmark");
        });
    }

    /// Closes the open text box, and leaves the name as it is.
    ///
    /// # Errors
    ///
    /// Returns that none is open.
    pub(crate) fn cancel_renaming(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.renaming.take().ok_or("No name is being changed in the Bookmarks window.")?;
        context.notify();
        Ok(())
    }

    /// Returns the row with the open text box, and the box.
    pub(crate) fn name_box(&self) -> Option<(BookmarkRowKey, &Entity<TextField>)> {
        self.renaming.as_ref().map(|open| (open.key, &open.field))
    }

    /// Returns the focus of the text box that the user has just opened, once: the window gives it to the box then.
    pub(crate) fn take_wanted_focus(&mut self, app: &App) -> Option<FocusHandle> {
        let open = self.renaming.as_mut()?;
        mem::take(&mut open.wants_focus).then(|| open.field.focus_handle(app))
    }

    /// Lets go of the rows, because something has changed that they show. A text box whose row is gone goes too.
    fn change(&mut self, context: &mut Context<'_, Self>) {
        self.close_awaited(context);
        drop_in_background(self.rows.take(), context);
        let list = self.service.read(context).list();
        let is_there = |key: BookmarkRowKey| match key {
            BookmarkRowKey::Bookmark(id) => list.get(id).is_some(),
            BookmarkRowKey::Folder(id) => list.folder(id).is_some(),
        };
        if self.renaming.as_ref().is_some_and(|open| !is_there(open.key)) {
            self.renaming = None;
        }
        context.notify();
    }
}
