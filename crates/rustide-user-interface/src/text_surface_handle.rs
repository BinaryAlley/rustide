//! The [`TextSurfaceHandle`] type.

use std::{fmt, ops::Range, rc::Rc, sync::Arc};

use gpui::{App, Context, Entity, EntityId, Subscription, WeakEntity};
use rustide_editor::{StructureProvider, TextMarks, ZoomLevel};
use rustide_text::{Bias, ByteOffset, LineIndex, TextSnapshot, TextVersion};
use rustide_text_search::SearchedParts;

use crate::{CornerBox, HintedDeclaration, MarkNote, MarkWords, ScrollPlace, TextMarkKind, TextSurface, TextSurfaceFocus, TypingReceiver};

/// A [`TextSurface`] as features hold it, whatever kind of view it is. It does not keep the view alive: after the document was closed, everything that reads
/// returns `None` and everything else does nothing.
#[derive(Clone)]
pub struct TextSurfaceHandle {
    /// The view.
    surface: Rc<dyn AnySurface>,
}

impl fmt::Debug for TextSurfaceHandle {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("TextSurfaceHandle").field("id", &self.id()).finish_non_exhaustive()
    }
}

impl TextSurfaceHandle {
    /// Creates the handle of `view`.
    pub fn new<V: TextSurface>(view: &Entity<V>) -> Self {
        Self { surface: Rc::new(view.downgrade()) }
    }

    /// Returns whether the view is still there.
    pub fn is_open(&self) -> bool {
        self.surface.is_open()
    }

    /// Returns what tells the surfaces apart, for maps of what a feature keeps for each.
    pub fn id(&self) -> EntityId {
        self.surface.id()
    }

    /// Calls `callback` after the view has changed, while the returned subscription is kept; `None` when the view is gone.
    pub fn observe(&self, app: &mut App, callback: Rc<dyn Fn(&mut App)>) -> Option<Subscription> {
        self.surface.observe(app, callback)
    }

    /// Returns the text as it is now ([`TextSurface::text_snapshot`]).
    pub fn text_snapshot(&self, app: &App) -> Option<TextSnapshot> {
        self.surface.text_snapshot(app)
    }

    /// Returns where `offset` of the text at `version` is now ([`TextSurface::map_offset`]).
    pub fn map_offset(&self, offset: ByteOffset, version: TextVersion, bias: Bias, app: &App) -> Option<ByteOffset> {
        self.surface.map_offset(offset, version, bias, app)
    }

    /// Returns what is selected at the main caret ([`TextSurface::selected_range`]).
    pub fn selected_range(&self, app: &App) -> Option<Range<ByteOffset>> {
        self.surface.selected_range(app)
    }

    /// Returns where the main caret is ([`TextSurface::caret`]).
    pub fn caret(&self, app: &App) -> Option<ByteOffset> {
        self.surface.caret(app)
    }

    /// Returns what is selected in each line of a selected rectangle ([`TextSurface::selected_rectangle`]).
    pub fn selected_rectangle(&self, app: &App) -> Option<Vec<Range<ByteOffset>>> {
        self.surface.selected_rectangle(app)
    }

    /// Returns what is selected without the places where that is nothing, as the parts to which a search is limited (QUICKFIND-034), or `None` when nothing is.
    /// With several carets it is what the main one selects.
    pub fn selected_parts(&self, app: &App) -> Option<SearchedParts> {
        let parts = SearchedParts::new(self.selected_rectangle(app).unwrap_or_else(|| self.selected_range(app).into_iter().collect()));
        Some(parts).filter(|selected| !selected.is_empty())
    }

    /// Returns how many carets there are ([`TextSurface::caret_count`]).
    pub fn caret_count(&self, app: &App) -> Option<usize> {
        self.surface.caret_count(app)
    }

    /// Returns how often the user has clicked into the text ([`TextSurface::click_count`]).
    pub fn click_count(&self, app: &App) -> Option<u64> {
        self.surface.click_count(app)
    }

    /// Returns what knows the structure of the text ([`TextSurface::structure_provider`]).
    pub fn structure_provider(&self, app: &App) -> Option<Arc<dyn StructureProvider>> {
        self.surface.structure_provider(app)
    }

    /// Returns the part of the text whose lines are in view ([`TextSurface::visible_range`]).
    pub fn visible_range(&self, app: &App) -> Option<Range<ByteOffset>> {
        self.surface.visible_range(app)
    }

    /// Returns how far the view is scrolled ([`TextSurface::scroll_place`]).
    pub fn scroll_place(&self, app: &App) -> Option<ScrollPlace> {
        self.surface.scroll_place(app)
    }

    /// Returns how large the text is drawn ([`TextSurface::zoom`]).
    pub fn zoom(&self, app: &App) -> Option<ZoomLevel> {
        self.surface.zoom(app)
    }

    /// Selects `range` and shows it ([`TextSurface::select_range`]).
    pub fn select_range(&self, range: Range<ByteOffset>, app: &mut App) {
        self.surface.select_range(range, app);
    }

    /// Scrolls to show `range` ([`TextSurface::show_range`]).
    pub fn show_range(&self, range: Range<ByteOffset>, app: &mut App) {
        self.surface.show_range(range, app);
    }

    /// Scrolls back to `place` ([`TextSurface::scroll_to_place`]).
    pub fn scroll_to_place(&self, place: ScrollPlace, app: &mut App) {
        self.surface.scroll_to_place(place, app);
    }

    /// Shows `marks` as those of `kind`, or takes these away ([`TextSurface::set_marks`]).
    pub fn set_marks(&self, kind: &'static TextMarkKind, marks: Option<TextMarks>, app: &mut App) {
        self.surface.set_marks(kind, marks, app);
    }

    /// Shows `words` with the marks of `kind`, or takes these away ([`TextSurface::set_mark_words`]).
    pub fn set_mark_words(&self, kind: &'static TextMarkKind, words: Option<MarkWords>, app: &mut App) {
        self.surface.set_mark_words(kind, words, app);
    }

    /// Puts `note` behind the line of the marks of `kind`, or takes the one there away ([`TextSurface::set_mark_note`]).
    pub fn set_mark_note(&self, kind: &'static TextMarkKind, note: Option<MarkNote>, app: &mut App) {
        self.surface.set_mark_note(kind, note, app);
    }

    /// Draws `area` as the part that a search is limited to, or takes the one there away ([`TextSurface::set_searched_area`]).
    pub fn set_searched_area(&self, area: Option<TextMarks>, app: &mut App) {
        self.surface.set_searched_area(area, app);
    }

    /// Puts `corner_box` over the corner, or takes the one there away ([`TextSurface::set_corner_box`]).
    pub fn set_corner_box(&self, corner_box: Option<CornerBox>, app: &mut App) {
        self.surface.set_corner_box(corner_box, app);
    }

    /// Gives what is typed in the text to `receiver`, or to the text again ([`TextSurface::set_typing_receiver`]).
    pub fn set_typing_receiver(&self, receiver: Option<Entity<TypingReceiver>>, app: &mut App) {
        self.surface.set_typing_receiver(receiver, app);
    }

    /// Returns the member with the hint above `line`, or the one that the caret is in ([`TextSurface::hinted_declaration`]).
    ///
    /// # Errors
    ///
    /// Returns that there is none, or that the text was closed.
    pub fn hinted_declaration(&self, line: Option<LineIndex>, app: &App) -> Result<HintedDeclaration, String> {
        self.surface.hinted_declaration(line, app)
    }

    /// Opens the box of the part `part` at the hint above `line` ([`TextSurface::open_hint_box`]).
    ///
    /// # Errors
    ///
    /// Returns that there is no such hint, or that the text was closed.
    pub fn open_hint_box(&self, line: LineIndex, part: &'static str, app: &mut App) -> Result<(), String> {
        self.surface.open_hint_box(line, part, app)
    }

    /// Gives the keyboard focus to `target` with the next drawing ([`TextSurface::focus`]).
    pub fn focus(&self, target: TextSurfaceFocus, app: &mut App) {
        self.surface.focus(target, app);
    }
}

/// Why nothing can be done with a view that is gone.
const CLOSED: &str = "The text was closed.";

/// What [`TextSurfaceHandle`] does, without the type of the view.
trait AnySurface {
    /// [`TextSurfaceHandle::is_open`].
    fn is_open(&self) -> bool;

    /// [`TextSurfaceHandle::id`].
    fn id(&self) -> EntityId;

    /// [`TextSurfaceHandle::observe`].
    fn observe(&self, app: &mut App, callback: Rc<dyn Fn(&mut App)>) -> Option<Subscription>;

    /// [`TextSurface::text_snapshot`].
    fn text_snapshot(&self, app: &App) -> Option<TextSnapshot>;

    /// [`TextSurface::map_offset`].
    fn map_offset(&self, offset: ByteOffset, version: TextVersion, bias: Bias, app: &App) -> Option<ByteOffset>;

    /// [`TextSurface::selected_range`].
    fn selected_range(&self, app: &App) -> Option<Range<ByteOffset>>;

    /// [`TextSurface::caret`].
    fn caret(&self, app: &App) -> Option<ByteOffset>;

    /// [`TextSurface::selected_rectangle`].
    fn selected_rectangle(&self, app: &App) -> Option<Vec<Range<ByteOffset>>>;

    /// [`TextSurface::caret_count`].
    fn caret_count(&self, app: &App) -> Option<usize>;

    /// [`TextSurface::click_count`].
    fn click_count(&self, app: &App) -> Option<u64>;

    /// [`TextSurface::structure_provider`].
    fn structure_provider(&self, app: &App) -> Option<Arc<dyn StructureProvider>>;

    /// [`TextSurface::visible_range`].
    fn visible_range(&self, app: &App) -> Option<Range<ByteOffset>>;

    /// [`TextSurface::scroll_place`].
    fn scroll_place(&self, app: &App) -> Option<ScrollPlace>;

    /// [`TextSurface::zoom`].
    fn zoom(&self, app: &App) -> Option<ZoomLevel>;

    /// [`TextSurface::select_range`].
    fn select_range(&self, range: Range<ByteOffset>, app: &mut App);

    /// [`TextSurface::show_range`].
    fn show_range(&self, range: Range<ByteOffset>, app: &mut App);

    /// [`TextSurface::scroll_to_place`].
    fn scroll_to_place(&self, place: ScrollPlace, app: &mut App);

    /// [`TextSurface::set_marks`].
    fn set_marks(&self, kind: &'static TextMarkKind, marks: Option<TextMarks>, app: &mut App);

    /// [`TextSurface::set_mark_words`].
    fn set_mark_words(&self, kind: &'static TextMarkKind, words: Option<MarkWords>, app: &mut App);

    /// [`TextSurface::set_mark_note`].
    fn set_mark_note(&self, kind: &'static TextMarkKind, note: Option<MarkNote>, app: &mut App);

    /// [`TextSurface::set_searched_area`].
    fn set_searched_area(&self, area: Option<TextMarks>, app: &mut App);

    /// [`TextSurface::set_corner_box`].
    fn set_corner_box(&self, corner_box: Option<CornerBox>, app: &mut App);

    /// [`TextSurface::set_typing_receiver`].
    fn set_typing_receiver(&self, receiver: Option<Entity<TypingReceiver>>, app: &mut App);

    /// [`TextSurface::hinted_declaration`].
    fn hinted_declaration(&self, line: Option<LineIndex>, app: &App) -> Result<HintedDeclaration, String>;

    /// [`TextSurface::open_hint_box`].
    fn open_hint_box(&self, line: LineIndex, part: &'static str, app: &mut App) -> Result<(), String>;

    /// [`TextSurface::focus`].
    fn focus(&self, target: TextSurfaceFocus, app: &mut App);
}

impl<V: TextSurface> AnySurface for WeakEntity<V> {
    fn is_open(&self) -> bool {
        self.upgrade().is_some()
    }

    fn id(&self) -> EntityId {
        self.entity_id()
    }

    fn observe(&self, app: &mut App, callback: Rc<dyn Fn(&mut App)>) -> Option<Subscription> {
        Some(app.observe(&self.upgrade()?, move |_, changed_app| callback(changed_app)))
    }

    fn text_snapshot(&self, app: &App) -> Option<TextSnapshot> {
        self.upgrade()?.read(app).text_snapshot()
    }

    fn map_offset(&self, offset: ByteOffset, version: TextVersion, bias: Bias, app: &App) -> Option<ByteOffset> {
        self.upgrade()?.read(app).map_offset(offset, version, bias)
    }

    fn selected_range(&self, app: &App) -> Option<Range<ByteOffset>> {
        self.upgrade()?.read(app).selected_range()
    }

    fn caret(&self, app: &App) -> Option<ByteOffset> {
        self.upgrade()?.read(app).caret()
    }

    fn selected_rectangle(&self, app: &App) -> Option<Vec<Range<ByteOffset>>> {
        self.upgrade()?.read(app).selected_rectangle()
    }

    fn caret_count(&self, app: &App) -> Option<usize> {
        Some(self.upgrade()?.read(app).caret_count())
    }

    fn click_count(&self, app: &App) -> Option<u64> {
        Some(self.upgrade()?.read(app).click_count())
    }

    fn structure_provider(&self, app: &App) -> Option<Arc<dyn StructureProvider>> {
        self.upgrade()?.read(app).structure_provider()
    }

    fn visible_range(&self, app: &App) -> Option<Range<ByteOffset>> {
        self.upgrade()?.read(app).visible_range()
    }

    fn scroll_place(&self, app: &App) -> Option<ScrollPlace> {
        Some(self.upgrade()?.read(app).scroll_place())
    }

    fn zoom(&self, app: &App) -> Option<ZoomLevel> {
        Some(self.upgrade()?.read(app).zoom())
    }

    fn select_range(&self, range: Range<ByteOffset>, app: &mut App) {
        change(self, app, |surface, context| surface.select_range(range, context));
    }

    fn show_range(&self, range: Range<ByteOffset>, app: &mut App) {
        change(self, app, |surface, context| surface.show_range(range, context));
    }

    fn scroll_to_place(&self, place: ScrollPlace, app: &mut App) {
        change(self, app, |surface, context| surface.scroll_to_place(place, context));
    }

    fn set_marks(&self, kind: &'static TextMarkKind, marks: Option<TextMarks>, app: &mut App) {
        change(self, app, |surface, context| surface.set_marks(kind, marks, context));
    }

    fn set_mark_words(&self, kind: &'static TextMarkKind, words: Option<MarkWords>, app: &mut App) {
        change(self, app, |surface, context| surface.set_mark_words(kind, words, context));
    }

    fn set_mark_note(&self, kind: &'static TextMarkKind, note: Option<MarkNote>, app: &mut App) {
        change(self, app, |surface, context| surface.set_mark_note(kind, note, context));
    }

    fn set_searched_area(&self, area: Option<TextMarks>, app: &mut App) {
        change(self, app, |surface, context| surface.set_searched_area(area, context));
    }

    fn set_corner_box(&self, corner_box: Option<CornerBox>, app: &mut App) {
        change(self, app, |surface, context| surface.set_corner_box(corner_box, context));
    }

    fn set_typing_receiver(&self, receiver: Option<Entity<TypingReceiver>>, app: &mut App) {
        change(self, app, |surface, context| surface.set_typing_receiver(receiver, context));
    }

    fn hinted_declaration(&self, line: Option<LineIndex>, app: &App) -> Result<HintedDeclaration, String> {
        self.upgrade().ok_or_else(|| CLOSED.to_owned())?.read(app).hinted_declaration(line)
    }

    fn open_hint_box(&self, line: LineIndex, part: &'static str, app: &mut App) -> Result<(), String> {
        self.upgrade().ok_or_else(|| CLOSED.to_owned())?.update(app, |surface, context| surface.open_hint_box(line, part, context))
    }

    fn focus(&self, target: TextSurfaceFocus, app: &mut App) {
        change(self, app, |surface, context| surface.focus(target, context));
    }
}

/// Does `work` with `view` if it is still there.
fn change<V: TextSurface>(view: &WeakEntity<V>, app: &mut App, work: impl FnOnce(&mut V, &mut Context<'_, V>)) {
    if let Some(open) = view.upgrade() {
        open.update(app, work);
    }
}
