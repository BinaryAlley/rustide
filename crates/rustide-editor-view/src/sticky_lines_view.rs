//! Drawing the sticky lines over the text, and what the pointer does on them (STICKY-010 to STICKY-017).

use std::{mem, ops::Range, rc::Rc};

use gpui::{
    AnyElement, App, Bounds, ContentMask, Context, InteractiveElement as _, IntoElement as _, MouseButton, MouseDownEvent, ParentElement as _, Pixels, Point,
    Styled as _, Window, canvas, div, fill, point, px, size,
};
use rustide_editor::{DisplayRow, EditorModel, Selection, offset_at_visual_column, to_float};
use rustide_text::ByteOffset;
use rustide_theme::{Theme, ThemeColor, ThemeColors};
use rustide_user_interface::to_color;

use crate::{
    EditorView,
    editor_frame::{EditorFrame, Viewport},
    editor_geometry::EditorGeometry,
    editor_painter::{EditorPaint, paint_classified_text, paint_line_number, paint_note},
    editor_view::report,
    invisible_characters::InvisibleCharacterMarks,
    split_editor::SplitPane,
    sticky_scroll::{covered_by, sticky_lines_menu},
};

/// The frame of the sticky lines, and the columns of them whose text has another color than its own, each with the number of its line.
type StickyText = (EditorFrame, Vec<(usize, Range<usize>, ThemeColor)>);

impl EditorView {
    /// Works out the text of the sticky lines of `model` in `viewport`, with the colors of marks, the fading and the characters that cannot be seen that it has
    /// (INVISCHAR-034), and returns `paint`, which has the frame below them, with them.
    pub(crate) fn with_sticky_lines(&self, mut paint: EditorPaint, model: &EditorModel, viewport: Viewport, theme: &Theme) -> EditorPaint {
        let geometry = &paint.geometry;
        let Some((frame, text_colors)) = self.sticky_frame(model, (geometry, viewport), &paint.colors) else { return paint };
        let faded = self.faded_columns(model, &frame, geometry.columns_in(viewport.width).saturating_add(2));
        let (frame, mut invisible_characters) = with_marks_of_each(frame, model, (geometry, viewport), theme);
        // A line can be in the frame below too, which has its colors then.
        let is_below = |number: usize| paint.frame.rows.iter().any(|row| row.number == number);
        paint.text_colors.extend(text_colors.into_iter().filter(|(number, ..)| !is_below(*number)));
        paint.faded.extend(faded.into_iter().filter(|(number, _)| !is_below(*number)));
        let of_codes = invisible_characters.iter_mut().flat_map(|marks| mem::take(&mut marks.placeholders.text_colors));
        paint.invisible_characters.placeholders.text_colors.extend(of_codes.filter(|(number, ..)| !is_below(*number)));
        paint.sticky_lines = frame;
        paint.sticky_invisible_characters = invisible_characters;
        paint
    }

    /// Returns the text of the sticky lines of `model` at the place `(geometry, viewport)` with its colors, or `None` when there are no sticky lines.
    fn sticky_frame(&self, model: &EditorModel, (geometry, viewport): (&EditorGeometry, Viewport), colors: &ThemeColors) -> Option<StickyText> {
        let rows: Vec<(DisplayRow, f32)> = self.sticky_lines().into_iter().map(|line| (line.row, line.top * geometry.line_height)).collect();
        if rows.is_empty() {
            return None;
        }
        let frame = EditorFrame::of_lines_alone(model, geometry, viewport, &rows);
        let text_colors = self.text_colors(model, &frame, (geometry, viewport), colors);
        Some((frame, text_colors))
    }

    /// Returns the sticky lines of `paint`, which lie over everything else in the text area, but not over the scroll bar, which is `scroll_bar_width` wide.
    /// They keep the pointer from what is beneath them, but not the wheel (STICKY-011, STICKY-017).
    pub(crate) fn render_sticky_lines(&self, paint: &Rc<EditorPaint>, scroll_bar_width: f32, context: &Context<'_, Self>) -> Option<AnyElement> {
        let height = paint.sticky_lines.rows.last().map(|row| row.top + paint.geometry.line_height)?;
        let (pane, painted) = (self.held_pane(), Rc::clone(paint));
        let press = move |view: &mut Self, event: &MouseDownEvent, window: &mut Window, press_context: &mut Context<'_, Self>| {
            view.press_sticky_line(pane, event, window, press_context);
        };
        let lines = div()
            .debug_selector(|| "editor-sticky-lines".to_owned())
            .absolute()
            .top_0()
            .left_0()
            .right(px(scroll_bar_width))
            .h(px(height))
            .overflow_hidden()
            .cursor_pointer()
            .block_mouse_except_scroll()
            .on_mouse_down(MouseButton::Left, context.listener(press))
            .on_mouse_down(MouseButton::Right, context.listener(press))
            .child(canvas(|_, _, _| (), move |bounds, (), window, app| paint_sticky_lines(bounds, &painted, window, app)).size_full());
        Some(lines.into_any_element())
    }

    /// Handles a press on a sticky line in `pane` of a split editor, or in the only one: the left button goes to the line (STICKY-015), the right one opens the
    /// menu (STICKY-016).
    fn press_sticky_line(&mut self, pane: Option<SplitPane>, event: &MouseDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        if let Some(pressed) = pane {
            self.focus_pane(pressed, context);
        }
        window.focus(&self.focus_handle, context);
        self.take_keyboard(context);
        if event.button == MouseButton::Right {
            let items = sticky_lines_menu(context);
            Self::defer_open_context_menu(move |_| items, event.position, window, context);
            return;
        }
        let Some(offset) = self.offset_in_sticky_line(event.position) else { return };
        self.click_count = self.click_count.saturating_add(1);
        if let Err(message) = self.set_selection(Selection::caret(offset), context) {
            report(context, message);
        }
    }

    /// Returns the text offset at `position` in the window in the sticky line there: that of the nearest character, or the start of the line left of the text.
    pub(crate) fn offset_in_sticky_line(&self, position: Point<Pixels>) -> Option<ByteOffset> {
        let (model, geometry, bounds) = (self.model()?, self.geometry?, self.text_bounds.get()?);
        let (local_x, local_y) = (f32::from(position.x - bounds.origin.x), f32::from(position.y - bounds.origin.y));
        let lines = self.sticky_lines();
        // The upper lines lie over the last one while that is pushed out.
        let line = (1..=lines.len()).find(|count| local_y < covered_by(lines.get(..*count).unwrap_or_default()).min(to_float(*count)) * geometry.line_height);
        let line = lines.get(line?.saturating_sub(1))?.line;
        let snapshot = model.snapshot();
        if local_x < geometry.text_left {
            return snapshot.line_start(line);
        }
        Some(offset_at_visual_column(&snapshot, line, geometry.column_at(local_x, self.scroll_left), model.settings().column_layout()))
    }

    /// Returns the top and the height of what can be seen of the text of `row`, which begins at `top` in the view when nothing covers it: in its sticky line
    /// when it has one, and otherwise below the sticky lines. `None` when they cover all of it.
    pub(crate) fn seen_part_of_row(&self, row: DisplayRow, top: f32, line_height: f32) -> Option<(f32, f32)> {
        let lines = self.sticky_lines();
        let index = lines.iter().position(|line| line.row == row);
        let row_top = index.and_then(|place| lines.get(place)).map_or(top, |line| line.top * line_height);
        // The upper lines lie over the last one while that is pushed out.
        let over_it = lines.get(..index.unwrap_or(lines.len())).unwrap_or_default();
        let seen_top = if over_it.is_empty() { row_top } else { row_top.max(covered_by(over_it) * line_height) };
        let height = row_top + line_height - seen_top;
        (height > 0.0).then_some((seen_top, height))
    }
}

/// Returns `frame`, the sticky lines of `model` at the place `(geometry, viewport)`, and what each of them shows of the characters that cannot be seen. They
/// are apart because each line is painted over the one below it.
fn with_marks_of_each(
    frame: EditorFrame,
    model: &EditorModel,
    place: (&EditorGeometry, Viewport),
    theme: &Theme,
) -> (EditorFrame, Vec<InvisibleCharacterMarks>) {
    let of_row = |row| {
        let mut alone = EditorFrame { rows: vec![row], ..EditorFrame::default() };
        let marks = InvisibleCharacterMarks::in_frame(model, &alone, place, theme);
        alone.rows.pop().map(|shown| (shown, marks))
    };
    let (rows, marks) = frame.rows.into_iter().filter_map(of_row).unzip();
    (EditorFrame { rows, ..EditorFrame::default() }, marks)
}

/// Paints the sticky lines of `paint` in `bounds`, each over the one below it, and the line at their lower edge (STICKY-010).
fn paint_sticky_lines(bounds: Bounds<Pixels>, paint: &EditorPaint, window: &mut Window, app: &mut App) {
    let (geometry, colors) = (paint.geometry, &paint.colors);
    let at = |left: f32, top: f32| point(bounds.origin.x + px(left), bounds.origin.y + px(top));
    for (row, marks) in paint.sticky_lines.rows.iter().zip(&paint.sticky_invisible_characters).rev() {
        let filled = |width: Pixels| Bounds::new(at(0.0, row.top), size(width, px(geometry.line_height)));
        window.paint_quad(fill(filled(bounds.size.width), to_color(colors.editor_surface)));
        window.paint_quad(fill(filled(px(geometry.indicator_right)), to_color(colors.indicator_margin)));
        paint_note(row, &at, paint, window, app);
        let text_bounds = Bounds::from_corners(at(geometry.text_left, row.top), bounds.bottom_right());
        window.with_content_mask(Some(ContentMask { bounds: text_bounds }), |text_window| {
            paint_classified_text(row, at(row.text_left, row.top), paint, text_window, app);
            marks.paint(colors, &at, text_window);
        });
        paint_line_number(row, &at, paint, window, app);
    }
    let border = px(paint.sticky_lines_border);
    let edge = Bounds::new(point(bounds.origin.x, bounds.bottom() - border), size(bounds.size.width, border));
    window.paint_quad(fill(edge, to_color(colors.sticky_lines_border)));
}

#[cfg(test)]
#[path = "../tests/unit/sticky_lines_view.rs"]
mod tests;
