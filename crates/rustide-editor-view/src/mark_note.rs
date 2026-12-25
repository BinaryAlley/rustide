//! Drawing what a feature has put behind the line of its mark as a [`MarkNote`]: the icon in the text, and the window that points at it (DEBUGRUN-060,
//! DEBUGRUN-061).

use gpui::{
    AnyElement, App, AvailableSpace, Bounds, CursorStyle, ElementId, Hsla, InteractiveElement as _, IntoElement as _, MouseButton, ParentElement as _,
    PathBuilder, Pixels, Point, SharedString, Size, StatefulInteractiveElement as _, Styled as _, Window, canvas, deferred, div, point, px, size,
};
use rustide_commands::CommandArguments;
use rustide_editor::{EditorModel, visual_column};
use rustide_text::LineIndex;
use rustide_theme::{LogicalPixels, Theme};
use rustide_user_interface::{CommandDispatcher, MarkNote, NoteWindow, TooltipView, icon_of_size, to_color, to_pixels};

use crate::{
    EditorView,
    completion_popup::POPUP_PRIORITY,
    editor_geometry::{EditorGeometry, to_float},
    editor_painter::EditorPaint,
};

/// The drawing order of the window: what opens at the caret, such as the completion list, lies over it.
const WINDOW_PRIORITY: usize = POPUP_PRIORITY - 1;

/// Where the window belongs.
struct WindowPlace {
    /// Where the icon is in the window of Rustide; for a line out of view, at the edge of the text where that line went.
    icon: Bounds<Pixels>,
    /// Whether the line is in view, so that a tip can point at the icon.
    is_line_in_view: bool,
    /// The left edge of the text area, which the window does not go beyond.
    left_limit: Pixels,
}

impl EditorView {
    /// Returns how far right of the text area's left edge the text of the line `number`, counted from one, ends.
    pub(crate) fn line_end_x(&self, model: &EditorModel, geometry: &EditorGeometry, number: usize) -> Option<f32> {
        let snapshot = model.snapshot();
        let line_end = snapshot.line_end(LineIndex::new(number.saturating_sub(1)))?;
        let end_column = to_float(visual_column(&snapshot, line_end, model.settings().column_layout()));
        Some(geometry.x_of_column(end_column, self.scroll_left))
    }

    /// Returns the icon of the note behind its line, over the text canvas and cut off where the text is, or `None` while no line in view has one. A click runs
    /// the command of the note and leaves the caret alone.
    pub(crate) fn render_mark_note(&self, model: &EditorModel, paint: &EditorPaint, theme: &Theme, window: &Window) -> Option<AnyElement> {
        let geometry = &paint.geometry;
        let notes = self.marks.notes_after_lines(model, &paint.frame);
        let (row, note) = notes.first()?;
        let left = self.line_end_x(model, geometry, row.number)? - geometry.text_left + theme.metrics.mark_note_gap.get() * geometry.scale;
        let side = theme.metrics.icon_size.get() * geometry.scale;
        let command = note.command;
        let drawn = div()
            .id(ElementId::Name(SharedString::new_static("editor-mark-note")))
            .debug_selector(|| "editor-mark-note".to_owned())
            .absolute()
            .left(px(left))
            .top(px(row.top + (geometry.line_height - side) / 2.0))
            .size(px(side))
            .cursor(CursorStyle::PointingHand)
            .tooltip(TooltipView::builder(note.tooltip.clone()))
            .on_mouse_down(MouseButton::Left, move |_, _, press_app| {
                press_app.stop_propagation();
                press_app.defer(move |app| {
                    CommandDispatcher::run(command, &CommandArguments::default(), app);
                });
            })
            .child(icon_of_size(note.icon, LogicalPixels::new(side), window));
        let area = div().absolute().left(px(geometry.text_left)).right(px(paint.scroll_bar.0)).top_0().bottom_0().overflow_hidden();
        Some(area.child(drawn).into_any_element())
    }

    /// Returns the open window of the note with its tip, below the line or above it when there is no room below, or `None` while none is open or its line is out
    /// of view and it is not pinned.
    pub(crate) fn render_note_window(&self, theme: &Theme, window: &Window) -> Option<AnyElement> {
        let model = self.model()?;
        let (note, place) = self.placed_window(model, theme)?;
        let NoteWindow { view, is_pinned, .. } = note.popup.as_ref()?;
        if !place.is_line_in_view && !is_pinned {
            return None;
        }
        let room = window.viewport_size();
        let (metrics, colors) = (&theme.metrics, &theme.colors);
        let (tip_height, offset) = (to_pixels(metrics.mark_note_tip_height), to_pixels(metrics.mark_note_window_offset));
        let (fill, border) = (to_color(colors.note_window_fill), to_color(colors.note_window_border));
        // The window takes the pointer from the text beneath it, so a click on it does not move the caret.
        let mut content = div().occlude().child(view.clone()).into_any_element();
        let placed = canvas(
            move |_, prepaint_window, app| {
                let taken = content.layout_as_root(Size::new(AvailableSpace::MaxContent, AvailableSpace::MaxContent), prepaint_window, app);
                let (below, above) = (place.icon.bottom() + tip_height, place.icon.top() - tip_height - taken.height);
                let is_below = below + taken.height <= room.height || above < px(0.0);
                let left = (place.icon.left() - offset).max(place.left_limit).min(room.width - taken.width).max(px(0.0));
                content.prepaint_at(point(left, if is_below { below } else { above }), prepaint_window, app);
                let tip = place.is_line_in_view.then(|| {
                    let top = if is_below { below - tip_height } else { place.icon.top() - tip_height };
                    let area = Bounds::new(point(place.icon.center().x, top), size(tip_height, tip_height));
                    let mut drawn = tip_element(is_below, fill, border);
                    drawn.prepaint_as_root(area.origin, area.size.map(AvailableSpace::Definite), prepaint_window, app);
                    drawn
                });
                (content, tip)
            },
            |_, (mut drawn, tip), paint_window, app| {
                drawn.paint(paint_window, app);
                if let Some(mut pointing) = tip {
                    pointing.paint(paint_window, app);
                }
            },
        );
        Some(deferred(placed.absolute().size_0()).with_priority(WINDOW_PRIORITY).into_any_element())
    }

    /// Returns the key context that the text has for the window of a note, while one is open and nothing else is open in the text that takes the same keys.
    pub(crate) fn note_key_context(&self) -> Option<&'static str> {
        if self.completion.is_open() || self.information.is_open() || self.corner.corner_box().is_some() {
            return None;
        }
        let (note, _) = self.marks.placed_note(self.model()?)?;
        note.popup.as_ref().map(|open| open.key_context)
    }

    /// Returns the note of the text of `model` with the place for its window.
    fn placed_window(&self, model: &EditorModel, theme: &Theme) -> Option<(&MarkNote, WindowPlace)> {
        let (geometry, bounds) = (self.geometry?, self.text_bounds.get()?);
        let (note, end) = self.marks.placed_note(model)?;
        let line = model.snapshot().line_of(end);
        let top = self.y_of_row(&geometry, model.outlining().display_map().row_of_line(line));
        let height = f32::from(bounds.size.height);
        let last_top = (height - geometry.line_height).max(0.0);
        let left = self.line_end_x(model, &geometry, line.get().saturating_add(1))? + theme.metrics.mark_note_gap.get() * geometry.scale;
        let origin: Point<Pixels> = bounds.origin + point(px(left), px(top.clamp(0.0, last_top)));
        let icon = Bounds::new(origin, size(px(theme.metrics.icon_size.get() * geometry.scale), px(geometry.line_height)));
        let is_line_in_view = top + geometry.line_height > 0.0 && top < height;
        Some((note, WindowPlace { icon, is_line_in_view, left_limit: bounds.origin.x }))
    }
}

/// Returns the tip of a window that stands below its line when `is_below` says so, or above it: a corner in the colors of the window that opens its border and
/// points at the icon.
fn tip_element(is_below: bool, fill: Hsla, border: Hsla) -> AnyElement {
    let paint = move |bounds: Bounds<Pixels>, (): (), window: &mut Window, _: &mut App| {
        // It goes one pixel into the window, so that the border has a gap there.
        let (apex_y, base_y) = if is_below { (bounds.top(), bounds.bottom() + px(1.0)) } else { (bounds.bottom(), bounds.top() - px(1.0)) };
        let [apex, near, far] = [point(bounds.left(), apex_y), point(bounds.left(), base_y), point(bounds.right(), base_y)];
        let mut inside = PathBuilder::fill();
        let mut edges = PathBuilder::stroke(px(1.0));
        for builder in [&mut inside, &mut edges] {
            builder.move_to(near);
            builder.line_to(apex);
            builder.line_to(far);
        }
        inside.close();
        for (builder, color) in [(inside, fill), (edges, border)] {
            match builder.build() {
                Ok(path) => window.paint_path(path, color),
                Err(error) => tracing::debug!(%error, "the tip of a window in the text could not be drawn"),
            }
        }
    };
    div().size_full().debug_selector(|| "editor-mark-note-tip".to_owned()).child(canvas(|_, _, _| {}, paint).size_full()).into_any_element()
}
