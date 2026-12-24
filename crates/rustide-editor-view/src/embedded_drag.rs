//! Changing the height of an embedded editor: by command, and by dragging its bottom edge (PEEK-027). Each step of a drag goes through the feature that
//! embedded the editor, which runs a command, so that an agent can do the same.

use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, Context, Div, InteractiveElement as _, IntoElement as _, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Styled as _, div, px,
};
use rustide_editor::{EditorModel, ZoomLevel};
use rustide_theme::ThemeMetrics;
use rustide_user_interface::{ActiveTheme, pointer_capture, to_pixels};

use crate::{
    EditorView,
    editor_geometry::{height_of_rows, rows_to_hold, to_count, to_float},
    editor_view::DEFAULT_PAGE_ROWS,
};

/// How many rows of its text an embedded editor shows at the least height that it can be given (PEEK-027).
const LEAST_TEXT_ROWS: usize = 3;

/// Gives an embedded editor the height that the user drags its bottom edge to, in rows of the host: the feature runs its command for that, which calls
/// [`EditorView::set_embedded_rows`]. It is called while no editor is being changed.
pub type EmbeddedResize = Rc<dyn Fn(usize, &mut App)>;

/// The bottom edge of the editor embedded in an editor.
#[derive(Default)]
pub(crate) struct EmbeddedEdge {
    /// What a drag of the edge calls; without it the edge cannot be dragged.
    resize: Option<EmbeddedResize>,
    /// How far below the edge the pointer holds it, while it is dragged.
    grab: Option<Pixels>,
}

impl EditorView {
    /// Lets the user drag the bottom edge of the editor that is embedded now. Each step of a drag calls `resize` with the rows that the editor gets, which are
    /// within the limits already.
    pub fn set_embedded_resize(&mut self, resize: EmbeddedResize) {
        self.embedding.edge = EmbeddedEdge { resize: Some(resize), grab: None };
    }

    /// Makes the embedded editor `rows` rows of this editor high, with its strip, or as near to that as its least and its greatest height let it (PEEK-027). It
    /// stays as many pixels high when this editor is zoomed.
    ///
    /// # Errors
    ///
    /// Returns why nothing changes: no editor is embedded, or the text of this editor is not open.
    pub fn set_embedded_rows(&mut self, rows: usize, context: &mut Context<'_, Self>) -> Result<(), String> {
        let metrics = ActiveTheme::of(context).metrics;
        let zoom = self.zoom_of_embedded_pane().ok_or_else(|| format!("{} is not open.", self.file_path().display()))?;
        let (least, greatest) = self.embedded_row_limits(&metrics, zoom, context).ok_or_else(|| "No editor is embedded here.".to_owned())?;
        let height = height_of_rows(rows.clamp(least, greatest), &metrics, zoom);
        if let Some(embedded) = self.embedded_mut() {
            embedded.height = height;
        }
        self.fit_embedded(&metrics);
        // Rows below the view may be gone that this editor was scrolled to.
        self.scroll_top = self.scroll_top.min(self.last_scroll_top());
        self.note_top_row();
        self.settle_other_pane();
        context.notify();
        Ok(())
    }

    /// Returns the least and the greatest height of the embedded editor, in rows of this editor at `zoom`: what holds everything around its text and
    /// [`LEAST_TEXT_ROWS`] rows of that, and the whole rows that the text area shows, or a page before it was drawn. The greatest is never below the least.
    fn embedded_row_limits(&self, metrics: &ThemeMetrics, zoom: ZoomLevel, app: &App) -> Option<(usize, usize)> {
        let embedded = self.embedded()?;
        let inside = embedded.editor.read(app);
        let text = height_of_rows(LEAST_TEXT_ROWS, metrics, inside.model().map_or(ZoomLevel::NORMAL, EditorModel::zoom));
        let strip = embedded.strip.as_ref().map_or(0.0, |strip| strip.height);
        let bars = inside.scroll_bar_row_height() + metrics.editor_bottom_bar_height.get();
        let least = rows_to_hold(strip + 2.0 * metrics.embedded_editor_frame.get() + text + bars, metrics, zoom);
        let shown = |bounds: Bounds<Pixels>| to_count((f32::from(bounds.size.height) / height_of_rows(1, metrics, zoom)).floor());
        Some((least, self.text_bounds_of_embedded_pane().map_or(DEFAULT_PAGE_ROWS, shown).max(least)))
    }

    /// Returns what is over the bottom edge of the embedded editor, which the user drags, while the feature lets that.
    pub(crate) fn render_embedded_edge(&self, metrics: &ThemeMetrics, context: &Context<'_, Self>) -> Option<AnyElement> {
        self.embedding.edge.resize.as_ref()?;
        Some(
            edge_strip(metrics)
                .on_mouse_down(MouseButton::Left, context.listener(|view, event, _, press_context| view.press_embedded_edge(event, press_context)))
                .into_any_element(),
        )
    }

    /// Starts a drag of the bottom edge, pressed at `event`. The pane of the embedded editor gets the focus, as with a press on its strip (PEEK-022).
    fn press_embedded_edge(&mut self, event: &MouseDownEvent, context: &mut Context<'_, Self>) {
        self.focus_embedded_pane(context);
        let Some((top, rows, row_height)) = self.drawn_embedded_room() else { return };
        self.embedding.edge.grab = Some(event.position.y - top - px(to_float(rows) * row_height));
        context.notify();
    }

    /// Returns where the room of the embedded editor begins, from the top of the window, how many rows it has, and how high each is, as it was drawn last.
    /// `None` when the pane that the editor's own fields are about does not show the embedded editor.
    fn drawn_embedded_room(&self) -> Option<(Pixels, usize, f32)> {
        if self.held_pane() != self.embedded_pane() {
            return None;
        }
        let (geometry, bounds) = (self.geometry?, self.text_bounds.get()?);
        let gap = self.model()?.outlining().display_map().gap()?;
        Some((bounds.top() + px(self.y_of_row(&geometry, gap.row) + geometry.line_height), gap.rows, geometry.line_height))
    }

    /// Returns the element that follows the pointer anywhere in the window while the bottom edge is dragged, and ends the drag when the button is released or
    /// Esc is pressed, which leaves the edge where it is (DOCK-059).
    pub(crate) fn render_embedded_drag(&self, context: &Context<'_, Self>) -> Option<AnyElement> {
        self.embedding.edge.grab?;
        let (moved, released) = (context.entity(), context.entity());
        Some(pointer_capture(
            move |event, _, app| {
                if let Some((resize, rows)) = moved.update(app, |view, move_context| view.embedded_edge_moved(event, move_context)) {
                    resize(rows, app);
                }
            },
            move |_, _, app| released.update(app, Self::release_embedded_edge),
        ))
    }

    /// Follows the pointer: returns what gives the embedded editor its height, and the rows that the pointer drags the edge to, when these are others than now.
    fn embedded_edge_moved(&mut self, event: &MouseMoveEvent, context: &mut Context<'_, Self>) -> Option<(EmbeddedResize, usize)> {
        if event.pressed_button != Some(MouseButton::Left) {
            // The button was released where the window did not hear of it.
            self.release_embedded_edge(context);
            return None;
        }
        let (grab, resize) = (self.embedding.edge.grab?, self.embedding.edge.resize.clone()?);
        let (top, rows, row_height) = self.drawn_embedded_room()?;
        let dragged_to = to_count((f32::from(event.position.y - grab - top) / row_height).round());
        if dragged_to == rows {
            return None;
        }
        let (least, greatest) = self.embedded_row_limits(&ActiveTheme::of(context).metrics, self.zoom_of_embedded_pane()?, context)?;
        let within = dragged_to.clamp(least, greatest);
        (within != rows).then_some((resize, within))
    }

    /// Ends the drag of the bottom edge.
    fn release_embedded_edge(&mut self, context: &mut Context<'_, Self>) {
        self.embedding.edge.grab = None;
        context.notify();
    }
}

/// Returns the place along the bottom edge of an embedded editor where the user can grab it, with the pointer that says so. It lies over what is under the text
/// there, but is lower than the room below the thumb of the horizontal scroll bar.
fn edge_strip(metrics: &ThemeMetrics) -> Div {
    div()
        .debug_selector(|| "editor-embedded-edge".to_owned())
        .absolute()
        .bottom_0()
        .left_0()
        .w_full()
        .h(to_pixels(metrics.dialog_resize_edge))
        .occlude()
        .cursor_row_resize()
        // A press on the edge leaves the keyboard focus where it is, as one on the divider of a split editor does.
        .on_any_mouse_down(|_, window, _| window.prevent_default())
}

#[cfg(test)]
#[path = "../tests/unit/embedded_drag.rs"]
mod tests;
