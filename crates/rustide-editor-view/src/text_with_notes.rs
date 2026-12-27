//! The [`TextWithNotes`] type and the margin with text beside the lines (GITLINK-040, GITLINK-041, GITLINK-044).

use std::{cell::Cell, ops::Range, path::PathBuf, rc::Rc, sync::Arc};

use gpui::{App, Bounds, ContentMask, Context, Entity, Font, Pixels, Point, SharedString, TextAlign, TextRun, Window, fill, px, size};
use rustide_editor::EditorModel;
use rustide_platform::PathDestination;
use rustide_text::{ComparedSide, LineIndex};
use rustide_theme::{ThemeColor, ThemeMetrics};
use rustide_user_interface::to_color;
use rustide_workspace::TextFile;

use crate::{EditorView, compared_editor::ComparedRole, editor_navigation::NavigationReport, editor_painter::EditorPaint, editor_view::PlaceToShow};

/// A text that nobody can change, with a margin left of everything else in which a feature writes notes beside the lines, such as who changed them last.
///
/// # The contract
///
/// A feature provides the text, which it has read in the background, the path of the file that it is of, whose extension tells the language, and where that
/// path leads. [`Self::create`] makes the editor and opens no tab: the feature draws the editor inside its own document view and returns it from
/// [`rustide_user_interface::DocumentView::held_view`]. It hands in the notes with [`EditorView::set_margin_notes`] as often as it likes, as it finds them, and
/// another text with [`EditorView::take_text_with_notes`]. The notes are [`MarginNote`]s: each is for lines that follow each other, and they are in the order
/// of the lines and do not overlap. Lines without a note stay empty.
///
/// It gets in return: the editor with colors, search, selection and copying, and every command that moves in the active document while its tab is the active
/// one, but no change marks, reference counts, breakpoints or language service, because the lines need not be those of the file. The margin has the width that
/// the theme gives it and grows with the zoom. A note is written once, beside its first line, and fills the margin beside all of its lines; notes that follow
/// each other have two fills in turn, and the one with the caret's line a third. [`EditorView::shown_lines`] tells which lines are in view, so that the feature
/// can look for their notes first.
///
/// It may rely on this: only the notes of the rows on the screen are looked at, so that scrolling costs the same with a hundred thousand notes as with ten, and
/// handing them in costs no more than a drawing. Whoever has the notes in the background makes them there.
///
/// For an agent the text counts as closed until `destination` says that the path leads to a file that is open to it.
#[derive(Debug)]
pub struct TextWithNotes {
    /// The full path of the file.
    pub path: PathBuf,
    /// The text.
    pub text: TextFile,
    /// Where the path was found to lead, or `None` while nobody has looked.
    pub destination: Option<PathDestination>,
}

/// What the margin says beside lines that follow each other.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarginNote {
    /// The lines, from 0.
    pub lines: Range<usize>,
    /// What is written first, in the color of a link, such as the id of a commit. It can be empty.
    pub link: SharedString,
    /// What follows it, cut off where the room ends.
    pub text: SharedString,
    /// What is written at the right edge, such as a date. It can be empty.
    pub end: SharedString,
}

/// The margin as it is painted.
pub(crate) struct NotesMargin {
    /// The notes.
    notes: Arc<[MarginNote]>,
    /// The line of the caret, from 0.
    caret_line: usize,
    /// The distance between the texts of a note and around them, at the zoom.
    gap: f32,
}

/// How a note is filled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NoteFill {
    /// The first of the two fills in turn.
    Even,
    /// The second of them.
    Odd,
    /// The caret is beside it.
    Caret,
}

impl TextWithNotes {
    /// Creates the editor.
    pub fn create(self, app: &mut App) -> Entity<EditorView> {
        let role = ComparedRole::beside_notes(Rc::new(Cell::new(ComparedSide::Left)));
        let editor = EditorView::open_compared_text(self.path, self.text, role, app);
        editor.update(app, |view, _| {
            view.destination = self.destination;
            view.margin_notes = Some(Arc::from([]));
        });
        editor
    }
}

impl EditorView {
    /// Shows `notes` in the margin of a [`TextWithNotes`], in place of those that are there. In another editor this does nothing.
    pub fn set_margin_notes(&mut self, notes: Arc<[MarginNote]>, context: &mut Context<'_, Self>) {
        if self.margin_notes.is_some() {
            self.margin_notes = Some(notes);
            context.notify();
        }
    }

    /// Shows `text` in place of the text of a [`TextWithNotes`], without notes and with the caret in the same line. In another editor this does nothing.
    pub fn take_text_with_notes(&mut self, text: TextFile, context: &mut Context<'_, Self>) {
        if self.margin_notes.is_none() {
            return;
        }
        self.margin_notes = Some(Arc::from([]));
        let caret = self.model().map(|model| model.snapshot().position_of(model.selection().head));
        self.finish_load(Ok(text), context);
        if let Some(place) = caret {
            self.go_to_place(place..place, PlaceToShow::Caret, NavigationReport::Nothing, context);
        }
        context.notify();
    }

    /// Returns the lines that are in view, from 0. Before the text was drawn these are the first ones.
    pub fn shown_lines(&self) -> Range<usize> {
        let Some(model) = self.model() else { return 0..0 };
        let snapshot = model.snapshot();
        let shown = self.lines_in_view(model, &snapshot);
        snapshot.line_of(shown.start).get()..snapshot.line_of(shown.end).get().saturating_add(1)
    }

    /// Returns the margin as it is painted beside the text of `model`, if this editor has one.
    pub(crate) fn notes_margin(&self, model: &EditorModel, metrics: &ThemeMetrics, scale: f32) -> Option<NotesMargin> {
        let notes = Arc::clone(self.margin_notes.as_ref()?);
        Some(NotesMargin { notes, caret_line: model.caret_line().get(), gap: metrics.editor_notes_margin_gap.get() * scale })
    }
}

impl NotesMargin {
    /// Returns the note beside `line` and its number from the top.
    fn note_of(&self, line: usize) -> Option<(usize, &MarginNote)> {
        let number = self.notes.partition_point(|note| note.lines.end <= line);
        self.notes.get(number).filter(|note| note.lines.contains(&line)).map(|note| (number, note))
    }

    /// Returns how the note `number` is filled.
    fn fill_of(&self, number: usize, note: &MarginNote) -> NoteFill {
        if note.lines.contains(&self.caret_line) {
            NoteFill::Caret
        } else if number.is_multiple_of(2) {
            NoteFill::Even
        } else {
            NoteFill::Odd
        }
    }

    /// Paints what is beside `line`, whose row has its top left corner at `origin`.
    pub(crate) fn paint_row(&self, line: LineIndex, origin: Point<Pixels>, paint: &EditorPaint, window: &mut Window, app: &mut App) {
        let Some((number, note)) = self.note_of(line.get()) else { return };
        let (colors, geometry) = (&paint.colors, &paint.geometry);
        let (ground, words_color, link_color) = match self.fill_of(number, note) {
            NoteFill::Even => (colors.notes_margin_fill, colors.text_primary, colors.link_text),
            NoteFill::Odd => (colors.notes_margin_other_fill, colors.text_primary, colors.link_text),
            NoteFill::Caret => (colors.notes_margin_caret_fill, colors.notes_margin_caret_text, colors.notes_margin_caret_text),
        };
        let bounds = Bounds::new(origin, size(px(geometry.indicator_left), px(geometry.line_height)));
        window.paint_quad(fill(bounds, to_color(ground)));
        if note.lines.start != line.get() {
            return;
        }
        let end_width = width_of(&note.end, paint, window);
        let end_left = bounds.right() - px(self.gap) - end_width;
        let link_left = origin.x + px(self.gap);
        let link_width = width_of(&note.link, paint, window);
        let text_left = if note.link.is_empty() { link_left } else { link_left + link_width + px(self.gap) };
        let text_right = if note.end.is_empty() { bounds.right() } else { end_left } - px(self.gap);
        for (words, color, left, right) in [
            (&note.link, link_color, link_left, bounds.right()),
            (&note.text, words_color, text_left, text_right),
            (&note.end, words_color, end_left, bounds.right()),
        ] {
            let room = Bounds::from_corners(Point::new(left, origin.y), Point::new(right.max(left), bounds.bottom()));
            window.with_content_mask(Some(ContentMask { bounds: room }), |clipped| paint_words(words, color, room.origin, paint, clipped, app));
        }
    }
}

/// Returns how wide `words` are.
fn width_of(words: &SharedString, paint: &EditorPaint, window: &Window) -> Pixels {
    let (font, font_size) = &paint.hint_font;
    window.text_system().shape_line(words.clone(), *font_size, &[run_of(words, font, paint.colors.text_primary)], None).width
}

/// Paints `words` in `color` from `origin` on.
fn paint_words(words: &SharedString, color: ThemeColor, origin: Point<Pixels>, paint: &EditorPaint, window: &mut Window, app: &mut App) {
    if words.is_empty() {
        return;
    }
    let (font, font_size) = &paint.hint_font;
    let line = window.text_system().shape_line(words.clone(), *font_size, &[run_of(words, font, color)], None);
    if let Err(error) = line.paint(origin, px(paint.geometry.line_height), TextAlign::Left, None, window, app) {
        tracing::warn!(%error, "a note beside a line could not be painted");
    }
}
/// Returns `words` as one run of text in `font` and `color`.
fn run_of(words: &SharedString, font: &Font, color: ThemeColor) -> TextRun {
    TextRun { len: words.len(), font: font.clone(), color: to_color(color), background_color: None, underline: None, strikethrough: None }
}

#[cfg(test)]
#[path = "../tests/unit/text_with_notes.rs"]
mod tests;
