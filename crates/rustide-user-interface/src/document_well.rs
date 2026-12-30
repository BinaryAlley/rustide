//! The [`DocumentWell`] type: the open documents, in tab order, and which one is active.

use std::{
    cell::Cell,
    collections::HashSet,
    mem,
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::{App, Context, Entity, EntityId, EventEmitter, Pixels, Point, Subscription};
use rustide_platform::{is_same_path, plain_path};
use serde_json::{Value, json};

use crate::{
    DocumentEntry, DocumentError, DocumentFocus, DocumentVisibility, FloatingBounds, FloatingHost, MonitorId, OpenedAs, ReadingTurns, SettingsRegistry,
    SolutionService, TabLayout,
    closed_tabs::{ClosedTab, ClosedTabs},
    document_tab::TabBounds,
    document_tab_menu::document_tab_menu,
    document_well_settings::{
        INSERT_NEW_TABS_TO_THE_RIGHT, KEEP_PINNED_WHEN_FLOATING, MOUSE_WHEEL_TOGGLES_MULTIPLE_ROWS, OPEN_NEW_FILES_AS_PREVIEW, PINNED_TABS_HAVE_THEIR_OWN_ROW,
        TABS_IN_MULTIPLE_ROWS,
    },
    floating_document::{DocumentArea, FloatingDocument, FloatingDocumentId, FloatingDocumentPlace},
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
    /// Where it floats, or `None` while it has a tab in the well (DOCWELL-067).
    floating: Option<FloatingDocument>,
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
    /// Where the document floats, or `None` while it has a tab in the well.
    pub(crate) floating: Option<&'well FloatingDocument>,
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
    /// The documents: those with a tab in the well, in tab order, which are the pinned ones, the others and the preview, and then those that float.
    documents: Vec<OpenDocument>,
    /// The documents that were changed while only a tab of something else shows them, such as a comparison, and have no tab for that reason (COMPARE-109).
    /// They are open like the others for everything that looks for documents, so that no unsaved text gets lost, but not for what is about tabs.
    without_tab: Vec<OpenDocument>,
    /// The paths of the documents with a tab, the most recently active first.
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
    /// Where the well was drawn in the last frame, as a floating window counts.
    drawn_place: Rc<Cell<Option<FloatingBounds>>>,
    /// The number of the last window of a floating document.
    last_floating: u64,
    /// Where the tabs of the floating documents were drawn last.
    floating_tab_places: TabBounds,
    /// What floating documents are in, once the main window has said it (DOCWELL-074).
    floating_host: Option<FloatingHost>,
    /// Whose list of documents is open, if one is (DOCWELL-016, DOCWELL-068).
    tab_list: Option<DocumentArea>,
    /// The hint shown the first time the tabs overflow one row.
    overflow_hint: OverflowHint,
    /// What decides the colors of the tabs (DOCWELL-013).
    coloring: TabColoring,
}

impl EventEmitter<DocumentWellEvent> for DocumentWell {}

impl OpenDocument {
    /// Returns the document's tab.
    const fn tab(&self) -> OpenTab<'_> {
        OpenTab {
            entry: &self.entry,
            is_pinned: self.is_pinned,
            is_preview: self.is_preview,
            color: self.color,
            last_use: self.last_use,
            floating: self.floating.as_ref(),
        }
    }

    /// Returns the part of the screen that has the document's tab.
    fn area(&self) -> DocumentArea {
        self.floating.as_ref().map_or(DocumentArea::Well, |floating| DocumentArea::Floating(floating.id))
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

    /// Returns where the well keeps in which place it was drawn last, for whoever draws it.
    pub(crate) fn drawn_place(&self) -> Rc<Cell<Option<FloatingBounds>>> {
        Rc::clone(&self.drawn_place)
    }

    /// Returns the open documents in tab order, those that float after the others, and then the changed ones that have no tab of their own because only a tab
    /// of something else shows them, as a comparison does (COMPARE-109). Whoever looks for unsaved changes finds all of them here.
    pub fn documents(&self) -> Vec<&DocumentEntry> {
        self.documents.iter().chain(&self.without_tab).map(|document| &document.entry).collect()
    }

    /// Returns whether the document at `path` is open and has a tab, in the well or floating.
    pub fn has_tab(&self, path: &Path) -> bool {
        self.position(path).is_some()
    }

    /// Returns the changed documents that have no tab of their own.
    pub(crate) fn without_tab(&self) -> impl Iterator<Item = &DocumentEntry> {
        self.without_tab.iter().map(|document| &document.entry)
    }

    /// Returns the tabs of all documents in tab order, those that float after the others.
    pub(crate) fn tabs(&self) -> impl Iterator<Item = OpenTab<'_>> + Clone {
        self.documents.iter().map(OpenDocument::tab)
    }

    /// Returns the tabs that `area` has, in tab order.
    pub(crate) fn tabs_in(&self, area: DocumentArea) -> impl Iterator<Item = OpenTab<'_>> + Clone {
        self.documents.iter().filter(move |document| document.area() == area).map(OpenDocument::tab)
    }

    /// Returns the document that `area` shows: in the well the one of its own that was used last (DOCWELL-069).
    pub(crate) fn shown_in(&self, area: DocumentArea) -> Option<&DocumentEntry> {
        self.recent.iter().find(|path| self.area_of(path) == Some(area)).and_then(|path| self.find(path))
    }

    /// Returns the part of the screen that has the tab of the document at `path`, or `None` when it is not open.
    pub(crate) fn area_of(&self, path: &Path) -> Option<DocumentArea> {
        self.position(path).and_then(|index| self.documents.get(index)).map(OpenDocument::area)
    }

    /// Returns whether the document at `path` floats (DOCWELL-067).
    pub fn is_floating(&self, path: &Path) -> bool {
        self.floating_place(path).is_some()
    }

    /// Returns where the document at `path` floats, if it does.
    pub(crate) fn floating_place(&self, path: &Path) -> Option<&FloatingDocument> {
        self.position(path).and_then(|index| self.documents.get(index)).and_then(|document| document.floating.as_ref())
    }

    /// Returns the documents that float, in their order.
    pub(crate) fn floating(&self) -> impl Iterator<Item = (&DocumentEntry, &FloatingDocument)> + Clone {
        self.documents.iter().filter_map(|document| Some((&document.entry, document.floating.as_ref()?)))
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

    /// Returns the open document at `path`, also one that has no tab of its own (COMPARE-109).
    pub fn find(&self, path: &Path) -> Option<&DocumentEntry> {
        let with_tab = self.position(path).and_then(|index| self.documents.get(index));
        with_tab.or_else(|| place_of(&self.without_tab, path).and_then(|index| self.without_tab.get(index))).map(|document| &document.entry)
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
        // What is open without a tab gets one now, with its unsaved text (COMPARE-109).
        let entry = self.take_without_tab(&path).map_or(entry, |known| known.entry);
        let opened_path = entry.path().to_path_buf();
        let color = self.coloring.color_of(&entry, context);
        let is_preview = opened_as == OpenedAs::Preview && SettingsRegistry::get(context, &OPEN_NEW_FILES_AS_PREVIEW) && !entry.shows_unsaved_text(context);
        let replaced = if is_preview { self.take_preview(context) } else { None };
        let index = if is_preview { self.docked_count() } else { self.index_of_new_tab(context) };
        self.documents.insert(index, OpenDocument { is_preview, color, ..Self::follow(entry, context) });
        self.make_active(opened_path, focus, context);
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

    /// Keeps `entry` open without a tab of its own, because it was changed while only a tab of something else shows it (COMPARE-109). Nothing happens when it
    /// is open already. When no tab shows it any more, it gets one, so that its text is not lost.
    pub fn keep_without_tab(&mut self, entry: DocumentEntry, context: &mut Context<'_, Self>) {
        if self.find(entry.path()).is_some() {
            return;
        }
        self.without_tab.push(Self::follow(entry, context));
        self.arrangement += 1;
        self.settle_later(context);
        context.notify();
    }

    /// Takes the document at `path` out of those without a tab, if it is one.
    fn take_without_tab(&mut self, path: &Path) -> Option<OpenDocument> {
        place_of(&self.without_tab, path).map(|index| self.without_tab.remove(index))
    }

    /// Looks, once whatever happens now is over, whether tabs still show the documents that have none of their own.
    fn settle_later(&self, context: &mut Context<'_, Self>) {
        if self.without_tab.is_empty() {
            return;
        }
        let well = context.weak_entity();
        context.defer(move |app| {
            let Some(known) = well.upgrade() else { return };
            let shown = shown_beside(known.read(app), &[], app);
            known.update(app, |settled, settled_context| settled.settle(&shown, settled_context));
        });
    }

    /// Lets go of the documents without a tab that no tab shows any more, as `shown` says. One with unsaved changes gets a tab: nobody was asked whether they
    /// may go (COMPARE-109).
    fn settle(&mut self, shown: &HashSet<EntityId>, context: &mut Context<'_, Self>) {
        let (kept, left): (Vec<_>, Vec<_>) =
            mem::take(&mut self.without_tab).into_iter().partition(|document| shown.contains(&document.entry.view().entity_id()));
        self.without_tab = kept;
        let (changed, unchanged): (Vec<_>, Vec<_>) = left.into_iter().partition(|document| document.entry.is_dirty(context));
        self.open_behind(changed.into_iter().map(|document| document.entry).collect(), context);
        if !unchanged.is_empty() {
            self.forget(&unchanged, context);
        }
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
        let is_floating = document.floating.is_some();
        *document = OpenDocument { is_pinned: document.is_pinned, last_use: document.last_use, floating: document.floating.take(), ..followed };
        if is_floating && !is_active {
            let shown = opened.clone();
            context.defer(move |app| shown.set_visibility(DocumentVisibility::Shown, app));
        }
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
        let entry = self.take_without_tab(entry.path()).map_or(entry, |known| known.entry);
        let to = entry.path().to_path_buf();
        let is_active = self.active().is_some_and(|active| active.path() == from);
        if self.position(&to).is_some_and(|open| open != index) {
            self.close(&from, context)?;
            return if is_active { self.activate(&to, context) } else { Ok(()) };
        }
        let color = self.coloring.color_of(&entry, context);
        let followed = Self::follow(entry, context);
        let Some(document) = self.documents.get_mut(index) else { return Ok(()) };
        let floating = document.floating.take();
        *document = OpenDocument { is_pinned: document.is_pinned, is_preview: document.is_preview, last_use: document.last_use, color, floating, ..followed };
        self.rename_uses(&from, &to);
        self.arrangement += 1;
        context.emit(DocumentWellEvent::Closed(from));
        self.settle_later(context);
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

    /// Makes the document at `path` an ordinary one if it is the preview: its tab goes where a new one goes (DOCWELL-051). One without a tab is no preview.
    ///
    /// # Errors
    ///
    /// Returns [`DocumentError::NotOpen`] when no document has this path.
    pub fn keep_open(&mut self, path: &Path, context: &mut Context<'_, Self>) -> Result<(), DocumentError> {
        if place_of(&self.without_tab, path).is_some() {
            return Ok(());
        }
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
            self.documents.insert(self.docked_count(), preview);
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
        OpenDocument { entry, is_pinned: false, is_preview: false, color: None, last_use: 0, floating: None, _subscription: subscription }
    }

    /// Adds the documents `returning`, which come back with their solution, in their order (SOLSTATE-020, SOLSTATE-030). The others stand beside them where new
    /// tabs go, separately for the pinned ones and the rest. With a `focus`, the one that was used last becomes the active document; without one, the active
    /// document stays that, and those that come back are the ones used before it (SOLSTATE-026, SOLSTATE-028).
    pub(crate) fn bring_back(&mut self, returning: Vec<ReturningDocument>, focus: Option<DocumentFocus>, context: &mut Context<'_, Self>) {
        self.uses += 1;
        self.arrangement += 1;
        let active = self.active().cloned();
        let shown = self.shown_in(DocumentArea::Well).cloned();
        let mut order_of_use: Vec<(usize, PathBuf)> = returning.iter().map(|document| (document.recency, document.path.clone())).collect();
        order_of_use.sort_by_key(|(recency, _)| *recency);
        let mut returned = Vec::with_capacity(returning.len());
        for ReturningDocument { path, is_pinned, entry, floating, .. } in returning {
            let open = self.position(&path).map(|index| self.documents.remove(index)).or_else(|| self.take_without_tab(&path));
            let come_back = |new_entry| {
                let own_window = floating.map(|place| FloatingDocument { id: self.next_floating(), place });
                OpenDocument { floating: own_window, ..Self::follow(new_entry, context) }
            };
            let Some(document) = open.or_else(|| entry.map(come_back)) else { continue };
            returned.push(OpenDocument { is_pinned: is_pinned || document.is_pinned, is_preview: false, last_use: self.uses, ..document });
        }
        let are_new_ones_last = SettingsRegistry::get(context, &INSERT_NEW_TABS_TO_THE_RIGHT);
        let (first, last) = if are_new_ones_last { (returned, mem::take(&mut self.documents)) } else { (mem::take(&mut self.documents), returned) };
        let (floating, docked): (Vec<_>, Vec<_>) = first.into_iter().chain(last).partition(|document| document.floating.is_some());
        let (pinned, others): (Vec<_>, Vec<_>) = docked.into_iter().partition(|document| document.is_pinned);
        self.documents = pinned.into_iter().chain(others).chain(floating).collect();
        self.put_preview_last();
        let staying = active.as_ref().filter(|_| focus.is_none()).map(|entry| entry.path().to_path_buf());
        let mut known = HashSet::new();
        let all_uses = staying.into_iter().chain(order_of_use.into_iter().map(|(_, path)| path)).chain(mem::take(&mut self.recent));
        self.recent = all_uses.filter(|path| known.insert(path.clone())).collect();
        self.show_after_return(shown.as_ref(), focus, context);
        self.color_again(context);
        context.notify();
    }

    /// Tells the documents which of them are on screen, after others came back while the well showed `before`, and moves the focus as `focus` says.
    fn show_after_return(&self, before: Option<&DocumentEntry>, focus: Option<DocumentFocus>, context: &mut Context<'_, Self>) {
        let Some(path) = self.recent.first().cloned() else { return };
        self.follow_shown(before, context);
        if focus == Some(DocumentFocus::Moves) {
            Self::request_focus(path, context);
        }
        self.tell_active(DocumentVisibility::Shown, context);
        for (entry, _) in self.floating().filter(|(entry, _)| self.recent.first().is_some_and(|active| active != entry.path())) {
            let entry = entry.clone();
            context.defer(move |app| entry.set_visibility(DocumentVisibility::Shown, app));
        }
    }

    /// Tells the documents of the well which of them it shows now, when that is another one than `before`: one that floats or was closed since stays as it is.
    fn follow_shown(&self, before: Option<&DocumentEntry>, context: &mut Context<'_, Self>) {
        let now = self.shown_in(DocumentArea::Well);
        if before.map(DocumentEntry::path) == now.map(DocumentEntry::path) {
            return;
        }
        if let Some(hidden) = before.filter(|entry| self.area_of(entry.path()) == Some(DocumentArea::Well)).cloned() {
            context.defer(move |app| hidden.set_visibility(DocumentVisibility::Hidden, app));
        }
        if let Some(shown) = now.cloned() {
            ReadingTurns::read_next(context, shown.path());
            context.defer(move |app| shown.set_visibility(DocumentVisibility::Shown, app));
        }
    }

    /// Lets the document at `path` float at `place`: it leaves the well, and what has room for it there comes into view. One that floats already goes to that
    /// place, in the same panel inside the main window, or in another window that opens there. A preview becomes an ordinary document, and a pinned
    /// one is unpinned unless the setting says otherwise (DOCWELL-070, DOCWELL-075). Which document is active does not change.
    ///
    /// # Errors
    ///
    /// Returns [`DocumentError::NotOpen`] when no document has this path.
    pub(crate) fn float(&mut self, path: &Path, place: FloatingDocumentPlace, context: &mut Context<'_, Self>) -> Result<(), DocumentError> {
        let index = self.require(path)?;
        let shown = self.shown_in(DocumentArea::Well).cloned();
        let document = self.documents.remove(index);
        let is_pinned = document.is_pinned && (document.floating.is_some() || SettingsRegistry::get(context, &KEEP_PINNED_WHEN_FLOATING));
        let kept = document.floating.as_ref().filter(|_| self.floating_host() == FloatingHost::MainWindow).map(|floating| floating.id);
        let id = kept.unwrap_or_else(|| self.next_floating());
        self.forget_drawn(document.entry.path());
        self.documents.push(OpenDocument { is_pinned, is_preview: false, floating: Some(FloatingDocument { id, place }), ..document });
        self.arrangement += 1;
        self.follow_shown(shown.as_ref(), context);
        context.notify();
        Ok(())
    }

    /// Gives the floating document at `path` its tab in the well back, at the place `index` among the tabs, or where a new tab goes (DOCWELL-070). A tab stays
    /// on its side of the pinned ones. Nothing happens to a document that has a tab there. Which document is active does not change.
    ///
    /// # Errors
    ///
    /// Returns [`DocumentError::NotOpen`] when no document has this path.
    pub(crate) fn dock(&mut self, path: &Path, index: Option<usize>, context: &mut Context<'_, Self>) -> Result<(), DocumentError> {
        let current = self.require(path)?;
        if !self.is_floating(path) {
            return Ok(());
        }
        let shown = self.shown_in(DocumentArea::Well).cloned();
        let document = self.documents.remove(current);
        let is_pinned = document.is_pinned && SettingsRegistry::get(context, &KEEP_PINNED_WHEN_FLOATING);
        let target = self.dock_index(is_pinned, index, context);
        if self.tab_list == Some(document.area()) {
            self.tab_list = None;
        }
        self.documents.insert(target, OpenDocument { is_pinned, floating: None, ..document });
        self.arrangement += 1;
        self.follow_shown(shown.as_ref(), context);
        context.notify();
        Ok(())
    }

    /// Returns the place among the tabs that the floating document at `path` gets when it is docked at `index`, or where a new tab goes.
    pub(crate) fn place_when_docked(&self, path: &Path, index: Option<usize>, app: &App) -> usize {
        self.dock_index(self.is_pinned(path) && SettingsRegistry::get(app, &KEEP_PINNED_WHEN_FLOATING), index, app)
    }

    /// Returns the place among the tabs for a document that comes back, asked for at `index`: a tab stays on its side of the pinned ones.
    fn dock_index(&self, is_pinned: bool, index: Option<usize>, app: &App) -> usize {
        let pinned_count = self.pinned_count();
        match index {
            Some(wanted) if is_pinned => wanted.min(pinned_count),
            Some(wanted) => wanted.max(pinned_count).min(self.ordinary_count()),
            None if is_pinned => pinned_count,
            None => self.index_of_new_tab(app),
        }
    }

    /// Returns the floating documents in the order in which their panels lie above each other: the one used last is the last (DOCWELL-074).
    pub(crate) fn floating_by_use(&self) -> impl Iterator<Item = &FloatingDocument> {
        self.recent.iter().rev().filter_map(|path| self.floating_place(path))
    }

    /// Returns where the tabs of the floating documents are drawn, each in its own window.
    pub(crate) fn floating_tab_places(&self) -> TabBounds {
        Rc::clone(&self.floating_tab_places)
    }

    /// Takes note that the user has moved or resized the window `id` of a floating document, which is at `place` now (DOCWELL-074).
    pub(crate) fn floating_moved(&mut self, id: FloatingDocumentId, place: FloatingDocumentPlace, context: &mut Context<'_, Self>) {
        let moved = self.documents.iter_mut().filter_map(|document| document.floating.as_mut()).find(|floating| floating.id == id);
        if let Some(floating) = moved.filter(|floating| floating.place != place) {
            floating.place = place;
            self.arrangement += 1;
            context.notify();
        }
    }

    /// Returns what floating documents are in: windows of their own unless the main window has said otherwise.
    pub(crate) fn floating_host(&self) -> FloatingHost {
        self.floating_host.unwrap_or(FloatingHost::OwnWindow)
    }

    /// Takes note of what floating documents are in, which is the same as for tool windows.
    pub(crate) const fn set_floating_host(&mut self, host: FloatingHost) {
        self.floating_host = Some(host);
    }

    /// Returns the number of the next window of a floating document.
    const fn next_floating(&mut self) -> FloatingDocumentId {
        self.last_floating += 1;
        FloatingDocumentId(self.last_floating)
    }

    /// Takes the tab of the document at `path` out of what the strip drew last.
    fn forget_drawn(&mut self, path: &Path) {
        self.drawn.hidden.retain(|hidden| hidden != path);
        for row in &mut self.drawn.rows {
            row.retain(|drawn| drawn != path);
        }
        self.drawn.rows.retain(|row| !row.is_empty());
    }

    /// Activates the document at `path`.
    ///
    /// # Errors
    ///
    /// Returns [`DocumentError::NotOpen`] when no document has this path.
    pub fn activate(&mut self, path: &Path, context: &mut Context<'_, Self>) -> Result<(), DocumentError> {
        self.activate_with_focus(path, DocumentFocus::Moves, context)
    }

    /// Activates the document at `path` as [`Self::activate`] does, with the focus as `focus` says. One without a tab gets an ordinary one (COMPARE-109).
    pub(crate) fn activate_with_focus(&mut self, path: &Path, focus: DocumentFocus, context: &mut Context<'_, Self>) -> Result<(), DocumentError> {
        if let Some(known) = place_of(&self.without_tab, path).and_then(|index| self.without_tab.get(index)).map(|document| document.entry.clone()) {
            self.open_as(known, OpenedAs::Ordinary, focus, context);
            return Ok(());
        }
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

    /// Closes the document at `path`, whatever is unsaved in it, also one without a tab; the document active before it becomes active again. A changed document
    /// that only this tab showed beside something else gets a tab (COMPARE-109).
    ///
    /// # Errors
    ///
    /// Returns [`DocumentError::NotOpen`] when no document has this path.
    pub fn close(&mut self, path: &Path, context: &mut Context<'_, Self>) -> Result<(), DocumentError> {
        let not_open = || DocumentError::NotOpen { path: path.display().to_string() };
        let with_tab = self.position(path).map(|index| self.documents.remove(index));
        let closed = with_tab.or_else(|| self.take_without_tab(path)).ok_or_else(not_open)?;
        self.forget(&[closed], context);
        Ok(())
    }

    /// Closes the documents that the views `closed` show, as the user or an agent wanted, and remembers those that are files, the one used last as the one
    /// closed last (DOCWELL-059, DOCWELL-060). A changed document in `still_shown`, which another tab shows beside something else, loses only its tab, and
    /// nothing of its text (COMPARE-109).
    pub(crate) fn close_tabs(&mut self, closed: &[EntityId], still_shown: &HashSet<EntityId>, context: &mut Context<'_, Self>) {
        let is_closed = |document: &OpenDocument| closed.contains(&document.entry.view().entity_id());
        let (mut gone, kept): (Vec<_>, Vec<_>) = mem::take(&mut self.documents).into_iter().partition(is_closed);
        self.documents = kept;
        let is_left = |document: &OpenDocument| is_closed(document) && !still_shown.contains(&document.entry.view().entity_id());
        gone.extend(self.without_tab.extract_if(.., |document| is_left(document)));
        for document in &gone {
            if still_shown.contains(&document.entry.view().entity_id()) && document.entry.is_dirty(context) {
                self.without_tab.push(Self::follow(document.entry.clone(), context));
            }
        }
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
        self.closed_tabs.last(|tab| self.has_tab(&tab.path))
    }

    /// Returns what [`Self::closed_tab`] does, and forgets it, for whoever opens it now.
    pub(crate) fn take_closed_tab(&mut self) -> Option<ClosedTab> {
        let documents = &self.documents;
        self.closed_tabs.take_last(|tab| documents.iter().any(|document| is_same_path(document.entry.path(), &tab.path)))
    }

    /// Returns the number of a restoring of a closed tab that goes on after its command has returned, which an agent is told (DOCWELL-060).
    pub(crate) const fn next_restoring(&mut self) -> u64 {
        self.closed_tabs.next_restoring()
    }

    /// Closes every document that [closes with the solution](DocumentEntry::closes_with_solution), whatever is unsaved in it (RECENTSLN-008). The other tabs
    /// stay; the one of them that was active last becomes the active one.
    pub(crate) fn close_files(&mut self, context: &mut Context<'_, Self>) {
        let goes = |document: &OpenDocument| document.entry.closes_with_solution(context);
        let (mut closed, kept): (Vec<_>, Vec<_>) = mem::take(&mut self.documents).into_iter().partition(goes);
        self.documents = kept;
        closed.extend(self.without_tab.extract_if(.., |document| goes(document)));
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
        let mut open = self.documents.iter_mut().chain(&mut self.without_tab);
        let Some(document) = open.find(|document| document.entry.view().entity_id() == view) else { return };
        let from = document.entry.path().to_path_buf();
        let floating = document.floating.take();
        *document = OpenDocument { is_pinned: document.is_pinned, is_preview: document.is_preview, last_use: document.last_use, color, floating, ..followed };
        self.rename_uses(&from, &to);
        self.arrangement += 1;
        context.emit(DocumentWellEvent::PathChanged { from, to });
        context.notify();
    }

    /// Takes in that the documents `closed` were just taken out, and tells it. When the active one is among them, the one active before it is active again;
    /// after one that was in the well, one that floats only when the well is empty (DOCWELL-072).
    fn forget(&mut self, closed: &[OpenDocument], context: &mut Context<'_, Self>) {
        self.arrangement += 1;
        self.settle_later(context);
        for OpenDocument { entry, .. } in closed {
            if self.without_tab().any(|kept| kept.view().entity_id() == entry.view().entity_id()) {
                // It has only lost its tab.
                continue;
            }
            if entry.is_dirty(context) {
                context.emit(DocumentWellEvent::ChangesDiscarded(entry.path().to_path_buf()));
            }
            context.emit(DocumentWellEvent::Closed(entry.path().to_path_buf()));
        }
        let paths: HashSet<&Path> = closed.iter().map(|document| document.entry.path()).collect();
        let is_open = |path: &PathBuf| !paths.contains(path.as_path());
        let was_active = self.recent.first().is_some_and(|active| !is_open(active));
        let in_well = |path: &PathBuf| closed.iter().any(|document| document.floating.is_none() && document.entry.path() == path.as_path());
        let was_active_in_well = self.recent.first().is_some_and(in_well);
        let has_lost_shown = self.recent.iter().find(|path| in_well(path) || self.area_of(path) == Some(DocumentArea::Well)).is_some_and(in_well);
        self.recent.retain(is_open);
        if was_active_in_well && let Some(next) = self.recent.iter().position(|path| self.area_of(path) == Some(DocumentArea::Well)) {
            let next = self.recent.remove(next);
            self.recent.insert(0, next);
        }
        self.drawn.hidden.retain(is_open);
        for row in &mut self.drawn.rows {
            row.retain(is_open);
        }
        self.drawn.rows.retain(|row| !row.is_empty());
        self.tab_list = self.tab_list.filter(|area| self.tabs_in(*area).next().is_some());
        if has_lost_shown {
            self.follow_shown(None, context);
        }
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
        if let Some(floating) = self.documents.get_mut(index).filter(|document| document.floating.is_some()) {
            floating.is_pinned = !floating.is_pinned;
            self.arrangement += 1;
            context.notify();
            return Ok(());
        }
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
    /// Returns [`DocumentError::NotOpen`] when no document has this path, [`DocumentError::Floats`] when it has no tab in the well, and
    /// [`DocumentError::TabIndexOutOfRange`] when `index` is past the last tab.
    pub fn move_tab(&mut self, path: &Path, index: usize, context: &mut Context<'_, Self>) -> Result<(), DocumentError> {
        let current = self.require(path)?;
        if self.is_floating(path) {
            return Err(DocumentError::Floats { path: path.display().to_string() });
        }
        let count = self.docked_count();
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

    /// Returns whether a list of the open documents is open.
    pub const fn is_tab_list_open(&self) -> bool {
        self.tab_list.is_some()
    }

    /// Returns whose list of documents is open, if one is.
    pub(crate) const fn open_tab_list(&self) -> Option<DocumentArea> {
        self.tab_list
    }

    /// Opens the list of the documents that have a tab in the well, or closes it when it is open (DOCWELL-016, DOCWELL-033).
    ///
    /// # Errors
    ///
    /// Returns [`DocumentError::NoDocument`] when there is none.
    pub fn toggle_tab_list(&mut self, context: &mut Context<'_, Self>) -> Result<(), DocumentError> {
        self.toggle_tab_list_of(DocumentArea::Well, context)
    }

    /// Opens the list of the documents that have their tabs in `area`, or closes it when it is open (DOCWELL-068).
    ///
    /// # Errors
    ///
    /// Returns [`DocumentError::NoDocument`] when there is none.
    pub(crate) fn toggle_tab_list_of(&mut self, area: DocumentArea, context: &mut Context<'_, Self>) -> Result<(), DocumentError> {
        if self.tabs_in(area).next().is_none() {
            return Err(DocumentError::NoDocument);
        }
        self.tab_list = (self.tab_list != Some(area)).then_some(area);
        context.notify();
        Ok(())
    }

    /// Closes the list of every open document without changing anything else (DOCWELL-033).
    pub fn close_tab_list(&mut self, context: &mut Context<'_, Self>) {
        self.tab_list = None;
        context.notify();
    }

    /// Returns the entries of the tab list of `area`: the documents that have their tabs there, sorted by name ignoring case (DOCWELL-031, DOCWELL-069).
    pub(crate) fn tab_list_entries(&self, area: DocumentArea, app: &App) -> Vec<OpenTab<'_>> {
        let mut entries: Vec<(String, OpenTab<'_>)> = self.tabs_in(area).map(|tab| (tab.entry.title(app).to_lowercase(), tab)).collect();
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
        self.tab_list = None;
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
                "isDirty": document.entry.shows_unsaved_text(app),
                "unsavedDocument": unsaved_document(&document.entry, app),
                "diskState": document.entry.disk_state().name(),
                "isPinned": document.is_pinned,
                "isPreview": document.is_preview,
                "isActive": is_active(&document.entry),
                "isHidden": self.drawn.hidden.iter().any(|hidden| hidden == document.entry.path()),
                "tabColor": document.color.map(TabColor::name),
                "floating": document.floating.as_ref().map(|FloatingDocument { place: FloatingDocumentPlace { bounds, monitor }, .. }| json!({
                    "x": bounds.x,
                    "y": bounds.y,
                    "width": bounds.width,
                    "height": bounds.height,
                    "monitor": monitor.as_ref().map(MonitorId::as_str),
                })),
                "state": document.entry.state(app),
            })).collect::<Vec<_>>(),
            "withoutTab": self.without_tab().map(|entry| json!({
                "path": entry.path().to_string_lossy(),
                "title": entry.title(app).as_ref(),
                "isDirty": entry.is_dirty(app),
                "diskState": entry.disk_state().name(),
                "state": entry.state(app),
            })).collect::<Vec<_>>(),
            "active": active.map(|path| path.to_string_lossy()),
            "shownInWell": self.shown_in(DocumentArea::Well).map(|entry| entry.path().to_string_lossy()),
            "pinned": self.documents.iter().filter(|document| document.is_pinned).map(|document| document.entry.path().to_string_lossy()).collect::<Vec<_>>(),
            "tabMenu": active.map(|path| menu_rows_state(&document_tab_menu(self, path, app), app)),
            "tabLayout": Self::tab_layout(app).name(),
            "rows": self.drawn.rows.iter().map(|row| path_texts(row)).collect::<Vec<_>>(),
            "hidden": path_texts(&self.drawn.hidden),
            "isOverflowHintShown": self.is_overflow_hint_shown(),
            "tabList": {
                "isOpen": self.is_tab_list_open(),
                "entries": self.tab_list_entries(self.tab_list.unwrap_or(DocumentArea::Well), app).into_iter().map(|tab| json!({
                    "path": tab.entry.path().to_string_lossy(),
                    "title": tab.entry.title(app).as_ref(),
                    "isDirty": tab.entry.shows_unsaved_text(app),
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
        let Some(displaced) = self.recent.iter().rev().filter(|recent| !self.is_floating(recent)).find(can_be_displaced).cloned() else { return };
        let floating = self.documents.split_off(self.docked_count());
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
        self.documents.extend(floating);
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
        let shown = self.shown_in(DocumentArea::Well).cloned();
        self.recent.retain(|recent| *recent != path);
        self.recent.insert(0, path.clone());
        self.follow_shown(shown.as_ref(), context);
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

    /// Returns how many documents have a tab in the well; they come first.
    fn docked_count(&self) -> usize {
        self.documents.iter().take_while(|document| document.floating.is_none()).count()
    }

    /// Returns how many tabs are pinned; they come first.
    fn pinned_count(&self) -> usize {
        self.documents.iter().take_while(|document| document.is_pinned && document.floating.is_none()).count()
    }

    /// Returns how many documents of the well are not the preview; they come before it.
    fn ordinary_count(&self) -> usize {
        self.docked_count() - usize::from(self.has_preview())
    }

    /// Returns the path by which the document with a tab at `path` is open, or an error.
    fn own_path(&self, path: &Path) -> Result<PathBuf, DocumentError> {
        let not_open = || DocumentError::NotOpen { path: path.display().to_string() };
        self.position(path).and_then(|index| self.documents.get(index)).map(|document| document.entry.path().to_path_buf()).ok_or_else(not_open)
    }

    /// Returns the tab index of the document at `path`, in any spelling.
    fn position(&self, path: &Path) -> Option<usize> {
        place_of(&self.documents, path)
    }

    /// Returns the tab index of the document at `path`, or an error.
    fn require(&self, path: &Path) -> Result<usize, DocumentError> {
        self.position(path).ok_or_else(|| DocumentError::NotOpen { path: path.display().to_string() })
    }
}

/// Returns the place among `documents` of the one at `path`, in any spelling.
fn place_of(documents: &[OpenDocument], path: &Path) -> Option<usize> {
    let mut own_paths = documents.iter().map(|document| document.entry.path());
    own_paths.clone().position(|own| own == path).or_else(|| {
        let plain = plain_path(path)?;
        own_paths.position(|own| is_same_path(own, &plain))
    })
}

/// Returns the views of the documents that the tabs of `documents` show beside something else, as a comparison does, leaving out the tabs with the views
/// `closed`. This reads the views of the tabs and the document well, so none of them may be changing.
pub(crate) fn shown_beside(documents: &DocumentWell, closed: &[EntityId], app: &App) -> HashSet<EntityId> {
    let staying = documents.tabs().filter(|tab| !closed.contains(&tab.entry.view().entity_id()));
    staying.filter_map(|tab| tab.entry.document_shown(app)).map(|entry| entry.view().entity_id()).collect()
}

/// Returns the path of the document that has to be saved for what the tab of `entry` shows of another document, or `None` when nothing of that is unsaved.
fn unsaved_document(entry: &DocumentEntry, app: &App) -> Option<String> {
    let shown = entry.document_shown(app).filter(|shown| shown.is_dirty(app))?;
    Some(shown.path().to_string_lossy().into_owned())
}
