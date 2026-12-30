//! Painting an [`EditorFrame`]: margins, selection, text, structure guides, outlining marks, the caret and the
//! vertical scroll bar.

use std::{borrow::Cow, ops::Range, rc::Rc};

use gpui::{
    App, BorderStyle, Bounds, ContentMask, DispatchPhase, ElementInputHandler, Entity, FocusHandle, Font, Hsla, MouseMoveEvent, MouseUpEvent, PathBuilder,
    Pixels, SharedString, TextAlign, TextRun, UnderlineStyle, Window, fill, point, px, quad, size,
};
use rustide_text::LineIndex;
use rustide_theme::{ClassificationStyles, ThemeColor, ThemeColors, ThemeMetrics};
use rustide_user_interface::{ChangeMarkKind, ColoredMarks, MarkBorder, TypingReceiver, to_color};

use crate::{
    EditorView,
    change_tracking::{FrameChangeMark, ScrollBarChangeMark},
    comparison_frame::{ComparisonFrame, ComparisonMetrics},
    diagnostic_lines::{DiagnosticLine, paint_diagnostic_lines},
    diagnostic_marks::{DiagnosticMark, paint_diagnostic_marks},
    editor_frame::{CollapsedBox, EditorFrame, FrameOutline, FrameRectangle, FrameRow},
    editor_geometry::{EditorGeometry, mark_top, to_float, vertical_thumb},
    editor_marks::FrameLineBar,
    invisible_characters::InvisibleCharacterMarks,
    marked_blocks::{FrameBlock, HatchMetrics},
    scroll_arrows::VerticalArrows,
    text_pieces::runs_within,
    text_with_notes::NotesMargin,
};

/// Everything a frame needs to be painted.
pub(crate) struct EditorPaint {
    /// What to paint.
    pub(crate) frame: EditorFrame,
    /// What the comparison with another text adds to it, with its sizes at the zoom, while there is one (COMPARE-030).
    pub(crate) comparison: Option<(ComparisonFrame, ComparisonMetrics)>,
    /// The blocks that the feature marks in whose tab the text is, with the sizes of what is in their room (MERGEEDITOR-023).
    pub(crate) blocks: (Vec<FrameBlock>, HatchMetrics),
    /// Whether the vertical scroll bar is drawn.
    pub(crate) scroll_bar_presence: ScrollBarPresence,
    /// The margin with notes, while there is one (GITLINK-040).
    pub(crate) notes_margin: Option<NotesMargin>,
    /// Where its differences are in the vertical scroll bar, each from its top to its bottom, and the thickness of the border of these
    /// marks (COMPARE-039).
    pub(crate) difference_marks: (Rc<[Range<f32>]>, f32),
    /// The lines that stay at the top, over all of that (STICKY-010).
    pub(crate) sticky_lines: EditorFrame,
    /// The marks of characters that cannot be seen in each of these lines (INVISCHAR-034).
    pub(crate) sticky_invisible_characters: Vec<InvisibleCharacterMarks>,
    /// The thickness of the line below them.
    pub(crate) sticky_lines_border: f32,
    /// The lines of the part that a search is limited to (QUICKFIND-038).
    pub(crate) searched_area: Vec<FrameRectangle>,
    /// The marks behind the text, in the order in which they are painted.
    pub(crate) marks: Vec<ColoredMarks<FrameRectangle>>,
    /// The columns whose text has the color of a mark instead of its own, each with the number of its line, the later over the earlier (DEBUGRUN-040).
    pub(crate) text_colors: Vec<(usize, Range<usize>, ThemeColor)>,
    /// The columns whose text is faded, each with the number of its line, none over another (SYNTAX-090).
    pub(crate) faded: Vec<(usize, Range<usize>)>,
    /// The marks of characters that cannot be seen, and the order in which text is drawn.
    pub(crate) invisible_characters: InvisibleCharacterMarks,
    /// The wavy lines under errors, warnings and messages (DIAG-022).
    pub(crate) diagnostic_lines: Vec<DiagnosticLine>,
    /// The thickness of their stroke, at the zoom.
    pub(crate) diagnostic_line_thickness: f32,
    /// The marks of the lines with errors, warnings and messages at the right edge of the vertical scroll bar (DIAG-060).
    pub(crate) diagnostic_marks: Rc<[DiagnosticMark]>,
    /// The marks in the vertical scroll bar, from their top to their bottom, in the order in which they are painted.
    pub(crate) scroll_bar_marks: Vec<ColoredMarks<Range<f32>>>,
    /// The bars of lines in the indicator margin (COVERAGE-020).
    pub(crate) line_bars: Vec<FrameLineBar>,
    /// How wide each of them is.
    pub(crate) line_bar_width: f32,
    /// The marks of such lines in the vertical scroll bar (COVERAGE-021).
    pub(crate) line_bars_in_scroll_bar: Vec<ColoredMarks<Range<f32>>>,
    /// Where these begin in the bar, and how wide they are.
    pub(crate) line_bar_column: (f32, f32),
    /// The change marks beside added, changed and deleted lines (EDITOR-007, EDITOR-133).
    pub(crate) change_marks: Vec<FrameChangeMark>,
    /// The change marks in the vertical scroll bar (EDITOR-038).
    pub(crate) scroll_bar_change_marks: Rc<[ScrollBarChangeMark]>,
    /// The sizes of the change marks (EDITOR-133).
    pub(crate) change_mark_metrics: ChangeMarkMetrics,
    /// How far those are from the left edge of the scroll bar, and their width.
    pub(crate) scroll_bar_mark_place: (f32, f32),
    /// Where the margins and rows are.
    pub(crate) geometry: EditorGeometry,
    /// The theme's colors.
    pub(crate) colors: ThemeColors,
    /// The theme's colors of code, by classification.
    pub(crate) classification_styles: ClassificationStyles,
    /// The text font.
    pub(crate) font: Font,
    /// The text size at the zoom.
    pub(crate) font_size: Pixels,
    /// The caret's width.
    pub(crate) caret_width: f32,
    /// The thickness of the caret line box's top and bottom border.
    pub(crate) caret_line_border: f32,
    /// The length of a guide dash and of the gap after it, at the zoom.
    pub(crate) guide_pattern: (f32, f32),
    /// The vertical scroll bar's width and its thumb's width.
    pub(crate) scroll_bar: (f32, f32),
    /// The arrows of the scroll bar, between which the thumb and the marks are (EDITOR-036).
    pub(crate) scroll_arrows: VerticalArrows,
    /// The caret mark's height in the scroll bar.
    pub(crate) scroll_caret_mark: f32,
    /// The font of the reference hints and its size at the zoom.
    pub(crate) hint_font: (Font, Pixels),
    /// How wide and high the glyphs in the line of a hint are at the zoom.
    pub(crate) hint_glyph: f32,
    /// How many rows high everything is that can be scrolled, with the hints between the rows.
    pub(crate) scrolled_height: usize,
    /// How many heights of a row the view is scrolled down, and how far down the caret's row is, with the hints above it.
    pub(crate) rows: (f32, f32),
    /// Whether typing goes to what is painted: the editor's one pane, or the pane of a split editor that has the focus (SPLIT-013).
    pub(crate) is_pane_with_focus: bool,
    /// Whether the carets are drawn: the editor has the focus, of a split editor this pane has it, and the blinking caret is in its shown phase.
    pub(crate) is_caret_shown: bool,
    /// Whether it has the margins and the scroll bar, or another editor below it.
    pub(crate) place: PaintedPlace,
    /// Whether the pointer is dragging in the editor: the drag then follows the pointer anywhere in the window.
    pub(crate) is_dragging: bool,
    /// The view, which takes the platform's text input.
    pub(crate) view: Entity<EditorView>,
    /// What takes that input in its place, while a feature wants it.
    pub(crate) typing_receiver: Option<Entity<TypingReceiver>>,
    /// The view's focus handle.
    pub(crate) focus_handle: FocusHandle,
}

/// Where text is painted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PaintedPlace {
    /// In an editor of its own.
    Own,
    /// Over the editor of the other text of a comparison, which has the margins and the scroll bar: the removed lines (COMPARE-053).
    OverOtherText,
}

/// Whether an editor has a vertical scroll bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ScrollBarPresence {
    /// It has.
    Drawn,
    /// The feature in whose tab the text is has taken it away (MERGEEDITOR-011).
    LeftOut,
}

/// The sizes of the change marks, in logical pixels before the zoom, from the theme (EDITOR-133).
#[derive(Debug, Clone, Copy)]
pub(crate) struct ChangeMarkMetrics {
    /// The thickness of the outline of a hollow change mark.
    pub(crate) border: f32,
    /// The distance between the diagonal stripes of a changed-line mark.
    pub(crate) stripe_period: f32,
    /// The thickness of a diagonal stripe.
    pub(crate) stripe_thickness: f32,
    /// The width of the triangle that marks deleted lines.
    pub(crate) triangle_width: f32,
    /// The width of a change mark in the vertical scroll bar.
    pub(crate) scroll_width: f32,
    /// The least height of a change mark in the vertical scroll bar.
    pub(crate) scroll_min_height: f32,
}

impl ChangeMarkMetrics {
    /// Returns the sizes of the change marks that `metrics` sets.
    pub(crate) fn of(metrics: &ThemeMetrics) -> Self {
        Self {
            border: metrics.editor_change_mark_border.get(),
            stripe_period: metrics.editor_change_mark_stripe_period.get(),
            stripe_thickness: metrics.editor_change_mark_stripe_thickness.get(),
            triangle_width: metrics.editor_change_mark_triangle_width.get(),
            scroll_width: metrics.editor_change_mark_scroll_width.get(),
            scroll_min_height: metrics.editor_change_mark_scroll_min_height.get(),
        }
    }
}

/// The kind, saved state and stroke sizes of a box that marks added, changed or file-changed lines (EDITOR-008, EDITOR-133).
#[derive(Debug, Clone, Copy)]
struct LinesBoxStyle {
    /// What kind of change the box stands for.
    kind: ChangeMarkKind,
    /// Whether the change is saved in the file.
    is_saved: bool,
    /// Whether the box marks "File changes" (EDITOR-007) rather than Git changes (EDITOR-133).
    is_file_changes: bool,
    /// The thickness of the outline of a hollow box, at the zoom.
    border: f32,
    /// The distance between the diagonal stripes of a changed-line box, at the zoom.
    stripe_period: f32,
    /// The thickness of a diagonal stripe, at the zoom.
    stripe_thickness: f32,
}

/// A part of a row's visible text that is painted in one color.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ColoredRun {
    /// Its length in bytes of the visible text.
    length: usize,
    /// Its color.
    color: ThemeColor,
    /// Whether it is underlined, as a link is (SYNTAX-001).
    is_underlined: bool,
}

/// Returns the text area of the editor drawn in `bounds`: all but the vertical scroll bar.
pub(crate) fn text_area(bounds: Bounds<Pixels>, scroll_bar_width: f32) -> Bounds<Pixels> {
    Bounds::new(bounds.origin, size((bounds.size.width - px(scroll_bar_width)).max(px(0.0)), bounds.size.height))
}

/// Returns where the thumb of the vertical scroll bar is that `paint` paints at the right of `bounds`, or `None` when that has no bar or no room for a thumb.
pub(crate) fn vertical_thumb_place(bounds: Bounds<Pixels>, paint: &EditorPaint) -> Option<Bounds<Pixels>> {
    let height = f32::from(bounds.size.height);
    let track = paint.scroll_arrows.track(height);
    if paint.scroll_bar_presence != ScrollBarPresence::Drawn || paint.place == PaintedPlace::OverOtherText || track.length <= 0.0 {
        return None;
    }
    let (bar_width, thumb_width) = paint.scroll_bar;
    let (top, length) = vertical_thumb(paint.rows.0, paint.scrolled_height, paint.geometry.rows_in(height), track.length);
    let left = text_area(bounds, bar_width).right() + px((bar_width - thumb_width) / 2.0);
    Some(Bounds::new(point(left, bounds.origin.y + px(track.start + top)), size(px(thumb_width), px(length))))
}

/// Paints `paint` in `bounds`, with a lighter thumb in the vertical scroll bar when `is_thumb_lit` says so (SCROLLBAR-001).
pub(crate) fn paint_editor(bounds: Bounds<Pixels>, paint: &EditorPaint, is_thumb_lit: bool, window: &mut Window, app: &mut App) {
    let area = text_area(bounds, paint.scroll_bar.0);
    if paint.is_pane_with_focus {
        match &paint.typing_receiver {
            Some(receiver) => window.handle_input(&paint.focus_handle, ElementInputHandler::new(area, receiver.clone()), app),
            None => window.handle_input(&paint.focus_handle, ElementInputHandler::new(area, paint.view.clone()), app),
        }
    }
    if paint.is_dragging {
        follow_drag(&paint.view, window);
    }
    window.with_content_mask(Some(ContentMask { bounds: area }), |window| {
        let at = |left: f32, top: f32| point(area.origin.x + px(left), area.origin.y + px(top));
        let rectangle = |left: f32, top: f32, width: f32, height: f32| Bounds::new(at(left, top), size(px(width), px(height)));
        let geometry = paint.geometry;
        let colors = &paint.colors;
        let area_width = f32::from(area.size.width);
        paint_indicator_margin(paint, f32::from(area.size.height), &at, window);
        paint.frame.rows.iter().for_each(|row| paint_note(row, &at, paint, window, app));
        if let Some((comparison, metrics)) = &paint.comparison {
            comparison.paint((&geometry, *metrics, colors), (area_width, paint.rows.0 * geometry.line_height), &at, window);
        }
        let (blocks, hatch) = &paint.blocks;
        for block in blocks {
            block.paint(*hatch, (f32::from(area.size.height), paint.rows.0 * geometry.line_height), &at, window);
        }
        for row in paint.frame.rows.iter().filter(|row| row.collapsed_box.is_some()) {
            window.paint_quad(fill(rectangle(geometry.text_left, row.top, area_width, geometry.line_height), to_color(colors.collapsed_row_fill)));
        }
        if let Some(top) = paint.frame.caret_line_top {
            paint_caret_line(rectangle(geometry.text_left, top, area_width - geometry.text_left, geometry.line_height), paint, window);
        }
        let text_bounds = rectangle(geometry.text_left, 0.0, area_width, f32::from(area.size.height));
        window.with_content_mask(Some(ContentMask { bounds: text_bounds }), |window| paint_searched_area(paint, &at, window));
        paint_fills(&paint.frame.selection, to_color(colors.selection_fill), &at, geometry.text_left, window);
        window.with_content_mask(Some(ContentMask { bounds: text_bounds }), |window| paint_marks(paint, &at, window));
        window.with_content_mask(Some(ContentMask { bounds: text_bounds }), |window| {
            paint_rows(paint, &at, window, app);
            paint.invisible_characters.paint(colors, &at, window);
            paint_diagnostic_lines(paint, &at, window);
            paint_hints(paint, &at, window, app);
            paint_guides(paint, &at, window);
        });
        paint_change_marks(paint, &at, window);
        paint_line_numbers(paint, &at, window, app);
        for outline in &paint.frame.outlines {
            paint_outline(*outline, &at, paint, window);
        }
        if paint.is_caret_shown {
            paint_fills(&paint.frame.wide_carets, to_color(colors.overwrite_caret), &at, geometry.text_left, window);
            for (left, top) in paint.frame.carets.iter().copied().filter(|(left, _)| *left >= geometry.text_left) {
                window.paint_quad(fill(rectangle(left, top, paint.caret_width, geometry.line_height), to_color(colors.caret)));
            }
        }
    });
    if paint.scroll_bar_presence == ScrollBarPresence::Drawn {
        paint_scroll_bar(bounds, area, paint, is_thumb_lit, window);
    }
}

/// Paints the border around the line of the caret, which is at `bounds`.
fn paint_caret_line(bounds: Bounds<Pixels>, paint: &EditorPaint, window: &mut Window) {
    let border = paint.caret_line_border;
    window.paint_quad(quad(
        bounds,
        px(0.0),
        gpui::transparent_black(),
        gpui::Edges { top: px(border), bottom: px(border), left: px(1.0), right: px(1.0) },
        to_color(paint.colors.caret_line_border),
        BorderStyle::Solid,
    ));
}

/// Paints `rectangles` in `color`, without what is left of the text, which begins at `text_left`.
fn paint_fills(rectangles: &[FrameRectangle], color: Hsla, at: &impl Fn(f32, f32) -> gpui::Point<Pixels>, text_left: f32, window: &mut Window) {
    for rectangle in rectangles {
        let left = rectangle.left.max(text_left);
        window.paint_quad(fill(Bounds::new(at(left, rectangle.top), size(px(rectangle.left + rectangle.width - left), px(rectangle.height))), color));
    }
}

/// Paints the marks behind the text, each kind over those before it.
fn paint_marks(paint: &EditorPaint, at: &impl Fn(f32, f32) -> gpui::Point<Pixels>, window: &mut Window) {
    for marks in &paint.marks {
        match marks.border {
            None => paint_fills(&marks.places, to_color(marks.color), at, paint.geometry.text_left, window),
            Some(border) => paint_bordered(&marks.places, to_color(marks.color), border, at, window),
        }
    }
}

/// Paints the part of the text that a search is limited to: a rectangle with a border of its own for each line (THEMEDARK-328).
fn paint_searched_area(paint: &EditorPaint, at: &impl Fn(f32, f32) -> gpui::Point<Pixels>, window: &mut Window) {
    let border = MarkBorder::Solid(paint.colors.searched_area_border);
    paint_bordered(&paint.searched_area, to_color(paint.colors.searched_area), border, at, window);
}

/// Paints `rectangles` in `color` with a border of 1 px inside their edges.
fn paint_bordered(
    rectangles: &[FrameRectangle],
    color: Hsla,
    border: MarkBorder<ThemeColor>,
    at: &impl Fn(f32, f32) -> gpui::Point<Pixels>,
    window: &mut Window,
) {
    let style = match border {
        MarkBorder::Solid(_) => BorderStyle::Solid,
        MarkBorder::Dashed(_) => BorderStyle::Dashed,
    };
    for rectangle in rectangles {
        let bounds = Bounds::new(at(rectangle.left, rectangle.top), size(px(rectangle.width), px(rectangle.height)));
        window.paint_quad(quad(bounds, px(0.0), color, px(1.0), to_color(border.color()), style));
    }
}

/// Makes a drag follow the pointer and end on release anywhere in the window, not only over the editor.
fn follow_drag(view: &Entity<EditorView>, window: &mut Window) {
    let moved_view = view.clone();
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, event_window, app| {
        if phase == DispatchPhase::Bubble {
            moved_view.update(app, |editor, context| editor.pointer_moved(event, event_window, context));
        }
    });
    let released_view = view.clone();
    window.on_mouse_event(move |event: &MouseUpEvent, phase, event_window, app| {
        if phase == DispatchPhase::Bubble {
            released_view.update(app, |editor, context| editor.pointer_up(event, event_window, context));
        }
    });
}

/// Paints `text` with its top left corner at `origin`.
fn paint_text(text: &str, origin: gpui::Point<Pixels>, color: Hsla, paint: &EditorPaint, window: &mut Window, app: &mut App) {
    if text.is_empty() {
        return;
    }
    let run = TextRun { len: text.len(), font: paint.font.clone(), color, background_color: None, underline: None, strikethrough: None };
    paint_runs(text, &[run], origin, paint, window, app);
}

impl EditorPaint {
    /// Returns where the bars of lines begin, which are in the middle of the indicator margin (COVERAGE-020).
    pub(crate) fn line_bar_left(&self) -> f32 {
        self.geometry.indicator_left + (self.geometry.indicator_width() - self.line_bar_width) / 2.0
    }
}

/// Paints `text`, colored by `runs`, from `origin` on: each piece of it that is drawn by itself in the columns that it has in the text (INVISCHAR-012).
fn paint_runs(text: &str, runs: &[TextRun], origin: gpui::Point<Pixels>, paint: &EditorPaint, window: &mut Window, app: &mut App) {
    for piece in paint.invisible_characters.text_order.pieces(text) {
        let column = text.get(..piece.start).map_or(0, |before| before.chars().count());
        let drawn = SharedString::from(text.get(piece.clone()).unwrap_or_default().to_owned());
        let of_piece = if piece.len() == text.len() { Cow::Borrowed(runs) } else { Cow::Owned(runs_within(runs, &piece)) };
        let line = window.text_system().shape_line(drawn, paint.font_size, &of_piece, None);
        let place = point(origin.x + px(to_float(column) * paint.geometry.character_width), origin.y);
        if let Err(error) = line.paint(place, px(paint.geometry.line_height), TextAlign::Left, None, window, app) {
            tracing::warn!(%error, "a line of editor text could not be painted");
        }
    }
}

/// Paints the text of the rows and the boxes of collapsed regions in them.
fn paint_rows(paint: &EditorPaint, at: &impl Fn(f32, f32) -> gpui::Point<Pixels>, window: &mut Window, app: &mut App) {
    for row in &paint.frame.rows {
        paint_classified_text(row, at(row.text_left, row.top), paint, window, app);
        if let Some(collapsed) = &row.collapsed_box {
            paint_collapsed_box(collapsed, at, paint, window, app);
        }
    }
}

/// Paints the ground of the indicator margin, `height` high, and the bars of lines on it (COVERAGE-020).
fn paint_indicator_margin(paint: &EditorPaint, height: f32, at: &impl Fn(f32, f32) -> gpui::Point<Pixels>, window: &mut Window) {
    if paint.place == PaintedPlace::Own {
        let bounds = Bounds::new(at(paint.geometry.indicator_left, 0.0), size(px(paint.geometry.indicator_width()), px(height)));
        window.paint_quad(fill(bounds, to_color(paint.colors.indicator_margin)));
        if paint.geometry.has_indicator_margin() {
            for bar in &paint.line_bars {
                let place = Bounds::new(at(paint.line_bar_left(), bar.top), size(px(paint.line_bar_width), px(paint.geometry.line_height)));
                window.paint_quad(fill(place, to_color(bar.color)));
            }
        }
    }
}

/// Paints what the margin with notes says beside `row`, if there is one (GITLINK-040).
pub(crate) fn paint_note(row: &FrameRow, at: &impl Fn(f32, f32) -> gpui::Point<Pixels>, paint: &EditorPaint, window: &mut Window, app: &mut App) {
    if let Some(margin) = &paint.notes_margin {
        margin.paint_row(LineIndex::new(row.number.saturating_sub(1)), at(0.0, row.top), paint, window, app);
    }
}

/// Paints the numbers of all lines. Removed lines among those of the other text have none (COMPARE-053), and neither has the
/// row for folded ones (COMPARE-055).
fn paint_line_numbers(paint: &EditorPaint, at: &impl Fn(f32, f32) -> gpui::Point<Pixels>, window: &mut Window, app: &mut App) {
    if paint.place == PaintedPlace::Own {
        for row in paint.frame.rows.iter().filter(|row| !row.is_folded) {
            paint_line_number(row, at, paint, window, app);
        }
    }
}

/// Paints the number of the line of `row` (EDITOR-004, EDITOR-005).
pub(crate) fn paint_line_number(row: &FrameRow, at: &impl Fn(f32, f32) -> gpui::Point<Pixels>, paint: &EditorPaint, window: &mut Window, app: &mut App) {
    let color = if row.is_caret_line { paint.colors.line_number_current } else { paint.colors.line_number };
    let number = row.number.to_string();
    let width = shaped_width(&number, paint, window);
    paint_text(&number, at(paint.geometry.line_numbers_right - width, row.top), to_color(color), paint, window, app);
}

/// Paints the reference hints between the rows (REFHINT-003).
fn paint_hints(paint: &EditorPaint, at: &impl Fn(f32, f32) -> gpui::Point<Pixels>, window: &mut Window, app: &mut App) {
    let color = to_color(paint.colors.reference_hint_text);
    for hint in &paint.frame.hints {
        for (left, text) in hint.layout(paint, window).texts {
            let run = TextRun { len: text.len(), font: paint.hint_font.0.clone(), color, background_color: None, underline: None, strikethrough: None };
            let line = window.text_system().shape_line(SharedString::from(text), paint.hint_font.1, &[run], None);
            if let Err(error) = line.paint(at(hint.left + left, hint.top), px(paint.geometry.hint_height), TextAlign::Left, None, window, app) {
                tracing::warn!(%error, "a reference hint could not be painted");
            }
        }
    }
}

/// Paints the text of `row` at `origin`, each of its runs in the color its classification has in the theme, or in the plain text color
/// (specs/editor/syntax-coloring.md). Only the color changes, and links are underlined (SYNTAX-001). The text over a mark whose kind has a text color is
/// in that color instead (DEBUGRUN-040). The text of unnecessary code is drawn see-through in whichever color it has (SYNTAX-090), but not a placeholder in it
/// (INVISCHAR-011).
pub(crate) fn paint_classified_text(row: &FrameRow, origin: gpui::Point<Pixels>, paint: &EditorPaint, window: &mut Window, app: &mut App) {
    if row.text.is_empty() {
        return;
    }
    let plain = paint.colors.editor_text;
    let classified = row.runs.iter().map(|run| {
        let style = run.classification.and_then(|classification| paint.classification_styles.style_for(classification.name()));
        ColoredRun { length: run.length, color: style.map_or(plain, |found| found.color), is_underlined: style.is_some_and(|found| found.is_underlined) }
    });
    let of_marks: Vec<(Range<usize>, ThemeColor)> =
        paint.text_colors.iter().filter(|(line, ..)| *line == row.number).map(|(_, columns, color)| (columns.clone(), *color)).collect();
    let colored = if of_marks.is_empty() { classified.collect() } else { with_text_colors(&row.text, row.first_column, classified.collect(), &of_marks) };
    let of_unnecessary: Vec<&Range<usize>> = paint.faded.iter().filter(|(line, _)| *line == row.number).map(|(_, columns)| columns).collect();
    let colored = with_fading(&row.text, row.first_column, colored, &of_unnecessary, paint.colors.faded_text_opacity);
    let of_placeholders: Vec<(Range<usize>, ThemeColor)> = paint
        .invisible_characters
        .placeholders
        .text_colors
        .iter()
        .filter(|(line, ..)| *line == row.number)
        .map(|(_, columns, color)| (columns.clone(), *color))
        .collect();
    let colored = if of_placeholders.is_empty() { colored } else { with_text_colors(&row.text, row.first_column, colored, &of_placeholders) };
    let text_runs: Vec<TextRun> = colored
        .into_iter()
        .map(|run| {
            let color = to_color(run.color);
            let underline = run.is_underlined.then_some(UnderlineStyle { thickness: px(1.0), color: Some(color), wavy: false });
            TextRun { len: run.length, font: paint.font.clone(), color, background_color: None, underline, strikethrough: None }
        })
        .collect();
    paint_runs(&row.text, &text_runs, origin, paint, window, app);
}

/// Returns `runs` of the visible `text` of a row, which begins at the column `first_column` of its line, with the text in each of the `colored` columns
/// in the color given for them, the later over the earlier. What is underlined stays so.
fn with_text_colors(text: &str, first_column: usize, runs: Vec<ColoredRun>, colored: &[(Range<usize>, ThemeColor)]) -> Vec<ColoredRun> {
    colored.iter().fold(runs, |runs, (columns, mark_color)| with_other_color(text, first_column, runs, columns, |_| *mark_color))
}

/// Returns `runs` of the visible `text` of a row, which begins at the column `first_column` of its line, with the text in each of the `faded` columns, none of
/// which are over another, as see-through as `opacity` says. Its colors stay otherwise, and what is underlined stays so.
fn with_fading(text: &str, first_column: usize, runs: Vec<ColoredRun>, faded: &[&Range<usize>], opacity: u8) -> Vec<ColoredRun> {
    faded.iter().fold(runs, |runs, columns| with_other_color(text, first_column, runs, columns, |color| color.faded(opacity)))
}

/// Returns `runs` of the visible `text` of a row, which begins at the column `first_column` of its line, with the text in `columns` in the color that
/// `other_color` makes of the one it has.
fn with_other_color(
    text: &str,
    first_column: usize,
    runs: Vec<ColoredRun>,
    columns: &Range<usize>,
    other_color: impl Fn(ThemeColor) -> ThemeColor,
) -> Vec<ColoredRun> {
    // The visible text has one character for each column, as tabs are drawn as spaces.
    let offset_of = |column: usize| text.char_indices().nth(column.saturating_sub(first_column)).map_or(text.len(), |(offset, _)| offset);
    let (start, end) = (offset_of(columns.start), offset_of(columns.end));
    let mut recolored = Vec::with_capacity(runs.len().saturating_add(2));
    let mut run_start = 0_usize;
    for run in runs {
        let run_end = run_start.saturating_add(run.length);
        let (from, to) = (start.clamp(run_start, run_end), end.clamp(run_start, run_end));
        let parts = [(from.saturating_sub(run_start), run.color), (to.saturating_sub(from), other_color(run.color)), (run_end.saturating_sub(to), run.color)];
        recolored.extend(parts.into_iter().filter(|(length, _)| *length > 0).map(|(length, color)| ColoredRun { length, color, ..run }));
        run_start = run_end;
    }
    recolored
}
/// Returns the width of `text` in the editor font.
fn shaped_width(text: &str, paint: &EditorPaint, window: &Window) -> f32 {
    let run = TextRun { len: text.len(), font: paint.font.clone(), color: Hsla::default(), background_color: None, underline: None, strikethrough: None };
    f32::from(window.text_system().shape_line(SharedString::from(text.to_owned()), paint.font_size, &[run], None).width)
}

/// Paints the box of a collapsed region, with its replacement text (EDITOR-016).
fn paint_collapsed_box(collapsed: &CollapsedBox, at: &impl Fn(f32, f32) -> gpui::Point<Pixels>, paint: &EditorPaint, window: &mut Window, app: &mut App) {
    let colors = &paint.colors;
    let box_bounds = collapsed.rectangle;
    window.paint_quad(gpui::outline(
        Bounds::new(at(box_bounds.left, box_bounds.top), size(px(box_bounds.width), px(box_bounds.height))),
        to_color(colors.collapsed_box_border),
        BorderStyle::Solid,
    ));
    paint_text(&collapsed.text, at(box_bounds.left, box_bounds.top), to_color(colors.collapsed_box_text), paint, window, app);
}

/// Paints the dashed structure guides; each pattern starts at its guide's top (EDITOR-023).
fn paint_guides(paint: &EditorPaint, at: &impl Fn(f32, f32) -> gpui::Point<Pixels>, window: &mut Window) {
    let (dash, gap) = paint.guide_pattern;
    let color = to_color(paint.colors.structure_guide);
    for guide in &paint.frame.guides {
        let period = dash + gap;
        let mut top = guide.top - (guide.top - guide.pattern_top).rem_euclid(period);
        while top < guide.bottom {
            let start = top.max(guide.top);
            let end = (top + dash).min(guide.bottom);
            if end > start {
                window.paint_quad(fill(Bounds::new(at(guide.left, start), size(px(1.0), px(end - start))), color));
            }
            top += period;
        }
    }
}

/// Paints a region's glyph and, when it is expanded, its line and the tick at its end (EDITOR-011, EDITOR-012).
fn paint_outline(outline: FrameOutline, at: &impl Fn(f32, f32) -> gpui::Point<Pixels>, paint: &EditorPaint, window: &mut Window) {
    let geometry = paint.geometry;
    let scale = geometry.scale;
    let center_x = geometry.outlining_center.round() + 0.5;
    let center_y = outline.header_top + geometry.line_height / 2.0;
    let glyph = to_color(paint.colors.outlining_glyph);
    let mut builder = PathBuilder::stroke(px(1.0));
    if outline.is_collapsed {
        let (half_width, half_height) = (2.5 * scale, 4.0 * scale);
        builder.move_to(at(center_x - half_width, center_y - half_height));
        builder.line_to(at(center_x + half_width, center_y));
        builder.line_to(at(center_x - half_width, center_y + half_height));
    } else {
        let (half_width, half_height) = (4.0 * scale, 3.0 * scale);
        builder.move_to(at(center_x - half_width, center_y - half_height));
        builder.line_to(at(center_x, center_y + half_height));
        builder.line_to(at(center_x + half_width, center_y - half_height));
        let line_top = center_y + half_height + 3.0 * scale;
        let line_bottom = outline.bottom - 1.0;
        if line_bottom > line_top {
            let line = to_color(paint.colors.outlining_line);
            let left = center_x - 0.5;
            window.paint_quad(fill(Bounds::new(at(left, line_top), size(px(1.0), px(line_bottom - line_top))), line));
            window.paint_quad(fill(Bounds::new(at(left, line_bottom), size(px(4.0 * scale), px(1.0))), line));
        }
    }
    // A glyph sits in a gap of 3 px above and below in the lines of the regions around it (EDITOR-012).
    let glyph_half_height = if outline.is_collapsed { 4.0 } else { 3.0 } * scale;
    let (gap_width, gap_height) = (5.0 * scale, glyph_half_height + 3.0 * scale);
    window.paint_quad(fill(
        Bounds::new(at(center_x - gap_width, center_y - gap_height), size(px(gap_width * 2.0), px(gap_height * 2.0))),
        to_color(paint.colors.editor_surface),
    ));
    match builder.build() {
        Ok(path) => window.paint_path(path, glyph),
        Err(error) => tracing::warn!(%error, "an outlining glyph could not be built"),
    }
}

/// Paints the vertical scroll bar at the right of `bounds` without its arrows, with the marks of features over the thumb (THEMEDARK-325) and the caret's mark
/// over these (EDITOR-036, EDITOR-037).
fn paint_scroll_bar(bounds: Bounds<Pixels>, area: Bounds<Pixels>, paint: &EditorPaint, is_thumb_lit: bool, window: &mut Window) {
    let (bar_width, _) = paint.scroll_bar;
    let (_, caret_offset) = paint.rows;
    let track = paint.scroll_arrows.track(f32::from(bounds.size.height));
    let bar_left = area.origin.x + area.size.width;
    if paint.place == PaintedPlace::OverOtherText {
        // The bar is that of the other text, which has the marks of both on it (COMPARE-039).
        let change_at = |x: f32, y: f32| point(bar_left + px(x), bounds.origin.y + px(track.start + y));
        paint_difference_marks(paint, &change_at, window);
        return;
    }
    window.paint_quad(fill(Bounds::new(point(bar_left, bounds.origin.y), size(px(bar_width), bounds.size.height)), to_color(paint.colors.scroll_bar_track)));
    if track.length <= 0.0 {
        return;
    }
    let track_top = bounds.origin.y + px(track.start);
    let visible = paint.geometry.rows_in(f32::from(bounds.size.height));
    if let Some(thumb) = vertical_thumb_place(bounds, paint) {
        window.paint_quad(fill(thumb, to_color(if is_thumb_lit { paint.colors.scroll_bar_thumb_lit } else { paint.colors.scroll_bar_thumb })));
    }
    let change_at = |x: f32, y: f32| point(bar_left + px(x), track_top + px(y));
    paint_difference_marks(paint, &change_at, window);
    for mark in paint.scroll_bar_change_marks.iter() {
        paint_scroll_bar_change_mark(mark, &change_at, paint, window);
    }
    let mark_width = paint.scroll_bar_mark_place.1;
    for (columns, (left, width)) in [(&paint.line_bars_in_scroll_bar, paint.line_bar_column), (&paint.scroll_bar_marks, paint.scroll_bar_mark_place)] {
        for marks in columns {
            for place in &marks.places {
                let origin = point(bar_left + px(left), track_top + px(place.start));
                window.paint_quad(fill(Bounds::new(origin, size(px(width), px(place.end - place.start))), to_color(marks.color)));
            }
        }
    }
    paint_diagnostic_marks(&paint.diagnostic_marks, change_at(bar_width, 0.0), mark_width, &paint.colors, window);
    let caret_top = mark_top(caret_offset, paint.scrolled_height, visible, track.length, paint.scroll_caret_mark);
    window.paint_quad(fill(
        Bounds::new(point(bar_left, track_top + px(caret_top)), size(px(bar_width), px(paint.scroll_caret_mark))),
        to_color(paint.colors.scroll_bar_caret_mark),
    ));
}

/// Paints the marks of the differences of a compared text over the whole width of the scroll bar, each filled between a border above and one below
/// (COMPARE-039).
fn paint_difference_marks(paint: &EditorPaint, at: &impl Fn(f32, f32) -> gpui::Point<Pixels>, window: &mut Window) {
    let Some((frame, _)) = &paint.comparison else { return };
    let (color, border_color) = frame.scroll_bar_colors(&paint.colors);
    let (bar_width, _) = paint.scroll_bar;
    let (marks, border) = &paint.difference_marks;
    for mark in marks.iter() {
        let mut paint_part = |part: Range<f32>, part_color: ThemeColor| {
            window.paint_quad(fill(Bounds::new(at(0.0, part.start), size(px(bar_width), px(part.end - part.start))), to_color(part_color)));
        };
        if mark.end - mark.start <= 2.0 * border {
            paint_part(mark.clone(), border_color);
            continue;
        }
        paint_part(mark.start..mark.start + border, border_color);
        paint_part(mark.start + border..mark.end - border, color);
        paint_part(mark.end - border..mark.end, border_color);
    }
}

/// Paints the change marks beside the lines of the frame (EDITOR-007, EDITOR-008, EDITOR-133).
fn paint_change_marks(paint: &EditorPaint, at: &impl Fn(f32, f32) -> gpui::Point<Pixels>, window: &mut Window) {
    let geometry = paint.geometry;
    let metrics = paint.change_mark_metrics;
    let scale = geometry.scale;
    let border = (metrics.border * scale).max(1.0);
    let stripe_period = metrics.stripe_period * scale;
    let stripe_thickness = (metrics.stripe_thickness * scale).max(1.0);
    for mark in &paint.change_marks {
        if mark.kind == ChangeMarkKind::Deleted {
            paint_deleted_triangle(mark, border, at, paint, window);
            continue;
        }
        let bounds = Bounds::new(at(geometry.change_mark_left, mark.top), size(px(geometry.change_mark_width), px(mark.height)));
        let style = LinesBoxStyle { kind: mark.kind, is_saved: mark.is_saved, is_file_changes: mark.is_file_changes, border, stripe_period, stripe_thickness };
        paint_lines_box(bounds, style, &paint.colors, window);
    }
}

/// Paints `mark`, a triangle pointing right at the border where lines were deleted (EDITOR-133).
fn paint_deleted_triangle(mark: &FrameChangeMark, border: f32, at: &impl Fn(f32, f32) -> gpui::Point<Pixels>, paint: &EditorPaint, window: &mut Window) {
    let width = paint.change_mark_metrics.triangle_width * paint.geometry.scale;
    let right = paint.geometry.change_mark_left + paint.geometry.change_mark_width;
    let left = right - width;
    let points = [at(left, mark.top), at(right, mark.top + mark.height / 2.0), at(left, mark.top + mark.height)];
    let mut builder = if mark.is_saved { PathBuilder::fill() } else { PathBuilder::stroke(px(border)) };
    builder.add_polygon(&points, true);
    match builder.build() {
        Ok(path) => window.paint_path(path, to_color(paint.colors.change_mark_deleted)),
        Err(error) => tracing::warn!(%error, "a deleted change mark could not be built"),
    }
}

/// Paints the box of a mark of added, changed or file-changed lines at `bounds` (EDITOR-008, EDITOR-133).
fn paint_lines_box(bounds: Bounds<Pixels>, style: LinesBoxStyle, colors: &ThemeColors, window: &mut Window) {
    let (color, fill_color, stripes_color) = mark_colors(style.kind, style.is_saved, style.is_file_changes, colors);
    if let Some(fill_color) = fill_color {
        window.paint_quad(fill(bounds, to_color(fill_color)));
    }
    if let Some(stripes_color) = stripes_color {
        paint_stripes(bounds, style.stripe_period, style.stripe_thickness, to_color(stripes_color), window);
    }
    if fill_color.is_none() {
        window.paint_quad(quad(bounds, px(0.0), gpui::transparent_black(), px(style.border), to_color(color), BorderStyle::Solid));
    }
}

/// Returns the color of a mark, its fill when it is filled, and the color of its diagonal stripes when it has them (THEMEDARK-059, THEMEDARK-291).
fn mark_colors(kind: ChangeMarkKind, is_saved: bool, is_file_changes: bool, colors: &ThemeColors) -> (ThemeColor, Option<ThemeColor>, Option<ThemeColor>) {
    if is_file_changes {
        let color = if is_saved { colors.change_mark_saved } else { colors.change_mark };
        return (color, is_saved.then_some(color), None);
    }
    match kind {
        ChangeMarkKind::Added => {
            let color = colors.change_mark_added;
            (color, is_saved.then_some(color), None)
        }
        ChangeMarkKind::Changed => {
            let color = colors.change_mark_changed;
            if is_saved { (color, Some(color), Some(colors.change_mark_changed_stripes)) } else { (color, None, Some(color)) }
        }
        ChangeMarkKind::Deleted => (colors.change_mark_deleted, is_saved.then_some(colors.change_mark_deleted), None),
    }
}

/// Paints the short dark diagonal slashes of a changed-line mark inside `bounds`, `stripe_period` apart and `stripe_thickness` thick (EDITOR-133).
fn paint_stripes(bounds: Bounds<Pixels>, stripe_period: f32, stripe_thickness: f32, color: Hsla, window: &mut Window) {
    let (left, top) = (f32::from(bounds.left()), f32::from(bounds.top()));
    let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
    let period = stripe_period.max(2.0);
    let thickness = stripe_thickness.max(1.0);
    let inset = thickness.min(width / 4.0);
    let span = (width - 2.0 * inset).max(1.0);
    let dash = (period * 0.72).min(height.max(1.0));
    let center = left + width / 2.0;
    let mut builder = PathBuilder::stroke(px(thickness));
    let mut dash_top = top + (period - dash).max(0.0) / 2.0;
    while dash_top < top + height {
        builder.move_to(point(px(center - span / 2.0), px(dash_top + dash)));
        builder.line_to(point(px(center + span / 2.0), px(dash_top)));
        dash_top += period;
    }
    match builder.build() {
        Ok(path) => window.with_content_mask(Some(ContentMask { bounds }), |window| window.paint_path(path, color)),
        Err(error) => tracing::warn!(%error, "the stripes of a change mark could not be built"),
    }
}

/// Paints `mark` at the left side of the vertical scroll bar (EDITOR-038).
fn paint_scroll_bar_change_mark(mark: &ScrollBarChangeMark, at: &impl Fn(f32, f32) -> gpui::Point<Pixels>, paint: &EditorPaint, window: &mut Window) {
    let metrics = paint.change_mark_metrics;
    let bounds = Bounds::new(at(0.0, mark.top), size(px(metrics.scroll_width), px(mark.height.max(metrics.scroll_min_height))));
    if mark.kind == ChangeMarkKind::Deleted {
        let color = to_color(paint.colors.change_mark_deleted);
        if mark.is_saved {
            window.paint_quad(fill(bounds, color));
        } else {
            window.paint_quad(quad(bounds, px(0.0), gpui::transparent_black(), px(metrics.border.max(1.0)), color, BorderStyle::Solid));
        }
        return;
    }
    let style = LinesBoxStyle {
        kind: mark.kind,
        is_saved: mark.is_saved,
        is_file_changes: mark.is_file_changes,
        border: metrics.border.max(1.0),
        stripe_period: metrics.stripe_period,
        stripe_thickness: metrics.stripe_thickness.max(1.0),
    };
    paint_lines_box(bounds, style, &paint.colors, window);
}

#[cfg(test)]
#[path = "../tests/unit/editor_painter.rs"]
mod tests;
