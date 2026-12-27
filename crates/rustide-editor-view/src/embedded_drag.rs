//! Changing the height of an embedded editor: by command, and by dragging its bottom or its top edge (PEEK-027). Each step of a drag goes through the feature
//! that embedded the editor, which runs a command, so that an agent can do the same.

use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, Context, Div, InteractiveElement as _, IntoElement as _, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Styled as _, div, px,
};
use rustide_editor::ZoomLevel;
use rustide_text::ComparedSide;
use rustide_theme::ThemeMetrics;
use rustide_user_interface::{ActiveTheme, pointer_capture, to_pixels};

use crate::{
    EditorView,
    editor_geometry::{RowSize, height_of_rows, rows_to_hold, to_count, to_float},
    editor_view::DEFAULT_PAGE_ROWS,
    embedded_part::EmbeddedPart,
};

/// How many rows of its text an embedded editor shows at the least height that it can be given (PEEK-027).
const LEAST_TEXT_ROWS: usize = 3;

/// Gives an embedded editor the height that the user drags one of its edges to, in rows of the host: the feature runs its command for that, which calls
/// [`EditorView::set_embedded_rows`]. It is called while no editor is being changed.
pub type EmbeddedResize = Rc<dyn Fn(usize, &mut App)>;

/// The edges of the editor embedded in an editor.
#[derive(Default)]
pub(crate) struct EmbeddedEdges {
    /// What a drag of an edge calls; without it the edges cannot be dragged.
    resize: Option<EmbeddedResize>,
    /// The edge that is dragged.
    held: Option<HeldEdge>,
}

/// An edge of an embedded editor that can be dragged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EmbeddedEdge {
    /// The line below the strip. The editor stays below its line, so the host scrolls by the rows that it gains or loses.
    Top,
    /// The line at the bottom.
    Bottom,
}

/// An edge while it is dragged.
#[derive(Debug, Clone, Copy, PartialEq)]
struct HeldEdge {
    /// Which edge it is.
    edge: EmbeddedEdge,
    /// How far below the edge the pointer holds it.
    grab: Pixels,
    /// How many rows the host could not scroll up at the start of its text, for a drag of the top edge down. The editor lost them at its bottom instead, and
    /// gets them back there first.
    missing: f32,
}

/// Where the room of the embedded editor was drawn last.
#[derive(Debug, Clone, Copy, PartialEq)]
struct DrawnRoom {
    /// Where it begins, from the top of the window.
    top: Pixels,
    /// How many rows of the host it has.
    rows: usize,
    /// How high each is.
    row_height: f32,
}

impl EditorView {
    /// Lets the user drag the bottom and the top edge of the editor that is embedded now. Each step of a drag calls `resize` with the rows that the editor
    /// gets, which are within the limits already.
    pub fn set_embedded_resize(&mut self, resize: EmbeddedResize) {
        self.embedding.edges = EmbeddedEdges { resize: Some(resize), held: None };
    }

    /// Makes the embedded editor `rows` rows of this editor high, with its strip, or as near to that as its least and its greatest height let it (PEEK-027). It
    /// stays as many pixels high when this editor is zoomed.
    ///
    /// # Errors
    ///
    /// Returns why nothing changes: no editor is embedded, or the text of this editor is not open.
    pub fn set_embedded_rows(&mut self, rows: usize, context: &mut Context<'_, Self>) -> Result<(), String> {
        let metrics = ActiveTheme::of(context).metrics;
        let size = self.row_size_of_embedded_pane().ok_or_else(|| format!("{} is not open.", self.file_path().display()))?;
        let (least, greatest) = self.embedded_row_limits(&metrics, size, context).ok_or_else(|| "No editor is embedded here.".to_owned())?;
        let height = height_of_rows(rows.clamp(least, greatest), &metrics, size);
        if let Some(embedded) = self.embedded_part_mut() {
            embedded.set_height(height);
        }
        self.fit_embedded(&metrics);
        // Rows below the view may be gone that this editor was scrolled to.
        self.scroll_top = self.scroll_top.min(self.last_scroll_top());
        self.note_top_row();
        self.settle_other_pane();
        context.notify();
        Ok(())
    }

    /// Returns the least and the greatest height of the embedded editor or comparison, in rows of this editor at `size`: what holds everything around its
    /// text and [`LEAST_TEXT_ROWS`] rows of that, and the whole rows that the text area shows, or a page before it was drawn. The greatest is never below the
    /// least. Another box has none: its height is that of its content.
    fn embedded_row_limits(&self, metrics: &ThemeMetrics, size: RowSize, app: &App) -> Option<(usize, usize)> {
        let (editor, above) = match self.embedded() {
            Some(embedded) => (embedded.editor.clone(), 0.0),
            None => (self.peeked_comparison()?.read(app).editor(ComparedSide::Right).clone(), metrics.comparison_upper_line_height.get()),
        };
        let inside = editor.read(app);
        let text = height_of_rows(LEAST_TEXT_ROWS, metrics, inside.model().map_or_else(|| ZoomLevel::NORMAL.into(), RowSize::of));
        let strip = self.embedded_strip_height() + above;
        let bars = inside.scroll_bar_row_height() + metrics.editor_bottom_bar_height.get();
        let least = rows_to_hold(strip + 2.0 * metrics.embedded_editor_frame.get() + text + bars, metrics, size);
        let shown = |bounds: Bounds<Pixels>| to_count((f32::from(bounds.size.height) / height_of_rows(1, metrics, size)).floor());
        Some((least, self.text_bounds_of_embedded_pane().map_or(DEFAULT_PAGE_ROWS, shown).max(least)))
    }

    /// Returns what is over the edges of the embedded editor, which the user drags, while the feature lets that.
    pub(crate) fn render_embedded_edges(&self, metrics: &ThemeMetrics, context: &Context<'_, Self>) -> Vec<AnyElement> {
        if self.embedding.edges.resize.is_none() {
            return Vec::new();
        }
        let strip_height = px(self.embedded_strip_height());
        let edge = |edge: EmbeddedEdge| {
            let pressed = context.listener(move |view, event: &MouseDownEvent, _, press_context| view.press_embedded_edge(edge, event, press_context));
            edge_strip(edge, metrics).on_mouse_down(MouseButton::Left, pressed)
        };
        vec![edge(EmbeddedEdge::Top).top(strip_height).into_any_element(), edge(EmbeddedEdge::Bottom).bottom_0().into_any_element()]
    }

    /// Returns how high the strip above the embedded editor is, in pixels.
    fn embedded_strip_height(&self) -> f32 {
        self.embedded_part().and_then(EmbeddedPart::strip).map_or(0.0, |strip| strip.height)
    }

    /// Starts a drag of `edge`, pressed at `event`. The pane of the embedded editor gets the focus, as with a press on its strip (PEEK-022).
    fn press_embedded_edge(&mut self, edge: EmbeddedEdge, event: &MouseDownEvent, context: &mut Context<'_, Self>) {
        self.focus_embedded_pane(context);
        let Some(room) = self.drawn_embedded_room() else { return };
        self.embedding.edges.held = Some(HeldEdge { edge, grab: event.position.y - self.place_of_edge(edge, room), missing: 0.0 });
        context.notify();
    }

    /// Returns where `edge` of the embedded editor is, from the top of the window, whose room is `room`.
    fn place_of_edge(&self, edge: EmbeddedEdge, room: DrawnRoom) -> Pixels {
        match edge {
            EmbeddedEdge::Top => room.top + px(self.embedded_strip_height()),
            EmbeddedEdge::Bottom => room.top + px(to_float(room.rows) * room.row_height),
        }
    }

    /// Returns the room of the embedded editor as it was drawn last. `None` when the pane that the editor's own fields are about does not show the embedded
    /// editor.
    fn drawn_embedded_room(&self) -> Option<DrawnRoom> {
        if self.held_pane() != self.embedded_pane() {
            return None;
        }
        let (geometry, bounds) = (self.geometry?, self.text_bounds.get()?);
        let gap = self.model()?.outlining().display_map().gap()?;
        Some(DrawnRoom { top: bounds.top() + px(self.y_of_row(&geometry, gap.row) + geometry.line_height), rows: gap.rows, row_height: geometry.line_height })
    }

    /// Returns the element that follows the pointer anywhere in the window while an edge is dragged, and ends the drag when the button is released or Esc is
    /// pressed, which leaves the edge where it is (DOCK-059).
    pub(crate) fn render_embedded_drag(&self, context: &Context<'_, Self>) -> Option<AnyElement> {
        self.embedding.edges.held?;
        let (moved, released) = (context.entity(), context.entity());
        Some(pointer_capture(
            move |event, _, app| {
                if let Some((resize, before, rows)) = moved.update(app, |view, move_context| view.embedded_edge_moved(event, move_context)) {
                    resize(rows, app);
                    moved.update(app, |view, move_context| view.scroll_with_top_edge(before, move_context));
                }
            },
            move |_, _, app| released.update(app, Self::release_embedded_edge),
        ))
    }

    /// Follows the pointer: returns what gives the embedded editor its height, the rows that it has, and those that the pointer drags the edge to, when these
    /// are others.
    fn embedded_edge_moved(&mut self, event: &MouseMoveEvent, context: &mut Context<'_, Self>) -> Option<(EmbeddedResize, usize, usize)> {
        if event.pressed_button != Some(MouseButton::Left) {
            // The button was released where the window did not hear of it.
            self.release_embedded_edge(context);
            return None;
        }
        let (held, resize) = (self.embedding.edges.held?, self.embedding.edges.resize.clone()?);
        let room = self.drawn_embedded_room()?;
        let rows_down = f32::from(event.position.y - held.grab - self.place_of_edge(held.edge, room)) / room.row_height;
        let dragged_to = match held.edge {
            EmbeddedEdge::Top => to_float(room.rows) - (rows_down - held.missing),
            EmbeddedEdge::Bottom => to_float(room.rows) + rows_down,
        };
        let (least, greatest) = self.embedded_row_limits(&ActiveTheme::of(context).metrics, self.row_size_of_embedded_pane()?, context)?;
        let within = to_count(dragged_to.round()).clamp(least, greatest);
        (within != room.rows).then_some((resize, room.rows, within))
    }

    /// Scrolls this editor by the rows that the embedded editor gained or lost since it had `before`, while its top edge is dragged, so that its bottom edge
    /// stays where it is on the screen. What cannot be scrolled at the start of the text is taken note of (PEEK-027).
    fn scroll_with_top_edge(&mut self, before: usize, context: &mut Context<'_, Self>) {
        let Some(held) = self.embedding.edges.held.filter(|held| held.edge == EmbeddedEdge::Top) else { return };
        let Some((_, rows)) = self.embedded_place() else { return };
        let wanted = self.scroll_top - held.missing + to_float(rows) - to_float(before);
        self.scroll_to(wanted, self.scroll_left);
        self.embedding.edges.held = Some(HeldEdge { missing: (-wanted).max(0.0), ..held });
        context.notify();
    }

    /// Ends the drag of an edge.
    fn release_embedded_edge(&mut self, context: &mut Context<'_, Self>) {
        self.embedding.edges.held = None;
        context.notify();
    }
}

/// Returns the place along `edge` of an embedded editor where the user can grab it, with the pointer that says so. It lies over what is under the text there,
/// but is lower than the room below the thumb of the horizontal scroll bar.
fn edge_strip(edge: EmbeddedEdge, metrics: &ThemeMetrics) -> Div {
    let selector = match edge {
        EmbeddedEdge::Top => "editor-embedded-top-edge",
        EmbeddedEdge::Bottom => "editor-embedded-edge",
    };
    div()
        .debug_selector(move || selector.to_owned())
        .absolute()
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
