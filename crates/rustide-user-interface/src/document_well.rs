//! The [`DocumentWell`] type: the open documents, in tab order, and which one is active.

use std::{
    collections::HashSet,
    mem,
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::{App, Context, Entity, EntityId, EventEmitter, Pixels, Point, Subscription};
use rustide_platform::{is_same_path, plain_path};
use serde_json::{Value, json};

use crate::{
    DocumentEntry, DocumentError, DocumentFocus, DocumentVisibility, OpenedAs, ReadingTurns, SettingsRegistry, SolutionService, TabLayout,
    closed_tabs::{ClosedTab, ClosedTabs},
    document_tab::TabBounds,
    document_tab_menu::document_tab_menu,
    document_well_settings::{
        INSERT_NEW_TABS_TO_THE_RIGHT, MOUSE_WHEEL_TOGGLES_MULTIPLE_ROWS, OPEN_NEW_FILES_AS_PREVIEW, PINNED_TABS_HAVE_THEIR_OWN_ROW, TABS_IN_MULTIPLE_ROWS,
    },
    menu_rows_state,
    returning_document::ReturningDocument,
    tab_color::TabColor,
    tab_coloring::{ColorsByPath, TabColoring},
    text_field_in_use::TextFieldInUse,
    tool_window_in_use::ToolWindowInUse,
};

/// What the document well tells its view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocumentWellEvent {
    /// The document at this path became the active one and should take the focus.
    Activated(PathBuf),
    /// The document at this path was closed.
    Closed(PathBuf),
    /// The document at this path was closed with unsaved changes, which are gone now. [`Self::Closed`] follows.
    ChangesDiscarded(PathBuf),
    /// The files at these paths changed on the disk, whether they have a tab or not. The documents that have one follow by themselves
    /// ([`crate::follow_changed_files`]).
    ChangedOnDisk(Vec<PathBuf>),
    /// An open document is that of another file now (FILECMD-049).
    PathChanged {
        /// Its path before.
        from: PathBuf,
        /// Its path from now on.
        to: PathBuf,
    },
}

/// An open document.
#[derive(Debug)]
struct OpenDocument {
    /// The document.
    entry: DocumentEntry,
    /// Whether its tab is pinned: pinned tabs stay before the others.
    is_pinned: bool,
    /// Whether it is the preview, whose place the next one takes (DOCWELL-050). Its tab is the last one.
    is_preview: bool,
    /// Its tab's color, if it has one (DOCWELL-013). It is kept here because finding it can take a look at every project.
    color: Option<TabColor>,
    /// Which use of a document in this well the last one of this document was.
    last_use: u64,
    /// Keeps the well redrawn when the document changes.
    _subscription: Subscription,
}

/// The tab of an open document, as whoever draws it needs it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct OpenTab<'well> {
    /// The document.
    pub(crate) entry: &'well DocumentEntry,
    /// Whether the tab is pinned.
    pub(crate) is_pinned: bool,
    /// Whether the document is the preview (DOCWELL-023).
    pub(crate) is_preview: bool,
    /// The tab's color, if it has one.
    pub(crate) color: Option<TabColor>,
    /// Which use of a document in the well, as [`DocumentWell::uses`] counts them, the last one of this document was.
    pub(crate) last_use: u64,
}

/// The tabs as the tab strip last drew them.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct DrawnTabs {
    /// The rows, top to bottom, each with the paths of its tabs, left to right; empty while no strip is drawn.
    rows: Vec<Vec<PathBuf>>,
    /// The paths of the tabs that do not fit, in tab order.
    hidden: Vec<PathBuf>,
}

/// Where the hint that the mouse wheel switches the tab layout is in its life (DOCWELL-037).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum OverflowHint {
    /// The tabs have not overflowed one row yet.
    #[default]
    NotShown,
    /// The tabs overflowed, and the hint shows.
    Showing,
    /// The hint was shown and dismissed; it does not show again.
    Dismissed,
}

/// The open documents in tab order, and which one is active.
///
/// A file is open once at most. Every path given to the well can be another spelling of the document's ([`is_same_path`]), and means that document.
#[derive(Debug, Default)]
pub struct DocumentWell {
    /// The documents in tab order: the pinned ones, the others, the preview.
    documents: Vec<OpenDocument>,
    /// The paths of the open documents, the most recently active first.
    recent: Vec<PathBuf>,
    /// How often a document has become the active one because somebody wanted it, or came back with a solution.
    uses: u64,
    /// How often the documents, their order, the pinned ones or the active one have changed.
    arrangement: u64,
    /// The files whose tabs the user or an agent closed (DOCWELL-060).
    closed_tabs: ClosedTabs,
    /// The tabs as the tab strip last drew them.
    drawn: DrawnTabs,
    /// Where the tab strip drew each tab in the last frame.
    tab_places: TabBounds,
    /// Whether the list of every open document is open (DOCWELL-016).
    is_tab_list_open: bool,
    /// The hint shown the first time the tabs overflow one row.
    overflow_hint: OverflowHint,
    /// What decides the colors of the tabs (DOCWELL-013).
    coloring: TabColoring,
}

impl EventEmitter<DocumentWellEvent> for DocumentWell {}

impl OpenDocument {
    /// Returns the document's tab.
    const fn tab(&self) -> OpenTab<'_> {
        OpenTab { entry: &self.entry, is_pinned: self.is_pinned, is_preview: self.is_preview, color: self.color, last_use: self.last_use }
    }
}

impl DocumentWell {
    /// Creates an empty document well.
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns where the tab strip draws each tab, which it keeps up to date.
    pub(crate) fn tab_places(&self) -> TabBounds {
        Rc::clone(&self.tab_places)
    }

    /// Returns the path of the document whose tab is drawn at `position` in the window of the tab strip.
    pub(crate) fn tab_at(&self, position: Point<Pixels>) -> Option<PathBuf> {
        self.tab_places.borrow().iter().find(|(_, bounds)| bounds.contains(&position)).map(|(path, _)| path.clone())
    }

    /// Returns the open documents in tab order.
    pub fn documents(&self) -> Vec<&DocumentEntry> {
        self.documents.iter().map(|document| &document.entry).collect()
    }

    /// Returns the tabs in tab order.
    pub(crate) fn tabs(&self) -> impl Iterator<Item = OpenTab<'_>> + Clone {
        self.documents.iter().map(OpenDocument::tab)
    }

    /// Returns the paths of the open documents, the one used last first.
    pub(crate) fn recent(&self) -> &[PathBuf] {
        &self.recent
    }

    /// Returns how often a document has become the active one so far. Closing the active one, which leads to another, does not count.
    pub(crate) const fn uses(&self) -> u64 {
        self.uses
    }

    /// Returns a number that differs each time other documents are open, or the same ones in another order, pinned otherwise or used otherwise.
    pub(crate) const fn arrangement(&self) -> u64 {
        self.arrangement
    }

    /// Returns the active document.
    pub fn active(&self) -> Option<&DocumentEntry> {
        self.recent.first().and_then(|path| self.find(path))
    }

    /// Returns the views of open files that tabs show beside something else, as a comparison does. What marks the texts of files marks these like the tabs, and
    /// hears of them the same way: the well notifies when one of them comes, goes or changes.
    pub fn second_views(&self, app: &App) -> Vec<DocumentEntry> {
        self.documents.iter().filter_map(|document| document.entry.second_view(app)).map(|second| second.entry).collect()
    }

    /// Returns the view that a command acts in which names no document: the active document, or the view of a file inside it while that has the keyboard.
    pub fn active_view(&self, app: &App) -> Option<DocumentEntry> {
        let active = self.active()?;
        Some(active.second_view(app).filter(|second| second.has_keyboard).map_or_else(|| active.clone(), |second| second.entry))
    }

    /// Returns the open document at `path`.
    pub fn find(&self, path: &Path) -> Option<&DocumentEntry> {
        self.position(path).and_then(|index| self.documents.get(index)).map(|document| &document.entry)
    }

    /// Returns whether the tab of the document at `path` is pinned.
    pub fn is_pinned(&self, path: &Path) -> bool {
        self.position(path).and_then(|index| self.documents.get(index)).is_some_and(|document| document.is_pinned)
    }

    /// Returns whether the document at `path` is the preview (DOCWELL-023).
    pub fn is_preview(&self, path: &Path) -> bool {
        self.position(path).and_then(|index| self.documents.get(index)).is_some_and(|document| document.is_preview)
    }

    /// Returns whether one of the documents is the preview.
    pub(crate) fn has_preview(&self) -> bool {
        self.preview_index().is_some()
    }

    /// Adds `entry` as the first unpinned tab, or as the last one when the setting says so (DOCWELL-004), and activates it; when its file is already open,
    /// activates that tab, and keeps it if it is the preview.
    pub fn open(&mut self, entry: DocumentEntry, context: &mut Context<'_, Self>) {
        self.open_as(entry, OpenedAs::Ordinary, DocumentFocus::Moves, context);
    }

    /// Opens `entry` as the preview, in the place of the one before it, and activates it (DOCWELL-050); when it is already open, activates its tab. It gets an
    /// ordinary tab as with [`Self::open`] when the settings say so (DOCWELL-053), and when it has unsaved changes (DOCWELL-051).
    pub fn open_as_preview(&mut self, entry: DocumentEntry, context: &mut Context<'_, Self>) {
        self.open_as(entry, OpenedAs::Preview, DocumentFocus::Moves, context);
    }

    /// Opens `entry` as [`Self::open`] or [`Self::open_as_preview`] does, as `opened_as` says, with the focus as `focus` says.
    pub(crate) fn open_as(&mut self, entry: DocumentEntry, opened_as: OpenedAs, focus: DocumentFocus, context: &mut Context<'_, Self>) {
        let path = entry.path().to_path_buf();
        if let Some(open) = self.position(&path) {
            if self.documents.get(open).is_some_and(|document| document.entry.waiting_tab().is_some()) {
                self.take_waiting_place(open, entry, context);
                return;
            }
            if opened_as == OpenedAs::Ordinary {
                self.keep(open, context);
            }
            if let Ok(own_path) = self.own_path(&path) {
                self.make_active(own_path, focus, context);
            }
            return;
        }
        let color = self.coloring.color_of(&entry, context);
        let is_preview = opened_as == OpenedAs::Preview && SettingsRegistry::get(context, &OPEN_NEW_FILES_AS_PREVIEW) && !entry.shows_unsaved_text(context);
        let replaced = if is_preview { self.take_preview(context) } else { None };
        let index = if is_preview { self.documents.len() } else { self.index_of_new_tab(context) };
        self.documents.insert(index, OpenDocument { is_preview, color, ..Self::follow(entry, context) });
        self.make_active(path, focus, context);
        if let Some(closed) = replaced {
            self.forget(&[closed], context);
        }
    }

    /// Adds the documents `entries`, whose files are not open yet, where new tabs go, in their order and each with an ordinary tab. The active document stays
    /// the active one, the focus stays where it is, and the new ones count as not used yet (QUICKACT-012).
    pub(crate) fn open_behind(&mut self, entries: Vec<DocumentEntry>, context: &mut Context<'_, Self>) {
        if entries.is_empty() {
            return;
        }
        let is_first = self.recent.is_empty();
        let first_index = self.index_of_new_tab(context);
        for (index, entry) in (first_index..).zip(entries) {
            let path = entry.path().to_path_buf();
            let color = self.coloring.color_of(&entry, context);
            self.documents.insert(index, OpenDocument { color, ..Self::follow(entry, context) });
            self.recent.push(path);
        }
        self.arrangement += 1;
        if is_first {
            self.tell_active(DocumentVisibility::Shown, context);
        }
        context.notify();
    }

    /// Puts `entry` where the tab at `index` waited for it since its solution was opened (SOLSTATE-035). When that is the active one, `entry` is on screen now,
    /// and has the focus unless the user works elsewhere. Another one becomes active only when somebody asked for it: the tab was not opening by itself.
    fn take_waiting_place(&mut self, index: usize, entry: DocumentEntry, context: &mut Context<'_, Self>) {
        let is_active = self.active().is_some_and(|active| active.path() == entry.path());
        let (path, opened) = (entry.path().to_path_buf(), entry.clone());
        let followed = Self::follow(entry, context);
        let Some(document) = self.documents.get_mut(index) else { return };
        let waited = document.entry.waiting_tab();
        let is_asked_for = waited.as_ref().is_some_and(|waiting| !waiting.read(context).is_opening());
        let place = waited.and_then(|waiting| waiting.read(context).place_to_return_to());
        *document = OpenDocument { is_pinned: document.is_pinned, last_use: document.last_use, ..followed };
        if let Some(returned) = place {
            context.defer(move |app| opened.put_place(returned, app));
        }
        if is_active {
            self.show_in_place(path, context);
        } else if is_asked_for {
            self.make_active(path, DocumentFocus::Moves, context);
        }
        context.notify();
    }

    /// Puts `entry` in the place of the document at `before`, which closes: a view that shows the same thing in another way than it can, such as a file that
    /// is there again. The tab stays where it is, pinned or not, the preview or not, and as recently used. When that is the active one, `entry` is on screen
    /// now, and has the focus unless the user works elsewhere. When `entry` is open in another tab already, that one stays the only one.
    ///
    /// # Errors
    ///
    /// Returns [`DocumentError::NotOpen`] when no document has the path `before`.
    pub fn open_in_place_of(&mut self, before: &Path, entry: DocumentEntry, context: &mut Context<'_, Self>) -> Result<(), DocumentError> {
        let (from, index) = (self.own_path(before)?, self.require(before)?);
        let to = entry.path().to_path_buf();
        let is_active = self.active().is_some_and(|active| active.path() == from);
        if self.position(&to).is_some_and(|open| open != index) {
            self.close(&from, context)?;
            return if is_active { self.activate(&to, context) } else { Ok(()) };
        }
        let color = self.coloring.color_of(&entry, context);
        let followed = Self::follow(entry, context);
        let Some(document) = self.documents.get_mut(index) else { return Ok(()) };
        *document = OpenDocument { is_pinned: document.is_pinned, is_preview: document.is_preview, last_use: document.last_use, color, ..followed };
        self.rename_uses(&from, &to);
        self.arrangement += 1;
        context.emit(DocumentWellEvent::Closed(from));
        if is_active {
            self.show_in_place(to, context);
        }
        context.notify();
        Ok(())
    }

    /// Tells the active document at `path`, which has just taken the place of another one, that it is on screen, and gives it the focus unless the user works
    /// elsewhere.
    fn show_in_place(&self, path: PathBuf, context: &mut Context<'_, Self>) {
        if ToolWindowInUse::current(context).is_none() && TextFieldInUse::current(context).is_none() {
            Self::request_focus(path, context);
        }
        self.tell_active(DocumentVisibility::Shown, context);
    }

    /// Writes `to` wherever the path `from` of a document is noted, which has that path from now on.
    fn rename_uses(&mut self, from: &Path, to: &Path) {
        for path in self.recent.iter_mut().chain(&mut self.drawn.hidden).chain(self.drawn.rows.iter_mut().flatten()) {
            if path == from {
                to.clone_into(path);
            }
        }
    }

    /// Makes the document at `path` an ordinary one if it is the preview: its tab goes where a new one goes (DOCWELL-051).
    ///
    /// # Errors
    ///
    /// Returns [`DocumentError::NotOpen`] when no document has this path.
    pub fn keep_open(&mut self, path: &Path, context: &mut Context<'_, Self>) -> Result<(), DocumentError> {
        let index = self.require(path)?;
        self.keep(index, context);
        Ok(())
    }

    /// Makes the preview an ordinary document, whichever document is active.
    ///
    /// # Errors
    ///
    /// Returns [`DocumentError::NoPreview`] when there is none.
    pub(crate) fn keep_preview(&mut self, context: &mut Context<'_, Self>) -> Result<(), DocumentError> {
        let index = self.preview_index().ok_or(DocumentError::NoPreview)?;
        self.keep(index, context);
        Ok(())
    }

    /// Makes the document at `index` an ordinary one if it is the preview.
    fn keep(&mut self, index: usize, context: &mut Context<'_, Self>) {
        if self.preview_index() != Some(index) {
            return;
        }
        let kept = self.documents.remove(index);
        let place = self.index_of_new_tab(context);
        self.documents.insert(place, OpenDocument { is_preview: false, ..kept });
        self.arrangement += 1;
        context.notify();
    }

    /// Keeps the preview if its text was changed: a document with unsaved changes is never a preview (DOCWELL-051).
    fn keep_changed_preview(&mut self, context: &mut Context<'_, Self>) {
        let changed = self.preview_index().filter(|index| self.documents.get(*index).is_some_and(|preview| preview.entry.shows_unsaved_text(context)));
        if let Some(index) = changed {
            self.keep(index, context);
        }
    }

    /// Takes out the preview, which another one replaces, unless its text was changed and it is kept.
    fn take_preview(&mut self, context: &mut Context<'_, Self>) -> Option<OpenDocument> {
        self.keep_changed_preview(context);
        self.preview_index().map(|index| self.documents.remove(index))
    }

    /// Puts the preview after all other tabs again.
    fn put_preview_last(&mut self) {
        if let Some(index) = self.preview_index() {
            let preview = self.documents.remove(index);
            self.documents.push(preview);
        }
    }

    /// Returns the tab index of the preview, if there is one.
    fn preview_index(&self) -> Option<usize> {
        self.documents.iter().rposition(|document| document.is_preview)
    }

    /// Returns the tab index that a new ordinary tab gets (DOCWELL-004).
    fn index_of_new_tab(&self, app: &App) -> usize {
        if SettingsRegistry::get(app, &INSERT_NEW_TABS_TO_THE_RIGHT) { self.ordinary_count() } else { self.pinned_count() }
    }

    /// Returns `entry` as an open document that is neither pinned nor colored nor a preview. The well is drawn again whenever it changes.
    fn follow(entry: DocumentEntry, context: &mut Context<'_, Self>) -> OpenDocument {
        let well = context.entity().downgrade();
        let redraw: Rc<dyn Fn(&mut App)> = Rc::new(move |changed_app| {
            let told = well.update(changed_app, |changed_well, well_context| {
                changed_well.keep_changed_preview(well_context);
                well_context.notify();
            });
            if told.is_err() {
                tracing::debug!("a document changed after the well was closed");
            }
        });
        let subscription = entry.observe(context, redraw);
        OpenDocument { entry, is_pinned: false, is_preview: false, color: None, last_use: 0, _subscription: subscription }
    }

    /// Adds the documents `returning`, which come back with their solution, in their order (SOLSTATE-020, SOLSTATE-030). The others stand beside them where new
    /// tabs go, separately for the pinned ones and the rest. With a `focus`, the one that was used last becomes the active document; without one, the active
    /// document stays that, and those that come back are the ones used before it (SOLSTATE-026, SOLSTATE-028).
    pub(crate) fn bring_back(&mut self, returning: Vec<ReturningDocument>, focus: Option<DocumentFocus>, context: &mut Context<'_, Self>) {
        self.uses += 1;
        self.arrangement += 1;
        let active = self.active().cloned();
        let mut order_of_use: Vec<(usize, PathBuf)> = returning.iter().map(|document| (document.recency, document.path.clone())).collect();
        order_of_use.sort_by_key(|(recency, _)| *recency);
        let mut returned = Vec::with_capacity(returning.len());
        for ReturningDocument { path, is_pinned, entry, .. } in returning {
            let open = self.position(&path).map(|index| self.documents.remove(index));
            let Some(document) = open.or_else(|| entry.map(|entry| Self::follow(entry, context))) else { continue };
            returned.push(OpenDocument { is_pinned: is_pinned || document.is_pinned, is_preview: false, last_use: self.uses, ..document });
        }
        let are_new_ones_last = SettingsRegistry::get(context, &INSERT_NEW_TABS_TO_THE_RIGHT);
        let (first, last) = if are_new_ones_last { (returned, mem::take(&mut self.documents)) } else { (mem::take(&mut self.documents), returned) };
        let (pinned, others): (Vec<_>, Vec<_>) = first.into_iter().chain(last).partition(|document| document.is_pinned);
        self.documents = pinned.into_iter().chain(others).collect();
        self.put_preview_last();
        let staying = active.as_ref().filter(|_| focus.is_none()).map(|entry| entry.path().to_path_buf());
        let mut known = HashSet::new();
        let all_uses = staying.into_iter().chain(order_of_use.into_iter().map(|(_, path)| path)).chain(mem::take(&mut self.recent));
        self.recent = all_uses.filter(|path| known.insert(path.clone())).collect();
        self.show_after_return(active, focus, context);
        self.color_again(context);
        context.notify();
    }

    /// Tells the documents which of them is on screen, after others came back while `before` was the active one, and moves the focus as `focus` says.
    fn show_after_return(&self, before: Option<DocumentEntry>, focus: Option<DocumentFocus>, context: &mut Context<'_, Self>) {
        let Some(path) = self.recent.first().cloned() else { return };
        if let Some(hidden) = before.filter(|entry| entry.path() != path) {
            context.defer(move |app| hidden.set_visibility(DocumentVisibility::Hidden, app));
        }
        if focus == Some(DocumentFocus::Moves) {
            Self::request_focus(path, context);
        }
        self.tell_active(DocumentVisibility::Shown, context);
    }

    /// Activates the document at `path`.
    ///
    /// # Errors
    ///
    /// Returns [`DocumentError::NotOpen`] when no document has this path.
    pub fn activate(&mut self, path: &Path, context: &mut Context<'_, Self>) -> Result<(), DocumentError> {
        self.activate_with_focus(path, DocumentFocus::Moves, context)
    }

    /// Activates the document at `path` as [`Self::activate`] does, with the focus as `focus` says.
    pub(crate) fn activate_with_focus(&mut self, path: &Path, focus: DocumentFocus, context: &mut Context<'_, Self>) -> Result<(), DocumentError> {
        let path = self.own_path(path)?;
        self.make_active(path, focus, context);
        Ok(())
    }

    /// Activates the next document in tab order, or the previous one when `is_forward` is false, wrapping around.
    ///
    /// # Errors
    ///
    /// Returns [`DocumentError::NoDocument`] when no document is open.
    pub fn activate_neighbor(&mut self, is_forward: bool, context: &mut Context<'_, Self>) -> Result<(), DocumentError> {
        let count = self.documents.len();
        let active = self.recent.first().and_then(|path| self.position(path)).ok_or(DocumentError::NoDocument)?;
        let next = if is_forward { (active + 1) % count } else { (active + count - 1) % count };
        let path = self.documents.get(next).map(|document| document.entry.path().to_path_buf()).ok_or(DocumentError::NoDocument)?;
        self.make_active(path, DocumentFocus::Moves, context);
        Ok(())
    }

    /// Closes the document at `path`; the document active before it becomes active again.
    ///
    /// # Errors
    ///
    /// Returns [`DocumentError::NotOpen`] when no document has this path.
    pub fn close(&mut self, path: &Path, context: &mut Context<'_, Self>) -> Result<(), DocumentError> {
        let index = self.require(path)?;
        let closed = self.documents.remove(index);
        self.forget(&[closed], context);
        Ok(())
    }

    /// Closes the documents that the views `closed` show, as the user or an agent wanted, and remembers those that are files, the one used last as the one
    /// closed last (DOCWELL-059, DOCWELL-060).
    pub(crate) fn close_tabs(&mut self, closed: &[EntityId], context: &mut Context<'_, Self>) {
        let (gone, kept): (Vec<_>, Vec<_>) =
            mem::take(&mut self.documents).into_iter().partition(|document| closed.contains(&document.entry.view().entity_id()));
        self.documents = kept;
        for path in self.recent.iter().rev() {
            if let Some(OpenDocument { entry, .. }) = gone.iter().find(|document| document.entry.path() == path && document.entry.is_file_document()) {
                self.closed_tabs.remember(ClosedTab { path: path.clone(), place: entry.place(context) });
            }
        }
        if !gone.is_empty() {
            self.forget(&gone, context);
        }
    }

    /// Returns the file whose tab was closed last and that is not open again (DOCWELL-060).
    pub(crate) fn closed_tab(&self) -> Option<&ClosedTab> {
        self.closed_tabs.last(|tab| self.find(&tab.path).is_some())
    }

    /// Returns what [`Self::closed_tab`] does, and forgets it, for whoever opens it now.
    pub(crate) fn take_closed_tab(&mut self) -> Option<ClosedTab> {
        let documents = &self.documents;
        self.closed_tabs.take_last(|tab| documents.iter().any(|document| is_same_path(document.entry.path(), &tab.path)))
    }

    /// Closes every document that [closes with the solution](DocumentEntry::closes_with_solution), whatever is unsaved in it (RECENTSLN-008). The other tabs
    /// stay; the one of them that was active last becomes the active one.
    pub(crate) fn close_files(&mut self, context: &mut Context<'_, Self>) {
        let (closed, kept): (Vec<_>, Vec<_>) = mem::take(&mut self.documents).into_iter().partition(|document| document.entry.closes_with_solution(context));
        self.documents = kept;
        if !closed.is_empty() {
            self.forget(&closed, context);
        }
    }

    /// Puts `renewed` in the place of the entry of the same document, which has another path now: its tab stays where it is, pinned or not, and as recently
    /// used (FILECMD-049). The caller has checked that no other document has the path.
    pub(crate) fn replace(&mut self, renewed: DocumentEntry, context: &mut Context<'_, Self>) {
        let to = renewed.path().to_path_buf();
        let color = self.coloring.color_of(&renewed, context);
        let view = renewed.view().entity_id();
        let followed = Self::follow(renewed, context);
        let Some(document) = self.documents.iter_mut().find(|document| document.entry.view().entity_id() == view) else { return };
        let from = document.entry.path().to_path_buf();
        *document = OpenDocument { is_pinned: document.is_pinned, is_preview: document.is_preview, last_use: document.last_use, color, ..followed };
        self.rename_uses(&from, &to);
        self.arrangement += 1;
        context.emit(DocumentWellEvent::PathChanged { from, to });
        context.notify();
    }

    /// Takes in that the documents `closed` were just taken out, and tells it. When the active one is among them, the one active before it is active again.
    fn forget(&mut self, closed: &[OpenDocument], context: &mut Context<'_, Self>) {
        self.arrangement += 1;
        for OpenDocument { entry, .. } in closed {
            if entry.is_dirty(context) {
                context.emit(DocumentWellEvent::ChangesDiscarded(entry.path().to_path_buf()));
            }
            context.emit(DocumentWellEvent::Closed(entry.path().to_path_buf()));
        }
        let paths: HashSet<&Path> = closed.iter().map(|document| document.entry.path()).collect();
        let is_open = |path: &PathBuf| !paths.contains(path.as_path());
        let was_active = self.recent.first().is_some_and(|active| !is_open(active));
        self.recent.retain(is_open);
        self.drawn.hidden.retain(is_open);
        for row in &mut self.drawn.rows {
            row.retain(is_open);
        }
        self.drawn.rows.retain(|row| !row.is_empty());
        self.is_tab_list_open &= !self.documents.is_empty();
        if was_active && let Some(next) = self.recent.first().cloned() {
            Self::request_focus(next, context);
            self.tell_active(DocumentVisibility::Shown, context);
        }
        context.notify();
    }

    /// Pins the tab of the document at `path`, or unpins it when it is pinned. A pinned tab moves to the end of the
    /// pinned tabs, before every unpinned one; an unpinned tab moves to the start of the unpinned ones. The preview is an ordinary document then.
    ///
    /// # Errors
    ///
    /// Returns [`DocumentError::NotOpen`] when no document has this path.
    pub fn toggle_pinned(&mut self, path: &Path, context: &mut Context<'_, Self>) -> Result<(), DocumentError> {
        let index = self.require(path)?;
        let mut document = self.documents.remove(index);
        document.is_pinned = !document.is_pinned;
        document.is_preview = false;
        let pinned_count = self.pinned_count();
        self.documents.insert(pinned_count, document);
        self.arrangement += 1;
        context.notify();
        Ok(())
    }

    /// Moves the tab of the document at `path` to `index` in tab order (DOCWELL-025). A tab never crosses the
    /// boundary between pinned and unpinned tabs: an unpinned tab stops at the first place after the pinned ones, and
    /// a pinned tab stays among them. No tab goes past the preview, and the preview is an ordinary document once it is moved (DOCWELL-051).
    ///
    /// # Errors
    ///
    /// Returns [`DocumentError::NotOpen`] when no document has this path, and [`DocumentError::TabIndexOutOfRange`]
    /// when `index` is past the last tab.
    pub fn move_tab(&mut self, path: &Path, index: usize, context: &mut Context<'_, Self>) -> Result<(), DocumentError> {
        let current = self.require(path)?;
        let count = self.documents.len();
        if index >= count {
            return Err(DocumentError::TabIndexOutOfRange { index, count });
        }
        let document = self.documents.remove(current);
        let pinned_count = self.pinned_count();
        let target = if document.is_pinned { index.min(pinned_count) } else { index.max(pinned_count).min(self.ordinary_count()) };
        self.documents.insert(target, OpenDocument { is_preview: false, ..document });
        self.arrangement += 1;
        context.notify();
        Ok(())
    }

    /// Returns how the tab strip lays out the tabs, which is a setting (DOCWELL-062).
    pub fn tab_layout(app: &App) -> TabLayout {
        if SettingsRegistry::get(app, &TABS_IN_MULTIPLE_ROWS) { TabLayout::MultipleRows } else { TabLayout::SingleRow }
    }

    /// Lays the tabs out as `layout` says (DOCWELL-034); the hint about the mouse wheel has done its job then.
    pub fn set_tab_layout(&mut self, layout: TabLayout, context: &mut Context<'_, Self>) {
        SettingsRegistry::set(context, &TABS_IN_MULTIPLE_ROWS, layout == TabLayout::MultipleRows);
        self.dismiss_overflow_hint(context);
        context.notify();
    }

    /// Returns the paths of the tabs that did not fit in the tab strip when it was last drawn, in tab order.
    pub fn hidden(&self) -> &[PathBuf] {
        &self.drawn.hidden
    }

    /// Returns whether the list of every open document is open.
    pub const fn is_tab_list_open(&self) -> bool {
        self.is_tab_list_open
    }

    /// Opens the list of every open document, or closes it when it is open (DOCWELL-016, DOCWELL-033).
    ///
    /// # Errors
    ///
    /// Returns [`DocumentError::NoDocument`] when no document is open.
    pub fn toggle_tab_list(&mut self, context: &mut Context<'_, Self>) -> Result<(), DocumentError> {
        if self.documents.is_empty() {
            return Err(DocumentError::NoDocument);
        }
        self.is_tab_list_open = !self.is_tab_list_open;
        context.notify();
        Ok(())
    }

    /// Closes the list of every open document without changing anything else (DOCWELL-033).
    pub fn close_tab_list(&mut self, context: &mut Context<'_, Self>) {
        self.is_tab_list_open = false;
        context.notify();
    }

    /// Returns the entries of the tab list: every open document, sorted by name ignoring case (DOCWELL-031).
    pub(crate) fn tab_list_entries(&self, app: &App) -> Vec<OpenTab<'_>> {
        let mut entries: Vec<(String, OpenTab<'_>)> = self.tabs().map(|tab| (tab.entry.title(app).to_lowercase(), tab)).collect();
        entries.sort_by(|(first_name, first), (second_name, second)| first_name.cmp(second_name).then_with(|| first.entry.path().cmp(second.entry.path())));
        entries.into_iter().map(|(_, tab)| tab).collect()
    }

    /// Chooses the document at `path` from the tab list: closes the list, activates the document and, when its tab
    /// is hidden, brings the tab into the strip (DOCWELL-033).
    ///
    /// # Errors
    ///
    /// Returns [`DocumentError::NotOpen`] when no document has this path.
    pub fn choose_from_tab_list(&mut self, path: &Path, context: &mut Context<'_, Self>) -> Result<(), DocumentError> {
        let path = self.own_path(path)?;
        self.is_tab_list_open = false;
        self.bring_into_view(&path, context);
        self.make_active(path, DocumentFocus::Moves, context);
        Ok(())
    }

    /// Returns whether the hint that the mouse wheel switches the tab layout shows (DOCWELL-037).
    pub fn is_overflow_hint_shown(&self) -> bool {
        self.overflow_hint == OverflowHint::Showing
    }

    /// Hides the hint that the mouse wheel switches the tab layout, for good.
    pub fn dismiss_overflow_hint(&mut self, context: &mut Context<'_, Self>) {
        if self.overflow_hint != OverflowHint::Dismissed {
            self.overflow_hint = OverflowHint::Dismissed;
            context.notify();
        }
    }

    /// Returns the well as automation shows it: the documents in tab order, each with its own state, how the tabs
    /// are laid out and drawn, and the tab list.
    pub fn to_json(&self, app: &App) -> Value {
        let active = self.recent.first();
        let is_active = |entry: &DocumentEntry| active.is_some_and(|path| path == entry.path());
        let path_texts = |paths: &[PathBuf]| paths.iter().map(|path| path.to_string_lossy().into_owned()).collect::<Vec<_>>();
        json!({
            "documents": self.documents.iter().map(|document| json!({
                "path": document.entry.path().to_string_lossy(),
                "isFile": document.entry.is_file_document(),
                "title": document.entry.title(app).as_ref(),
                "isDirty": document.entry.is_dirty(app),
                "diskState": document.entry.disk_state().name(),
                "isPinned": document.is_pinned,
                "isPreview": document.is_preview,
                "isActive": is_active(&document.entry),
                "isHidden": self.drawn.hidden.iter().any(|hidden| hidden == document.entry.path()),
                "tabColor": document.color.map(TabColor::name),
                "state": document.entry.state(app),
            })).collect::<Vec<_>>(),
            "active": active.map(|path| path.to_string_lossy()),
            "pinned": self.documents.iter().filter(|document| document.is_pinned).map(|document| document.entry.path().to_string_lossy()).collect::<Vec<_>>(),
            "tabMenu": active.map(|path| menu_rows_state(&document_tab_menu(self, path, app), app)),
            "tabLayout": Self::tab_layout(app).name(),
            "rows": self.drawn.rows.iter().map(|row| path_texts(row)).collect::<Vec<_>>(),
            "hidden": path_texts(&self.drawn.hidden),
            "isOverflowHintShown": self.is_overflow_hint_shown(),
            "tabList": {
                "isOpen": self.is_tab_list_open,
                "entries": self.tab_list_entries(app).into_iter().map(|tab| json!({
                    "path": tab.entry.path().to_string_lossy(),
                    "title": tab.entry.title(app).as_ref(),
                    "isDirty": tab.entry.is_dirty(app),
                    "isActive": is_active(tab.entry),
                })).collect::<Vec<_>>(),
            },
        })
    }

    /// Records how the tab strip drew the tabs: its `rows` of paths and the `hidden` ones. The first time the tabs
    /// do not fit in one row, the hint about the mouse wheel shows (DOCWELL-037). A second row is no sign of that: the pinned tabs can have a row of their own,
    /// and whoever chose several rows knows about the wheel. While the wheel does not do that, there is nothing to hint at (DOCWELL-062).
    pub(crate) fn set_drawn_tabs(&mut self, rows: Vec<Vec<PathBuf>>, hidden: Vec<PathBuf>, context: &mut Context<'_, Self>) {
        let drawn = DrawnTabs { rows, hidden };
        if drawn == self.drawn {
            return;
        }
        if !drawn.hidden.is_empty() && self.overflow_hint == OverflowHint::NotShown && SettingsRegistry::get(context, &MOUSE_WHEEL_TOGGLES_MULTIPLE_ROWS) {
            self.overflow_hint = OverflowHint::Showing;
        }
        self.drawn = drawn;
        context.notify();
    }

    /// Brings the hidden tab of the document at `path` into the strip: it takes the place just before the overflow
    /// point, and the least recently used unpinned tab that is shown moves past that point instead (DOCWELL-033,
    /// DOCWELL-036). With a row of their own, a hidden pinned tab does the same in that row. A shown tab, a pinned tab without such a row, and a tab with no
    /// other of its kind to displace stay where they are.
    pub(crate) fn bring_into_view(&mut self, path: &Path, context: &mut Context<'_, Self>) {
        let is_pinned = self.is_pinned(path);
        let is_hidden = self.drawn.hidden.iter().any(|hidden| hidden == path);
        if !is_hidden || (is_pinned && !SettingsRegistry::get(context, &PINNED_TABS_HAVE_THEIR_OWN_ROW)) {
            return;
        }
        let can_be_displaced = |recent: &&PathBuf| {
            let is_of_the_kind = self.position(recent).is_some() && self.is_pinned(recent) == is_pinned && !self.is_preview(recent);
            recent.as_path() != path && is_of_the_kind && !self.drawn.hidden.contains(recent)
        };
        let Some(displaced) = self.recent.iter().rev().find(can_be_displaced).cloned() else { return };
        let (pinned, unpinned): (Vec<OpenDocument>, Vec<OpenDocument>) = self.documents.drain(..).partition(|document| document.is_pinned);
        let (kept, changed) = if is_pinned { (unpinned, pinned) } else { (pinned, unpinned) };
        let (mut shown, mut hidden): (Vec<OpenDocument>, Vec<OpenDocument>) =
            changed.into_iter().partition(|document| !self.drawn.hidden.iter().any(|hidden_path| hidden_path == document.entry.path()));
        let take = |documents: &mut Vec<OpenDocument>, wanted: &Path| {
            documents.iter().position(|document| document.entry.path() == wanted).map(|index| documents.remove(index))
        };
        let brought = take(&mut hidden, path);
        let moved_out = take(&mut shown, &displaced);
        let reordered = shown.into_iter().chain(brought).chain(moved_out).chain(hidden);
        self.documents = if is_pinned { reordered.chain(kept).collect() } else { kept.into_iter().chain(reordered).collect() };
        self.put_preview_last();
        self.drawn.hidden.retain(|hidden_path| hidden_path != path);
        // It is the first hidden tab of its kind now, and the hidden pinned tabs come before the hidden unpinned ones.
        let hidden_index = if is_pinned { 0 } else { self.drawn.hidden.iter().take_while(|hidden_path| self.is_pinned(hidden_path)).count() };
        self.drawn.hidden.insert(hidden_index, displaced);
        self.arrangement += 1;
        context.notify();
    }

    /// Colors the tabs as the setting says from now on, by the projects of `solution` when it says so (DOCWELL-013).
    pub(crate) fn color_tabs(&mut self, solution: &Entity<SolutionService>, context: &mut Context<'_, Self>) {
        self.coloring = TabColoring::new(solution, context);
        self.color_again(context);
    }

    /// Finds the color of every tab again, because what decides it changed.
    pub(crate) fn color_again(&mut self, context: &mut Context<'_, Self>) {
        let paths = self.documents.iter().filter_map(|document| self.coloring.colored_path(&document.entry)).map(Path::to_path_buf).collect();
        if let Some(colors) = self.coloring.find_colors(paths, context) {
            self.set_tab_colors(&colors, context);
        }
    }

    /// Gives the tabs of the documents in `colors` the colors there; the others keep theirs.
    pub(crate) fn set_tab_colors(&mut self, colors: &ColorsByPath, context: &mut Context<'_, Self>) {
        for document in &mut self.documents {
            match self.coloring.colored_path(&document.entry) {
                None => document.color = None,
                Some(path) => {
                    if let Some(color) = colors.get(path) {
                        document.color = *color;
                    }
                }
            }
        }
        context.notify();
    }

    /// Returns what decides the colors of the tabs.
    pub(crate) const fn coloring(&self) -> &TabColoring {
        &self.coloring
    }

    /// Returns what decides the colors of the tabs, to change it.
    pub(crate) const fn coloring_mut(&mut self) -> &mut TabColoring {
        &mut self.coloring
    }

    /// Returns the rows of tabs as the tab strip last drew them, each with the paths of its tabs.
    pub(crate) fn drawn_rows(&self) -> &[Vec<PathBuf>] {
        &self.drawn.rows
    }

    /// Makes the document at `path` the active one, and asks the view to focus it unless the focus stays.
    fn make_active(&mut self, path: PathBuf, focus: DocumentFocus, context: &mut Context<'_, Self>) {
        if self.recent.first().is_some_and(|active| *active != path) {
            self.tell_active(DocumentVisibility::Hidden, context);
        }
        self.recent.retain(|recent| *recent != path);
        self.recent.insert(0, path.clone());
        self.uses += 1;
        self.arrangement += 1;
        if let Some(document) = self.position(&path).and_then(|index| self.documents.get_mut(index)) {
            document.last_use = self.uses;
        }
        if focus == DocumentFocus::Moves {
            Self::request_focus(path, context);
        }
        self.tell_active(DocumentVisibility::Shown, context);
        context.notify();
    }

    /// Tells the active document whether it is on screen, once whatever happens now is over: the document's own view may be the one that asked for it. One that
    /// waits for its turn to be read has it now (SOLSTATE-022).
    fn tell_active(&self, visibility: DocumentVisibility, context: &mut Context<'_, Self>) {
        if let Some(entry) = self.active().cloned() {
            if visibility == DocumentVisibility::Shown {
                ReadingTurns::read_next(context, entry.path());
            }
            context.defer(move |app| entry.set_visibility(visibility, app));
        }
    }

    /// Asks the view to focus the document at `path`, which became the active one; the user works in it from now on, with
    /// or without a window.
    fn request_focus(path: PathBuf, context: &mut Context<'_, Self>) {
        ToolWindowInUse::leave(context);
        TextFieldInUse::leave(context);
        context.emit(DocumentWellEvent::Activated(path));
    }

    /// Returns how many tabs are pinned; they come first.
    fn pinned_count(&self) -> usize {
        self.documents.iter().take_while(|document| document.is_pinned).count()
    }

    /// Returns how many documents are not the preview; they come before it.
    fn ordinary_count(&self) -> usize {
        self.documents.len() - usize::from(self.has_preview())
    }

    /// Returns the path by which the document at `path` is open, or an error.
    fn own_path(&self, path: &Path) -> Result<PathBuf, DocumentError> {
        let not_open = || DocumentError::NotOpen { path: path.display().to_string() };
        self.find(path).map(|entry| entry.path().to_path_buf()).ok_or_else(not_open)
    }

    /// Returns the tab index of the document at `path`, in any spelling.
    fn position(&self, path: &Path) -> Option<usize> {
        let mut own_paths = self.documents.iter().map(|document| document.entry.path());
        own_paths.clone().position(|own| own == path).or_else(|| {
            let plain = plain_path(path)?;
            own_paths.position(|own| is_same_path(own, &plain))
        })
    }

    /// Returns the tab index of the document at `path`, or an error.
    fn require(&self, path: &Path) -> Result<usize, DocumentError> {
        self.position(path).ok_or_else(|| DocumentError::NotOpen { path: path.display().to_string() })
    }
}
