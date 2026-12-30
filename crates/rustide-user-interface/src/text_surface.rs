//! The [`TextSurface`] trait.

use std::{ops::Range, sync::Arc};

use gpui::{Context, Entity, Focusable, Render};
use rustide_editor::{StructureProvider, TextMarks, ZoomLevel};
use rustide_text::{Bias, ByteOffset, LineIndex, TextSnapshot, TextVersion};

use crate::{CornerBox, HintedDeclaration, MarkNote, MarkWords, ScrollPlace, TextMarkKind, TextSurfaceFocus, TypingReceiver};

/// A view that shows a text which features can mark, select in and put a box over, such as the text editor.
///
/// **What a feature provides:** marks by kind ([`Self::set_marks`]), and at most one box ([`Self::set_corner_box`]).
///
/// **What it gets:** the text, the selection, what is in view, and a way to each place. It is told of changes with [`crate::TextSurfaceHandle::observe`]: after
/// edits, movements of the caret, scrolling and a change of size, once for all that happened together, and also when nothing it cares about changed. So it
/// compares the version of [`Self::text_snapshot`], [`Self::selected_range`] and [`Self::visible_range`] with what it saw last.
///
/// **What it may rely on:**
///
/// - Marks move with edits at once and by themselves. The feature replaces them when it has newer ones, and need not hurry.
/// - Marks of a version that the text does not know are not drawn, and a view that begins with a new text takes all marks away.
/// - What a mark looks like is all in its kind ([`TextMarkKind`]). Every view draws the fill and the border. The color of the text over a mark and the icon in
///   the margin are drawn by the text editor; a view that colors no text or has no such margin, such as the Output window, leaves them out. So it is with the
///   words that a feature gives its marks ([`Self::set_mark_words`]).
/// - Only marks in view are looked up for drawing. Those of the scroll bar are worked out again only when the marks, the text, the collapsed regions or the
///   height change, in a time that grows with the height of the bar and not with the number of marks. For that, after an edit that deleted or replaced very
///   many marks one by one, the bar may leave some of the others out until there are newer ones ([`TextMarks::first_from`]).
/// - None of these functions edits the text, reads a file or waits (AGENTS.md rule 24). Editing will not come through this trait: some texts cannot be changed,
///   such as that of the Output window. Changing an open document belongs to [`crate::DocumentEntry`], beside [`crate::DocumentEntry::take_steps`], with its
///   check of access.
/// - All of them work without a window. Nothing is in view then, and a place to show is shown once the text is drawn.
///
/// **What it must not do:** call these functions while the view is being updated or drawn, or report caret movements of its own to
/// [`crate::NavigationService`].
///
/// A document can be closed to agents, so a feature gets the surface from [`crate::DocumentEntry::text_surface`], which checks that. It takes a new one each
/// time a command runs, and keeps one only for what belongs to the user, such as an open box.
pub trait TextSurface: Render + Focusable {
    /// Returns the text as it is now, or `None` while there is none, such as while a file loads.
    fn text_snapshot(&self) -> Option<TextSnapshot>;

    /// Returns where `offset` of the text at `version` is now, or `None` when the text does not know that version. `bias` says to which side of text that was
    /// put in right there it keeps.
    fn map_offset(&self, offset: ByteOffset, version: TextVersion, bias: Bias) -> Option<ByteOffset>;

    /// Returns what is selected at the main caret, which is empty when nothing is.
    fn selected_range(&self) -> Option<Range<ByteOffset>>;

    /// Returns where the main caret is, which is one end of [`Self::selected_range`].
    fn caret(&self) -> Option<ByteOffset> {
        self.selected_range().map(|selected| selected.end)
    }

    /// Returns what is selected in each line of the rectangle that is selected, or `None` when the selection is none, as in a view that cannot select one.
    fn selected_rectangle(&self) -> Option<Vec<Range<ByteOffset>>> {
        None
    }

    /// Returns how many carets there are, also in a selected rectangle, which has one in each line. A view without several has one.
    fn caret_count(&self) -> usize {
        1
    }

    /// Returns how often the user has pressed a button of the pointer in the text, which tells a click from a movement of the caret with the keys.
    fn click_count(&self) -> u64 {
        0
    }

    /// Returns what knows the structure of the text, such as its declarations, or `None` when nothing does, as in plain text.
    fn structure_provider(&self) -> Option<Arc<dyn StructureProvider>> {
        None
    }

    /// Returns the part of the text whose lines are in view, or `None` before the first drawing.
    fn visible_range(&self) -> Option<Range<ByteOffset>>;

    /// Makes `range` the only selection, with the caret at its end, opens the collapsed regions that hide it and shows it as [`Self::show_range`] does.
    ///
    /// It counts as a single movement of the caret by the user, and the surface reports it to the navigation history as it reports a click: a place that is far
    /// enough away is a jump (NAVHIST-020). The feature does not report it as well. [`Self::show_range`] and [`Self::scroll_to_place`] leave the caret and are
    /// no movement. [`crate::DocumentView::select_range`] is another thing: it reports nothing, because the history itself uses it to go back.
    fn select_range(&mut self, range: Range<ByteOffset>, context: &mut Context<'_, Self>);

    /// Scrolls no further than it takes to show `range`, and so that the box does not lie over it. The caret stays, and collapsed regions stay collapsed: the
    /// line that stands for the region is shown instead.
    fn show_range(&mut self, range: Range<ByteOffset>, context: &mut Context<'_, Self>);

    /// Returns how far the view is scrolled, for [`Self::scroll_to_place`].
    fn scroll_place(&self) -> ScrollPlace;

    /// Scrolls back to `place`, or to the end of a text that has become shorter.
    fn scroll_to_place(&mut self, place: ScrollPlace, context: &mut Context<'_, Self>);

    /// Shows `marks` as those of `kind`, in place of the ones before; `None` takes them away. This costs the same however many there are.
    fn set_marks(&mut self, kind: &'static TextMarkKind, marks: Option<TextMarks>, context: &mut Context<'_, Self>);

    /// Shows `words` with the marks that `kind` has now, in place of the ones before; `None` takes them away, and so does taking the marks away. The words are
    /// no part of the text: they move and widen nothing, cannot be selected, and go with their marks after an edit. A line that is collapsed shows none. Only
    /// marks in view are looked up for them, and nothing while no kind has words. A view that draws no words leaves them out (DEBUGRUN-042, DEBUGRUN-047).
    fn set_mark_words(&mut self, _kind: &'static TextMarkKind, _words: Option<MarkWords>, _context: &mut Context<'_, Self>) {}

    /// Puts `note` behind the line in which the marks that `kind` has now end, in place of the one before; `None` takes it away, and so does taking the marks
    /// away. A text shows one note at a time. A view that draws none leaves it out (DEBUGRUN-060).
    fn set_mark_note(&mut self, _kind: &'static TextMarkKind, _note: Option<MarkNote>, _context: &mut Context<'_, Self>) {}

    /// Draws the part of the text that a search is limited to (QUICKFIND-034, QUICKFIND-038) as `area`, in place of the one before; `None` takes it away. It
    /// moves with edits as marks do. Every line of it has a rectangle with a border, below the selection and all marks, and it has nothing in the scroll bar. A
    /// view that cannot limit a search has none.
    fn set_searched_area(&mut self, _area: Option<TextMarks>, _context: &mut Context<'_, Self>) {}

    /// Returns how large the text is drawn, which is as it is at first for a view without a zoom. The box over it may draw itself as large, and may ask for
    /// this while it is drawn itself, as the view is done by then. When the zoom changes, the box is drawn again with the text.
    fn zoom(&self) -> ZoomLevel {
        ZoomLevel::default()
    }

    /// Puts `corner_box` over the upper right corner of the text, left of the vertical scroll bar, or takes the one that is there away. The text does not move.
    /// There is one place, so another box replaces the one before.
    fn set_corner_box(&mut self, corner_box: Option<CornerBox>, context: &mut Context<'_, Self>);

    /// Gives what is typed while the text has the focus to `receiver` from the next drawing on, or to the text again without one. Commands and keys without a
    /// character go on as before. A view that does not do this has no incremental search (QUICKFIND-037).
    fn set_typing_receiver(&mut self, _receiver: Option<Entity<TypingReceiver>>, _context: &mut Context<'_, Self>) {}

    /// Returns the member whose reference hint is above `line`, or the innermost one with a hint that the caret is in ([`crate::HintParts`]).
    ///
    /// # Errors
    ///
    /// Returns that there is none, as in a view without hints.
    fn hinted_declaration(&self, _line: Option<LineIndex>) -> Result<HintedDeclaration, String> {
        Err("This text has no reference hints.".to_owned())
    }

    /// Opens the box of the part `part` at the hint above `line` with the next drawing, in place of any other box of a hint ([`crate::HintParts`]).
    ///
    /// # Errors
    ///
    /// Returns that there is no such hint, as in a view without hints.
    fn open_hint_box(&mut self, _line: LineIndex, _part: &'static str, _context: &mut Context<'_, Self>) -> Result<(), String> {
        Err("This text has no reference hints.".to_owned())
    }

    /// Gives the keyboard focus to `target` with the next drawing.
    fn focus(&mut self, target: TextSurfaceFocus, context: &mut Context<'_, Self>);
}
