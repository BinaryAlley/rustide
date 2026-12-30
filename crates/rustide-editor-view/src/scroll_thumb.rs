//! The [`VerticalThumb`] type: the thumb of the vertical scroll bar, for the pointer.

use gpui::{App, Bounds, Hitbox, HitboxBehavior, MouseMoveEvent, Pixels, Window};

use crate::{
    EditorView,
    editor_painter::{EditorPaint, vertical_thumb_place},
    editor_view::PointerDrag,
};

/// Where the thumb of the vertical scroll bar takes the pointer, while there is one. The horizontal one is an element of its own.
pub(crate) struct VerticalThumb(Option<Hitbox>);

impl VerticalThumb {
    /// Creates that of the bar which `paint` paints at the right of `bounds`.
    pub(crate) fn new(bounds: Bounds<Pixels>, paint: &EditorPaint, window: &mut Window) -> Self {
        Self(vertical_thumb_place(bounds, paint).map(|place| window.insert_hitbox(place, HitboxBehavior::Normal)))
    }

    /// Returns whether the thumb is lighter than usual: under the pointer, and while it is dragged (SCROLLBAR-001).
    pub(crate) fn is_lit(&self, paint: &EditorPaint, window: &Window, app: &App) -> bool {
        self.is_hovered(window) || (paint.is_pane_with_focus && paint.view.read(app).holds_vertical_thumb())
    }

    /// Draws the text of `paint` again when the pointer comes to the thumb or leaves it.
    pub(crate) fn watch(self, paint: &EditorPaint, window: &mut Window) {
        let (view, was_hovered) = (paint.view.clone(), self.is_hovered(window));
        window.on_mouse_event(move |_: &MouseMoveEvent, phase, event_window, app| {
            if phase.bubble() && self.is_hovered(event_window) != was_hovered {
                view.update(app, |_, context| context.notify());
            }
        });
    }

    /// Returns whether the pointer is on the thumb.
    fn is_hovered(&self, window: &Window) -> bool {
        self.0.as_ref().is_some_and(|hitbox| hitbox.is_hovered(window))
    }
}

impl EditorView {
    /// Returns whether the thumb of the vertical scroll bar is dragged in the pane with the focus.
    fn holds_vertical_thumb(&self) -> bool {
        matches!(self.drag, Some(PointerDrag::Thumb(_)))
    }
}
