//! The [`TextWithNotes`] type and the margin with text beside the lines (GITLINK-040, GITLINK-041, GITLINK-043, GITLINK-044).

use std::{cell::Cell, fmt, ops::Range, path::PathBuf, rc::Rc, sync::Arc};

use gpui::{
    AnyElement, AnyView, App, AppContext as _, Bounds, ContentMask, Context, Entity, Font, InteractiveElement as _, IntoElement as _, MouseButton,
    ParentElement as _, Pixels, Point, SharedString, StatefulInteractiveElement as _, Styled as _, Task, TextAlign, TextRun, Window, div, fill, px, size,
};
use rustide_commands::MenuItem;
use rustide_editor::EditorModel;
use rustide_platform::PathDestination;
use rustide_text::{ComparedSide, LineIndex};
use rustide_theme::{ThemeColor, ThemeColors, ThemeMetrics};
use rustide_user_interface::{FileAccess, to_color};
use rustide_workspace::TextFile;

use crate::{
    EditorView, compared_editor::ComparedRole, comparison_access::LookedAt, editor_frame::FrameRow, editor_navigation::NavigationReport,
    editor_painter::EditorPaint, editor_view::PlaceToShow,
};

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
/// can look for their notes first. What the notes do for the pointer the feature says once with [`EditorView::set_margin_note_actions`]; without that, a press
/// beside a line is one in the margin.
///
/// It may rely on this: only the notes of the rows on the screen are looked at, so that scrolling costs the same with a hundred thousand notes as with ten, and
/// handing them in costs no more than a drawing. Whoever has the notes in the background makes them there.
///
/// For an agent the text counts as closed until `destination` says that the path leads to a file that is open to it. Its commands look at the disk anew first
/// and copy nothing when the path leads to a closed file by then (COMPARE-105). When the feature has read the file again, it says where the path led then with
/// [`EditorView::set_noted_destination`].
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

/// Does what a click on the link of the note that begins at a line, from 0, stands for.
pub type NoteLinkAction = Rc<dyn Fn(usize, &mut App)>;

/// Returns the tooltip of the note that begins at a line, from 0.
pub type NoteTooltip = Rc<dyn Fn(usize, &mut App) -> AnyView>;

/// Returns the rows of the menu of the note that begins at a line, from 0.
pub type NoteMenu = Rc<dyn Fn(usize, &App) -> Vec<MenuItem>>;

/// What the notes of a [`TextWithNotes`] do for the pointer. Each gets the first line of the note, from 0, by which the feature finds it.
#[derive(Clone)]
pub struct MarginNoteActions {
    /// Does what a click on the link of the note stands for. The editor can be read and changed then.
    pub open_link: NoteLinkAction,
    /// Returns the tooltip of the note, when the pointer has rested on it. It may go on looking for what it says while it shows.
    pub tooltip: NoteTooltip,
    /// Returns the rows of the menu that the right button opens beside the note.
    pub menu: NoteMenu,
}

impl fmt::Debug for MarginNoteActions {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("MarginNoteActions").finish_non_exhaustive()
    }
}

/// The part of a note that is in view.
struct NoteInView<'notes> {
    /// The note.
    note: &'notes MarginNote,
    /// Its number from the top.
    number: usize,
    /// The top of its first row in view.
    top: f32,
    /// The top of its last row in view.
    last_top: f32,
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

impl NoteFill {
    /// Returns the colors of the ground, the words and the link.
    const fn colors(self, colors: &ThemeColors) -> [ThemeColor; 3] {
        match self {
            Self::Even => [colors.notes_margin_fill, colors.text_primary, colors.link_text],
            Self::Odd => [colors.notes_margin_other_fill, colors.text_primary, colors.link_text],
            Self::Caret => [colors.notes_margin_caret_fill, colors.notes_margin_caret_text, colors.notes_margin_caret_text],
        }
    }
}

impl TextWithNotes {
    /// Creates the editor.
    pub fn create(self, app: &mut App) -> Entity<EditorView> {
        let role = ComparedRole::beside_notes(Rc::new(Cell::new(ComparedSide::Left)));
        let editor = EditorView::open_compared_text(self.path, self.text.into(), role, app);
        editor.update(app, |view, _| {
            view.destination = self.destination;
            view.margin_notes = Some(Arc::from([]));
        });
        editor
    }
}

/// Only the editor of a [`TextWithNotes`] is ever looked at so.
impl LookedAt for EditorView {
    const REPLACED: &'static str = "Another tab is shown by now, so nothing was done.";

    fn look_for_command(&mut self, context: &Context<'_, Self>) -> Task<()> {
        let path = self.file_path().to_path_buf();
        let is_closed = FileAccess::now(context).check(&path, None).is_err();
        let Some(role) = self.embedding.compared_role_mut().filter(|_| !is_closed) else { return Task::ready(()) };
        role.look_count = role.look_count.saturating_add(1);
        let number = role.look_count;
        let finding = context.background_spawn(async move { PathDestination::of(&path) });
        context.spawn(async move |view, task_context| {
            let destination = finding.await;
            let kept = view.update(task_context, |this, _| {
                // An older look that ends last replaces nothing that a newer one found.
                if let Some(ended) = this.embedding.compared_role_mut().filter(|known| known.newest_look < number) {
                    ended.newest_look = number;
                    this.destination = Some(destination);
                }
            });
            if let Err(error) = kept {
                tracing::debug!(%error, "a text with notes closed before its path was followed");
            }
        })
    }

    fn check_open(&self, app: &App) -> Result<(), String> {
        self.check_text_may_be_taken(app)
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

    /// Lets the notes of a [`TextWithNotes`] do what `actions` says for the pointer. In another editor this does nothing.
    pub fn set_margin_note_actions(&mut self, actions: MarginNoteActions) {
        if self.margin_notes.is_some() {
            self.margin_note_actions = Some(actions);
        }
    }

    /// Notes that the path of a [`TextWithNotes`] was found to lead to `destination` when the file was read again. In another editor this does nothing.
    pub fn set_noted_destination(&mut self, destination: PathDestination) {
        if self.margin_notes.is_some() {
            self.destination = Some(destination);
        }
    }

    /// Shows `text` in place of the text of a [`TextWithNotes`], without notes and with the caret in the same line. In another editor this does nothing.
    pub fn take_text_with_notes(&mut self, text: TextFile, context: &mut Context<'_, Self>) {
        if self.margin_notes.is_none() {
            return;
        }
        self.margin_notes = Some(Arc::from([]));
        let caret = self.model().map(|model| model.snapshot().position_of(model.selection().head));
        self.finish_load(Ok(text.into()), context);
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

    /// Returns an invisible element over each note in view, which takes the pointer for the feature that has written the notes, with one over its link
    /// (GITLINK-043). There are as many as notes in view, however many the text has.
    pub(crate) fn render_margin_notes(&self, paint: &EditorPaint, window: &Window, context: &mut Context<'_, Self>) -> Vec<AnyElement> {
        let (Some(actions), Some(margin)) = (&self.margin_note_actions, &paint.notes_margin) else { return Vec::new() };
        let geometry = &paint.geometry;
        let draw = |shown: NoteInView<'_>| {
            let line = shown.note.lines.start;
            let number = line.saturating_add(1);
            let (tooltip, menu) = (Rc::clone(&actions.tooltip), Rc::clone(&actions.menu));
            let press = context.listener(move |view: &mut Self, event: &gpui::MouseDownEvent, press_window: &mut Window, press_context| {
                press_context.stop_propagation();
                press_window.focus(&view.focus_handle, press_context);
                view.take_keyboard(press_context);
                let rows = Rc::clone(&menu);
                Self::defer_open_context_menu(move |app| rows(line, app), event.position, press_window, press_context);
            });
            div()
                .id(("editor-margin-note", line))
                .debug_selector(move || format!("editor-margin-note-{number}"))
                .absolute()
                .left_0()
                .top(px(shown.top))
                .w(px(geometry.indicator_left))
                .h(px(shown.last_top - shown.top + geometry.line_height))
                .tooltip(move |_, app| tooltip(line, app))
                .on_mouse_down(MouseButton::Right, press)
                .children(margin.render_link(&shown, actions, paint, window))
                .into_any_element()
        };
        margin.notes_in_view(&paint.frame.rows).into_iter().map(draw).collect()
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

    /// Returns the notes beside `rows`, from the top.
    fn notes_in_view(&self, rows: &[FrameRow]) -> Vec<NoteInView<'_>> {
        let mut shown: Vec<NoteInView<'_>> = Vec::new();
        for row in rows.iter().filter(|row| !row.is_folded) {
            let Some((number, note)) = row.number.checked_sub(1).and_then(|line| self.note_of(line)) else { continue };
            match shown.last_mut() {
                Some(last) if last.number == number => last.last_top = row.top,
                Some(_) | None => shown.push(NoteInView { note, number, top: row.top, last_top: row.top }),
            }
        }
        shown
    }

    /// Returns the invisible element over the link of `shown`, or `None` when it has none or its first line is not in view. The link is underlined under the
    /// pointer.
    fn render_link(&self, shown: &NoteInView<'_>, actions: &MarginNoteActions, paint: &EditorPaint, window: &Window) -> Option<AnyElement> {
        let (note, line) = (shown.note, shown.note.lines.start);
        let first_row = paint.frame.rows.iter().find(|row| !row.is_folded && row.number == line.saturating_add(1))?;
        if note.link.is_empty() {
            return None;
        }
        let [_, _, color] = self.fill_of(shown.number, note).colors(&paint.colors);
        let open = Rc::clone(&actions.open_link);
        let target = div()
            .debug_selector(move || format!("editor-margin-link-{}", line.saturating_add(1)))
            .absolute()
            .left(px(self.gap))
            .top(px(first_row.top - shown.top))
            .w(width_of(&note.link, paint, window))
            .h(px(paint.geometry.line_height))
            .cursor_pointer()
            .hover(|style| style.border_b_1().border_color(to_color(color)))
            .on_mouse_down(MouseButton::Left, move |_, _, app| {
                app.stop_propagation();
                let opened = Rc::clone(&open);
                app.defer(move |later_app| opened(line, later_app));
            });
        Some(target.into_any_element())
    }

    /// Paints what is beside `line`, whose row has its top left corner at `origin`.
    pub(crate) fn paint_row(&self, line: LineIndex, origin: Point<Pixels>, paint: &EditorPaint, window: &mut Window, app: &mut App) {
        let Some((number, note)) = self.note_of(line.get()) else { return };
        let geometry = &paint.geometry;
        let [ground, words_color, link_color] = self.fill_of(number, note).colors(&paint.colors);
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
