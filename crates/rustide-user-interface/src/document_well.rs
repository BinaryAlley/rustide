//! The [`DocumentWell`] type: the open documents, in tab order, and which one is active.

use std::{
    cell::Cell,
    collections::{BTreeMap, HashMap, HashSet},
    mem,
    ops::Range,
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::{App, Context, Entity, EntityId, EventEmitter, Pixels, Point, Subscription};
use rustide_platform::{is_same_path, plain_path};
use rustide_workspace::RememberedDocumentGroups;
use serde_json::{Value, json};

use crate::{
    DocumentEntry, DocumentError, DocumentFocus, DocumentVisibility, FloatingBounds, FloatingHost, MonitorId, OpenedAs, ReadingTurns, SettingsRegistry,
    SolutionService, SplitAxis, TabLayout,
    closed_tabs::{ClosedTab, ClosedTabs},
    document_groups::{DocumentGroupId, DocumentGroups},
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
    /// The group that has its tab (DOCWELL-077). It says nothing while the document floats.
    group: DocumentGroupId,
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

/// The tabs of a group as its tab strip last drew them.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct DrawnTabs {
    /// The rows, top to bottom, each with the paths of its tabs, left to right; empty while no strip is drawn.
    rows: Vec<Vec<PathBuf>>,
    /// The paths of the tabs that do not fit, in tab order.
    hidden: Vec<PathBuf>,
}

/// Which tabs move to another group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MovedTabs {
    /// That of one document.
    One,
    /// All tabs of its group.
    WholeGroup,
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
    /// The documents: those with a tab in the well, group after group, each in tab order, which are the pinned ones, the others and the preview, and then
    /// those that float.
    documents: Vec<OpenDocument>,
    /// The groups of the documents that have a tab in the well (DOCWELL-077).
    groups: DocumentGroups,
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
    /// The tabs of each group as its tab strip last drew them.
    drawn: BTreeMap<DocumentGroupId, DrawnTabs>,
    /// Where the tab strips of the groups drew each tab in the last frame.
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

    /// Puts `renewed`, with its own view and color, where this document is: in the same group or window, pinned or not, and as recently used.
    fn take_place_of(&mut self, renewed: Self) {
        let floating = self.floating.take();
        *self = Self { is_pinned: self.is_pinned, is_preview: self.is_preview, last_use: self.last_use, group: self.group, floating, ..renewed };
    }

    /// Returns the part of the screen that has the document's tab.
    fn area(&self) -> DocumentArea {
        self.floating.as_ref().map_or(DocumentArea::Group(self.group), |floating| DocumentArea::Floating(floating.id))
    }
}

impl DocumentWell {
    /// Creates an empty document well.
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns where the tab strips of the groups draw each tab, which they keep up to date.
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

    /// Returns the tabs that the well has, group after group, each in tab order.
    pub(crate) fn docked_tabs(&self) -> impl Iterator<Item = OpenTab<'_>> + Clone {
        self.documents.iter().filter(|document| document.floating.is_none()).map(OpenDocument::tab)
    }

    /// Returns the document that `area` shows, which is the one of its own that was used last (DOCWELL-069, DOCWELL-077).
    pub(crate) fn shown_in(&self, area: DocumentArea) -> Option<&DocumentEntry> {
        if let Some(active) = self.recent.first().filter(|path| self.area_of(path) == Some(area)) {
            return self.find(active);
        }
        let own: HashMap<&Path, &DocumentEntry> = self.tabs_in(area).map(|tab| (tab.entry.path(), tab.entry)).collect();
        self.recent.iter().find_map(|path| own.get(path.as_path()).copied())
    }

    /// Returns the document that the group with the focus shows: the one of the well that was used last.
    pub(crate) fn shown_in_well(&self) -> Option<&DocumentEntry> {
        self.shown_in(DocumentArea::Group(self.focused_group()))
    }

    /// Returns the document that each group shows.
    pub(crate) fn shown_in_groups(&self) -> Vec<DocumentEntry> {
        self.groups.ids().filter_map(|group| self.shown_in(DocumentArea::Group(group))).cloned().collect()
    }

    /// Returns the groups of the documents that have a tab in the well.
    pub(crate) const fn groups(&self) -> &DocumentGroups {
        &self.groups
    }

    /// Returns the group with the focus, that of the document of the well that was used last (DOCWELL-077).
    pub(crate) fn focused_group(&self) -> DocumentGroupId {
        self.recent.iter().find_map(|path| self.group_of(path)).unwrap_or_else(|| self.groups.first())
    }

    /// Returns the group that has the tab of the document at `path`, or `None` when it floats or is not open.
    pub(crate) fn group_of(&self, path: &Path) -> Option<DocumentGroupId> {
        match self.area_of(path)? {
            DocumentArea::Group(group) => Some(group),
            DocumentArea::Floating(_) => None,
        }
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
        let group = self.focused_group();
        let is_preview = opened_as == OpenedAs::Preview && SettingsRegistry::get(context, &OPEN_NEW_FILES_AS_PREVIEW) && !entry.shows_unsaved_text(context);
        let replaced = if is_preview { self.take_preview(context) } else { None };
        let index = if is_preview { self.span_of(group).end } else { self.index_of_new_tab(group, context) };
        self.documents.insert(index, OpenDocument { is_preview, color, ..Self::follow(entry, group, context) });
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
        let group = self.focused_group();
        let first_index = self.index_of_new_tab(group, context);
        for (index, entry) in (first_index..).zip(entries) {
            let path = entry.path().to_path_buf();
            let color = self.coloring.color_of(&entry, context);
            self.documents.insert(index, OpenDocument { color, ..Self::follow(entry, group, context) });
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
        self.without_tab.push(Self::follow(entry, self.focused_group(), context));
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
        let is_shown = self.is_shown(entry.path());
        let (path, opened) = (entry.path().to_path_buf(), entry.clone());
        let followed = Self::follow(entry, self.groups.first(), context);
        let Some(document) = self.documents.get_mut(index) else { return };
        let waited = document.entry.waiting_tab();
        let is_asked_for = waited.as_ref().is_some_and(|waiting| !waiting.read(context).is_opening());
        let place = waited.and_then(|waiting| waiting.read(context).place_to_return_to());
        let (group, floating) = (document.group, document.floating.take());
        *document = OpenDocument { is_pinned: document.is_pinned, last_use: document.last_use, group, floating, ..followed };
        if is_shown && !is_active {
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
        let is_shown = self.is_shown(&from);
        let opened = entry.clone();
        let followed = Self::follow(entry, self.groups.first(), context);
        let Some(document) = self.documents.get_mut(index) else { return Ok(()) };
        document.take_place_of(OpenDocument { color, ..followed });
        self.rename_uses(&from, &to);
        self.arrangement += 1;
        context.emit(DocumentWellEvent::Closed(from));
        self.settle_later(context);
        if is_active {
            self.show_in_place(to, context);
        } else if is_shown {
            Self::tell_shown(&opened, context);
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
        let drawn = self.drawn.values_mut().flat_map(|strip| strip.hidden.iter_mut().chain(strip.rows.iter_mut().flatten()));
        for path in self.recent.iter_mut().chain(drawn) {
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
        let place = self.index_of_new_tab(kept.group, context);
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

    /// Puts the preview after all other tabs of its group again.
    fn put_preview_last(&mut self) {
        if let Some(index) = self.preview_index() {
            let preview = self.documents.remove(index);
            self.documents.insert(self.span_of(preview.group).end, preview);
        }
    }

    /// Returns the tab index of the preview, if there is one.
    fn preview_index(&self) -> Option<usize> {
        self.documents.iter().rposition(|document| document.is_preview)
    }

    /// Returns the tab index that a new ordinary tab of `group` gets (DOCWELL-004).
    fn index_of_new_tab(&self, group: DocumentGroupId, app: &App) -> usize {
        if SettingsRegistry::get(app, &INSERT_NEW_TABS_TO_THE_RIGHT) { self.ordinary_end(group) } else { self.pinned_end(group) }
    }

    /// Returns `entry` as an open document of `group` that is neither pinned nor colored nor a preview. The well is drawn again whenever it changes.
    fn follow(entry: DocumentEntry, group: DocumentGroupId, context: &mut Context<'_, Self>) -> OpenDocument {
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
        OpenDocument { entry, is_pinned: false, is_preview: false, color: None, last_use: 0, group, floating: None, _subscription: subscription }
    }

    /// Adds the documents `returning`, which come back with their solution, in their order (SOLSTATE-020, SOLSTATE-030), in the `groups` that they were in
    /// (SOLSTATE-037). The others stand beside them where new tabs go, separately for the pinned ones and the rest. With a `focus`, the one that was used last
    /// becomes the active document; without one, the active document stays that, and those that come back are the ones used before it (SOLSTATE-026,
    /// SOLSTATE-028).
    pub(crate) fn bring_back(
        &mut self,
        returning: Vec<ReturningDocument>,
        groups: &RememberedDocumentGroups,
        focus: Option<DocumentFocus>,
        context: &mut Context<'_, Self>,
    ) {
        self.uses += 1;
        self.arrangement += 1;
        let active = self.active().cloned();
        let shown = self.shown_in_groups();
        let focused = self.focused_group();
        let remembered_groups = self.bring_groups_back(groups);
        let mut order_of_use: Vec<(usize, PathBuf)> = returning.iter().map(|document| (document.recency, document.path.clone())).collect();
        order_of_use.sort_by_key(|(recency, _)| *recency);
        let mut returned = Vec::with_capacity(returning.len());
        for ReturningDocument { path, is_pinned, entry, floating, group, .. } in returning {
            let open = self.position(&path).map(|index| self.documents.remove(index)).or_else(|| self.take_without_tab(&path));
            let come_back = |new_entry| {
                let own_window = floating.map(|place| FloatingDocument { id: self.next_floating(), place });
                OpenDocument { floating: own_window, ..Self::follow(new_entry, focused, context) }
            };
            let Some(document) = open.or_else(|| entry.map(come_back)) else { continue };
            let group = remembered_groups.as_ref().map_or(document.group, |ids| ids.get(group).copied().unwrap_or(focused));
            returned.push(OpenDocument { is_pinned: is_pinned || document.is_pinned, is_preview: false, last_use: self.uses, group, ..document });
        }
        let are_new_ones_last = SettingsRegistry::get(context, &INSERT_NEW_TABS_TO_THE_RIGHT);
        let (first, last) = if are_new_ones_last { (returned, mem::take(&mut self.documents)) } else { (mem::take(&mut self.documents), returned) };
        let (floating, mut docked): (Vec<_>, Vec<_>) = first.into_iter().chain(last).partition(|document| document.floating.is_some());
        // Those that are equal in this keep their order.
        docked.sort_by_key(|document| (self.groups.index_of(document.group), !document.is_pinned));
        self.documents = docked.into_iter().chain(floating).collect();
        self.close_empty_groups();
        self.put_preview_last();
        let staying = active.as_ref().filter(|_| focus.is_none()).map(|entry| entry.path().to_path_buf());
        let mut known = HashSet::new();
        let all_uses = staying.into_iter().chain(order_of_use.into_iter().map(|(_, path)| path)).chain(mem::take(&mut self.recent));
        self.recent = all_uses.filter(|path| known.insert(path.clone())).collect();
        self.show_after_return(&shown, focus, context);
        self.color_again(context);
        context.notify();
    }

    /// Lets the groups stand as `remembered` says, and returns them in that order. When the well has several groups already, these stay, and nothing is
    /// returned (SOLSTATE-037).
    fn bring_groups_back(&mut self, remembered: &RememberedDocumentGroups) -> Option<Vec<DocumentGroupId>> {
        if self.groups.axis().is_some() {
            return None;
        }
        let axis = if remembered.groups.iter().any(|group| group.is_below) { SplitAxis::Column } else { SplitAxis::Row };
        let shares: Vec<f32> = remembered.groups.iter().map(|group| group.share).collect();
        self.groups.arrange(axis, &shares);
        Some(self.groups.ids().collect())
    }

    /// Tells the documents which of them are on screen, after others came back while the groups showed `before`, and moves the focus as `focus` says.
    fn show_after_return(&self, before: &[DocumentEntry], focus: Option<DocumentFocus>, context: &mut Context<'_, Self>) {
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

    /// Tells the documents of the well which of them its groups show now, where these are others than `before`: one that floats or was closed since stays as it
    /// is.
    fn follow_shown(&self, before: &[DocumentEntry], context: &mut Context<'_, Self>) {
        let now = self.shown_in_groups();
        let is_among = |entries: &[DocumentEntry], entry: &DocumentEntry| entries.iter().any(|other| other.path() == entry.path());
        for hidden in before.iter().filter(|entry| !is_among(&now, entry) && self.group_of(entry.path()).is_some()) {
            let hidden = hidden.clone();
            context.defer(move |app| hidden.set_visibility(DocumentVisibility::Hidden, app));
        }
        for shown in now.iter().filter(|entry| !is_among(before, entry)) {
            Self::tell_shown(shown, context);
        }
    }

    /// Tells `entry` that it is on screen now, once whatever happens now is over. If it waits for its turn to be read, it has it now (SOLSTATE-022).
    fn tell_shown(entry: &DocumentEntry, context: &mut Context<'_, Self>) {
        let shown = entry.clone();
        ReadingTurns::read_next(context, shown.path());
        context.defer(move |app| shown.set_visibility(DocumentVisibility::Shown, app));
    }

    /// Returns whether the document at `path` is the one that its group or its window shows.
    fn is_shown(&self, path: &Path) -> bool {
        self.area_of(path).and_then(|area| self.shown_in(area)).is_some_and(|shown| shown.path() == path)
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
        let shown = self.shown_in_groups();
        let document = self.documents.remove(index);
        let is_pinned = document.is_pinned && (document.floating.is_some() || SettingsRegistry::get(context, &KEEP_PINNED_WHEN_FLOATING));
        let kept = document.floating.as_ref().filter(|_| self.floating_host() == FloatingHost::MainWindow).map(|floating| floating.id);
        let id = kept.unwrap_or_else(|| self.next_floating());
        self.forget_drawn(document.entry.path());
        self.documents.push(OpenDocument { is_pinned, is_preview: false, floating: Some(FloatingDocument { id, place }), ..document });
        self.arrangement += 1;
        self.close_empty_groups();
        self.follow_shown(&shown, context);
        context.notify();
        Ok(())
    }

    /// Gives the floating document at `path` its tab in the well back, in `group` or in the one with the focus, at the place `index` among the tabs there, or
    /// where a new tab goes (DOCWELL-070, DOCWELL-084). A tab stays on its side of the pinned ones. Nothing happens to a document that has a tab in the well.
    /// Which document is active does not change.
    ///
    /// # Errors
    ///
    /// Returns [`DocumentError::NotOpen`] when no document has this path.
    pub(crate) fn dock(
        &mut self,
        path: &Path,
        group: Option<DocumentGroupId>,
        index: Option<usize>,
        context: &mut Context<'_, Self>,
    ) -> Result<(), DocumentError> {
        let current = self.require(path)?;
        if !self.is_floating(path) {
            return Ok(());
        }
        let shown = self.shown_in_groups();
        let group = group.unwrap_or_else(|| self.focused_group());
        let document = self.documents.remove(current);
        let is_pinned = document.is_pinned && SettingsRegistry::get(context, &KEEP_PINNED_WHEN_FLOATING);
        let target = self.dock_index(group, is_pinned, index, context);
        if self.tab_list == Some(document.area()) {
            self.tab_list = None;
        }
        self.documents.insert(target, OpenDocument { is_pinned, group, floating: None, ..document });
        self.arrangement += 1;
        self.follow_shown(&shown, context);
        context.notify();
        Ok(())
    }

    /// Returns the place among the tabs of `group` that the floating document at `path` gets when it is docked there at `index`, or where a new tab goes.
    pub(crate) fn place_when_docked(&self, path: &Path, group: DocumentGroupId, index: Option<usize>, app: &App) -> usize {
        let is_pinned = self.is_pinned(path) && SettingsRegistry::get(app, &KEEP_PINNED_WHEN_FLOATING);
        self.dock_index(group, is_pinned, index, app) - self.span_of(group).start
    }

    /// Returns the tab index for a document that comes back into `group`, asked for at the place `index` there: a tab stays on its side of the pinned ones.
    fn dock_index(&self, group: DocumentGroupId, is_pinned: bool, index: Option<usize>, app: &App) -> usize {
        let pinned_end = self.pinned_end(group);
        let wanted = index.map(|place| self.span_of(group).start.saturating_add(place));
        match wanted {
            Some(place) if is_pinned => place.min(pinned_end),
            Some(place) => place.max(pinned_end).min(self.ordinary_end(group)),
            None if is_pinned => pinned_end,
            None => self.index_of_new_tab(group, app),
        }
    }

    /// Returns whether the group of the document at `path` can be parted along `axis`: it has several tabs, and no groups stand the other way (DOCWELL-078).
    pub(crate) fn can_part_group(&self, path: &Path, axis: SplitAxis) -> bool {
        self.groups.can_part_along(axis) && self.group_of(path).is_some_and(|group| self.span_of(group).len() > 1)
    }

    /// Parts the group of the document at `path`, which becomes the active one and stays there: the tab after it, or the one before it when it is the last,
    /// goes alone into a new group directly behind along `axis` (DOCWELL-079 to DOCWELL-081). A pinned tab stays pinned there, and a preview becomes an
    /// ordinary document.
    ///
    /// # Errors
    ///
    /// Returns [`DocumentError::NotOpen`] when no document has this path, [`DocumentError::Floats`] when it has no tab in the well,
    /// [`DocumentError::OnlyTabOfGroup`] when there is no other tab beside it, and [`DocumentError::GroupsStandOtherWay`] when several groups stand along the
    /// other axis.
    pub(crate) fn part_group(&mut self, path: &Path, axis: SplitAxis, context: &mut Context<'_, Self>) -> Result<(), DocumentError> {
        let (path, group) = self.require_group(path)?;
        let tabs: Vec<&Path> = self.tabs_in(DocumentArea::Group(group)).map(|tab| tab.entry.path()).collect();
        let index = tabs.iter().position(|tab| *tab == path).unwrap_or_default();
        let beside = tabs.get(index + 1).or_else(|| tabs.get(index.checked_sub(1)?)).map(|tab| tab.to_path_buf());
        let beside = beside.ok_or_else(|| DocumentError::OnlyTabOfGroup { path: path.display().to_string() })?;
        let shown = self.shown_in_groups();
        let added = self.groups.part(group, axis).ok_or(DocumentError::GroupsStandOtherWay)?;
        self.move_into(added, |document| document.entry.path() == beside);
        self.forget_drawn(&beside);
        self.follow_shown(&shown, context);
        self.make_active(path, DocumentFocus::Moves, context);
        Ok(())
    }

    /// Returns whether a group stands after that of the document at `path`, or before it when `is_forward` is false.
    pub(crate) fn has_neighbor_group(&self, path: &Path, is_forward: bool) -> bool {
        self.group_of(path).is_some_and(|group| self.groups.neighbor(group, is_forward).is_some())
    }

    /// Moves the tab of the document at `path`, or all tabs of its group as `moved` says, into the group after it, or before it when `is_forward` is false:
    /// first behind the pinned ones there, with this document active (DOCWELL-082). A group that is left without a tab goes (DOCWELL-083).
    ///
    /// # Errors
    ///
    /// Returns [`DocumentError::NotOpen`] when no document has this path, [`DocumentError::Floats`] when it has no tab in the well, and
    /// [`DocumentError::NoNeighborGroup`] when no group stands there.
    pub(crate) fn move_to_neighbor_group(
        &mut self,
        path: &Path,
        moved: MovedTabs,
        is_forward: bool,
        context: &mut Context<'_, Self>,
    ) -> Result<(), DocumentError> {
        let (path, group) = self.require_group(path)?;
        let target = self.groups.neighbor(group, is_forward).ok_or(DocumentError::NoNeighborGroup)?;
        let shown = self.shown_in_groups();
        match moved {
            MovedTabs::One => self.move_into(target, |document| document.entry.path() == path),
            MovedTabs::WholeGroup => self.move_into(target, |document| document.floating.is_none() && document.group == group),
        }
        self.forget_drawn(&path);
        self.close_empty_groups();
        // The document that moves is shown before and after, perhaps with another one in front in between.
        self.recent.retain(|recent| *recent != path);
        self.recent.insert(0, path.clone());
        self.follow_shown(&shown, context);
        self.make_active(path, DocumentFocus::Moves, context);
        Ok(())
    }

    /// Moves the documents that `is_moved` holds for into `group`: the pinned ones behind the pinned ones there, and the others right after these, in their
    /// order. None of them is the preview any more.
    fn move_into(&mut self, group: DocumentGroupId, is_moved: impl Fn(&OpenDocument) -> bool) {
        let taken: Vec<OpenDocument> = self.documents.extract_if(.., |document| is_moved(document)).collect();
        let (pinned, others): (Vec<_>, Vec<_>) =
            taken.into_iter().map(|document| OpenDocument { group, is_preview: false, ..document }).partition(|document| document.is_pinned);
        for documents in [pinned, others] {
            let place = self.pinned_end(group);
            drop(self.documents.splice(place..place, documents));
        }
    }

    /// Returns the own path of the document at `path` and the group that has its tab, or an error when it is not open or floats.
    fn require_group(&self, path: &Path) -> Result<(PathBuf, DocumentGroupId), DocumentError> {
        let path = self.own_path(path)?;
        let group = self.group_of(&path).ok_or_else(|| DocumentError::Floats { path: path.display().to_string() })?;
        Ok((path, group))
    }

    /// Takes out the groups that have no tab any more, whose room the others get (DOCWELL-083). One group stays, whether it has a tab or not.
    fn close_empty_groups(&mut self) {
        let used: HashSet<DocumentGroupId> = self.documents.iter().filter(|document| document.floating.is_none()).map(|document| document.group).collect();
        self.groups.retain(|group| used.contains(&group));
        let groups = &self.groups;
        self.drawn.retain(|group, _| groups.index_of(*group).is_some());
        self.tab_list = self.tab_list.filter(|area| match area {
            DocumentArea::Group(group) => groups.index_of(*group).is_some(),
            DocumentArea::Floating(_) => true,
        });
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

    /// Takes the tab of the document at `path` out of what the strips drew last.
    fn forget_drawn(&mut self, path: &Path) {
        self.retain_drawn(|drawn| drawn != path);
    }

    /// Takes the tabs that `is_kept` does not hold for out of what the strips drew last.
    fn retain_drawn(&mut self, is_kept: impl Fn(&Path) -> bool) {
        for drawn in self.drawn.values_mut() {
            drawn.hidden.retain(|path| is_kept(path));
            for row in &mut drawn.rows {
                row.retain(|path| is_kept(path));
            }
            drawn.rows.retain(|row| !row.is_empty());
        }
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
                self.without_tab.push(Self::follow(document.entry.clone(), document.group, context));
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
        let followed = Self::follow(renewed, self.groups.first(), context);
        let mut open = self.documents.iter_mut().chain(&mut self.without_tab);
        let Some(document) = open.find(|document| document.entry.view().entity_id() == view) else { return };
        let from = document.entry.path().to_path_buf();
        document.take_place_of(OpenDocument { color, ..followed });
        self.rename_uses(&from, &to);
        self.arrangement += 1;
        context.emit(DocumentWellEvent::PathChanged { from, to });
        context.notify();
    }

    /// Takes in that the documents `closed` were just taken out, and tells it. When the active one is among them, the one active before it is active again;
    /// after one that was in the well, one of another group only when its group is empty, and one that floats only when the well is empty (DOCWELL-072,
    /// DOCWELL-083).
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
        let is_active = |document: &&OpenDocument| self.recent.first().is_some_and(|active| document.floating.is_none() && document.entry.path() == active);
        let left_group = closed.iter().find(is_active).map(|document| document.group);
        let groups_to_show = self.groups_that_lost_shown(closed);
        self.recent.retain(is_open);
        if let Some(group) = left_group {
            let next = self.recent.iter().position(|path| self.group_of(path) == Some(group));
            if let Some(next) = next.or_else(|| self.recent.iter().position(|path| self.group_of(path).is_some())) {
                let next = self.recent.remove(next);
                self.recent.insert(0, next);
            }
        }
        self.retain_drawn(|path| !paths.contains(path));
        self.close_empty_groups();
        self.tab_list = self.tab_list.filter(|area| self.tabs_in(*area).next().is_some());
        for entry in groups_to_show.into_iter().filter_map(|group| self.shown_in(DocumentArea::Group(group))) {
            Self::tell_shown(entry, context);
        }
        if was_active && let Some(next) = self.recent.first().cloned() {
            Self::request_focus(next, context);
            self.tell_active(DocumentVisibility::Shown, context);
        }
        context.notify();
    }

    /// Returns the groups whose document in front is among `closed`, which were just taken out.
    fn groups_that_lost_shown(&self, closed: &[OpenDocument]) -> Vec<DocumentGroupId> {
        let with_group = |document: &'_ OpenDocument, is_closed| (document.entry.path().to_path_buf(), (document.group, is_closed));
        let is_docked = |document: &&OpenDocument| document.floating.is_none();
        let open = self.documents.iter().filter(is_docked).map(|document| with_group(document, false));
        let places: HashMap<PathBuf, (DocumentGroupId, bool)> =
            open.chain(closed.iter().filter(is_docked).map(|document| with_group(document, true))).collect();
        let mut seen = HashSet::new();
        let in_front = self.recent.iter().filter_map(|path| places.get(path)).filter(|(group, _)| seen.insert(*group));
        in_front.filter(|(_, is_closed)| *is_closed).map(|(group, _)| *group).collect()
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
        self.documents.insert(self.pinned_end(document.group), document);
        self.arrangement += 1;
        context.notify();
        Ok(())
    }

    /// Moves the tab of the document at `path` to `index` in the tab order of its group (DOCWELL-025). A tab never crosses the
    /// boundary between pinned and unpinned tabs: an unpinned tab stops at the first place after the pinned ones, and
    /// a pinned tab stays among them. No tab goes past the preview, and the preview is an ordinary document once it is moved (DOCWELL-051).
    ///
    /// # Errors
    ///
    /// Returns [`DocumentError::NotOpen`] when no document has this path, [`DocumentError::Floats`] when it has no tab in the well, and
    /// [`DocumentError::TabIndexOutOfRange`] when `index` is past the last tab.
    pub fn move_tab(&mut self, path: &Path, index: usize, context: &mut Context<'_, Self>) -> Result<(), DocumentError> {
        let current = self.require(path)?;
        let (_, group) = self.require_group(path)?;
        let span = self.span_of(group);
        if index >= span.len() {
            return Err(DocumentError::TabIndexOutOfRange { index, count: span.len() });
        }
        let document = self.documents.remove(current);
        let (wanted, pinned_end) = (span.start + index, self.pinned_end(group));
        let target = if document.is_pinned { wanted.min(pinned_end) } else { wanted.max(pinned_end).min(self.ordinary_end(group)) };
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

    /// Returns the paths of the tabs of `group` that did not fit in its tab strip when it was last drawn, in tab order.
    pub(crate) fn hidden_in(&self, group: DocumentGroupId) -> &[PathBuf] {
        self.drawn.get(&group).map(|drawn| drawn.hidden.as_slice()).unwrap_or_default()
    }

    /// Returns the paths of all tabs that did not fit in their tab strips when these were last drawn, group after group.
    fn hidden(&self) -> impl Iterator<Item = &PathBuf> + Clone {
        self.groups.ids().flat_map(|group| self.hidden_in(group))
    }

    /// Returns the group at whose tab strip the hint about the mouse wheel shows: the first one with hidden tabs, or else the first.
    pub(crate) fn overflow_hint_group(&self) -> DocumentGroupId {
        self.groups.ids().find(|group| !self.hidden_in(*group).is_empty()).unwrap_or_else(|| self.groups.first())
    }

    /// Returns whether a list of the open documents is open.
    pub const fn is_tab_list_open(&self) -> bool {
        self.tab_list.is_some()
    }

    /// Returns whose list of documents is open, if one is.
    pub(crate) const fn open_tab_list(&self) -> Option<DocumentArea> {
        self.tab_list
    }

    /// Opens the list of the documents that have a tab in the group with the focus, or closes it when it is open (DOCWELL-016, DOCWELL-033).
    ///
    /// # Errors
    ///
    /// Returns [`DocumentError::NoDocument`] when there is none.
    pub fn toggle_tab_list(&mut self, context: &mut Context<'_, Self>) -> Result<(), DocumentError> {
        self.toggle_tab_list_of(DocumentArea::Group(self.focused_group()), context)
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
        let hidden: HashSet<&Path> = self.hidden().map(PathBuf::as_path).collect();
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
                "isHidden": hidden.contains(document.entry.path()),
                "group": document.floating.is_none().then(|| self.groups.index_of(document.group)).flatten(),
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
            "shownInWell": self.shown_in_well().map(|entry| entry.path().to_string_lossy()),
            "groupDirection": self.groups.axis().map(|axis| match axis { SplitAxis::Row => "side-by-side", SplitAxis::Column => "one-above-the-other" }),
            "groups": self.groups_state(),
            "pinned": self.documents.iter().filter(|document| document.is_pinned).map(|document| document.entry.path().to_string_lossy()).collect::<Vec<_>>(),
            "tabMenu": active.map(|path| menu_rows_state(&document_tab_menu(self, path, app), app)),
            "tabLayout": Self::tab_layout(app).name(),
            "rows": self.groups.ids().flat_map(|group| self.drawn_rows_in(group)).map(|row| path_texts(row)).collect::<Vec<_>>(),
            "hidden": self.hidden().map(|path| path.to_string_lossy()).collect::<Vec<_>>(),
            "isOverflowHintShown": self.is_overflow_hint_shown(),
            "tabList": {
                "isOpen": self.is_tab_list_open(),
                "entries": self.tab_list_entries(self.tab_list.unwrap_or(DocumentArea::Group(self.focused_group())), app).into_iter().map(|tab| json!({
                    "path": tab.entry.path().to_string_lossy(),
                    "title": tab.entry.title(app).as_ref(),
                    "isDirty": tab.entry.shows_unsaved_text(app),
                    "isActive": is_active(tab.entry),
                })).collect::<Vec<_>>(),
            },
        })
    }

    /// Returns the groups as automation shows them (DOCWELL-085).
    fn groups_state(&self) -> Vec<Value> {
        let focused = self.focused_group();
        let state_of = |group| {
            let area = DocumentArea::Group(group);
            json!({
                "documents": self.tabs_in(area).map(|tab| tab.entry.path().to_string_lossy()).collect::<Vec<_>>(),
                "shown": self.shown_in(area).map(|entry| entry.path().to_string_lossy()),
                "hasFocus": group == focused,
                "share": self.groups.share(group),
            })
        };
        self.groups.ids().map(state_of).collect()
    }

    /// Records how the tab strip of `group` drew its tabs: its `rows` of paths and the `hidden` ones. The first time the tabs
    /// do not fit in one row, the hint about the mouse wheel shows (DOCWELL-037). A second row is no sign of that: the pinned tabs can have a row of their own,
    /// and whoever chose several rows knows about the wheel. While the wheel does not do that, there is nothing to hint at (DOCWELL-062).
    pub(crate) fn set_drawn_tabs(&mut self, group: DocumentGroupId, rows: Vec<Vec<PathBuf>>, hidden: Vec<PathBuf>, context: &mut Context<'_, Self>) {
        let drawn = DrawnTabs { rows, hidden };
        if self.groups.index_of(group).is_none() || self.drawn.get(&group) == Some(&drawn) {
            return;
        }
        if !drawn.hidden.is_empty() && self.overflow_hint == OverflowHint::NotShown && SettingsRegistry::get(context, &MOUSE_WHEEL_TOGGLES_MULTIPLE_ROWS) {
            self.overflow_hint = OverflowHint::Showing;
        }
        self.drawn.insert(group, drawn);
        context.notify();
    }

    /// Brings the hidden tab of the document at `path` into the strip: it takes the place just before the overflow
    /// point, and the least recently used unpinned tab that is shown moves past that point instead (DOCWELL-033,
    /// DOCWELL-036). With a row of their own, a hidden pinned tab does the same in that row. A shown tab, a pinned tab without such a row, and a tab with no
    /// other of its kind to displace stay where they are.
    pub(crate) fn bring_into_view(&mut self, path: &Path, context: &mut Context<'_, Self>) {
        let Some(group) = self.group_of(path) else { return };
        let mut hidden_paths = self.hidden_in(group).to_vec();
        let is_pinned = self.is_pinned(path);
        let is_hidden = hidden_paths.iter().any(|hidden| hidden == path);
        if !is_hidden || (is_pinned && !SettingsRegistry::get(context, &PINNED_TABS_HAVE_THEIR_OWN_ROW)) {
            return;
        }
        let can_be_displaced = |recent: &&PathBuf| {
            let is_of_the_kind = self.group_of(recent) == Some(group) && self.is_pinned(recent) == is_pinned && !self.is_preview(recent);
            recent.as_path() != path && is_of_the_kind && !hidden_paths.contains(recent)
        };
        let Some(displaced) = self.recent.iter().rev().find(can_be_displaced).cloned() else { return };
        let span = self.span_of(group);
        let behind = self.documents.split_off(span.end);
        let own = self.documents.split_off(span.start);
        let (pinned, unpinned): (Vec<OpenDocument>, Vec<OpenDocument>) = own.into_iter().partition(|document| document.is_pinned);
        let (kept, changed) = if is_pinned { (unpinned, pinned) } else { (pinned, unpinned) };
        let (mut shown, mut hidden): (Vec<OpenDocument>, Vec<OpenDocument>) =
            changed.into_iter().partition(|document| !hidden_paths.iter().any(|hidden_path| hidden_path == document.entry.path()));
        let take = |documents: &mut Vec<OpenDocument>, wanted: &Path| {
            documents.iter().position(|document| document.entry.path() == wanted).map(|index| documents.remove(index))
        };
        let brought = take(&mut hidden, path);
        let moved_out = take(&mut shown, &displaced);
        let reordered: Vec<OpenDocument> = shown.into_iter().chain(brought).chain(moved_out).chain(hidden).collect();
        let (first, last) = if is_pinned { (reordered, kept) } else { (kept, reordered) };
        self.documents.extend(first.into_iter().chain(last).chain(behind));
        self.put_preview_last();
        hidden_paths.retain(|hidden_path| hidden_path != path);
        // It is the first hidden tab of its kind now, and the hidden pinned tabs come before the hidden unpinned ones.
        let hidden_index = if is_pinned { 0 } else { hidden_paths.iter().take_while(|hidden_path| self.is_pinned(hidden_path)).count() };
        hidden_paths.insert(hidden_index, displaced);
        self.drawn.entry(group).or_default().hidden = hidden_paths;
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

    /// Returns the rows of tabs as the tab strip of `group` last drew them, each with the paths of its tabs.
    pub(crate) fn drawn_rows_in(&self, group: DocumentGroupId) -> &[Vec<PathBuf>] {
        self.drawn.get(&group).map(|drawn| drawn.rows.as_slice()).unwrap_or_default()
    }

    /// Makes the document at `path` the active one, and asks the view to focus it unless the focus stays.
    fn make_active(&mut self, path: PathBuf, focus: DocumentFocus, context: &mut Context<'_, Self>) {
        let shown = self.shown_in_groups();
        self.recent.retain(|recent| *recent != path);
        self.recent.insert(0, path.clone());
        self.follow_shown(&shown, context);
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

    /// Returns the tab indexes that the tabs of `group` have, which stand together. For a group without tabs that is where they would be.
    fn span_of(&self, group: DocumentGroupId) -> Range<usize> {
        let place = self.groups.index_of(group);
        let docked = self.documents.iter().take_while(|document| document.floating.is_none());
        let start = docked.clone().take_while(|document| document.group != group && self.groups.index_of(document.group) < place).count();
        start..start + docked.skip(start).take_while(|document| document.group == group).count()
    }

    /// Returns the tab index after the pinned tabs of `group`; they come first in it.
    fn pinned_end(&self, group: DocumentGroupId) -> usize {
        let span = self.span_of(group);
        span.start + self.documents.get(span).unwrap_or_default().iter().take_while(|document| document.is_pinned).count()
    }

    /// Returns the tab index after the tabs of `group` that are not the preview; they come before it.
    fn ordinary_end(&self, group: DocumentGroupId) -> usize {
        let span = self.span_of(group);
        let has_preview = self.documents.get(span.clone()).unwrap_or_default().iter().any(|document| document.is_preview);
        span.end - usize::from(has_preview)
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
