//! The scroll bars of the text: how they are drawn, and what a press on one and a drag of its thumb do (OUTPUT-004, OUTPUT-022).

use gpui::{Context, Div, InteractiveElement as _, MouseButton, MouseDownEvent, Pixels, Point};
use rustide_theme::Theme;
use rustide_user_interface::{ScrollAxis, ScrollThumb, TextGeometry};

use crate::{OutputWindow, output_pointer::PointerDrag};

impl OutputWindow {
    /// Returns the scroll bar of `axis` with its `thumb`, for the side of the text area of `geometry`.
    pub(crate) fn render_scroll_bar(axis: ScrollAxis, thumb: ScrollThumb, geometry: &TextGeometry, theme: &Theme, context: &Context<'_, Self>) -> Div {
        let debug_names = match axis {
            ScrollAxis::Vertical => ["output-vertical-scroll-bar", "output-vertical-scroll-thumb"],
            ScrollAxis::Horizontal => ["output-horizontal-scroll-bar", "output-horizontal-scroll-thumb"],
        };
        axis.render(thumb, geometry, theme, debug_names).on_mouse_down(
            MouseButton::Left,
            context.listener(move |this, event: &MouseDownEvent, _, press_context| this.press_scroll_bar(axis, event, press_context)),
        )
    }

    /// Grabs the thumb of the scroll bar of `axis` when the press `event` is on it, or scrolls by a page towards the press.
    fn press_scroll_bar(&mut self, axis: ScrollAxis, event: &MouseDownEvent, context: &mut Context<'_, Self>) {
        let Some(geometry) = self.geometry else { return };
        let (shown, reading) = self.service.read(context).chosen_text();
        let thumb = axis.thumb(&reading, &shown, &geometry);
        let pressed = axis.along(event.position, &geometry);
        if thumb.contains(pressed) {
            self.drag = Some(PointerDrag::Thumb { axis, grabbed_at: pressed - thumb.start });
            context.notify();
            return;
        }
        self.change_reading(context, |changed, snapshot| axis.scroll_towards(pressed, changed, snapshot, &geometry));
    }

    /// Scrolls to where the thumb of the scroll bar of `axis`, grabbed `grabbed_at` from its start, is under the pointer at `position`.
    pub(crate) fn drag_thumb(&mut self, axis: ScrollAxis, grabbed_at: f32, position: Point<Pixels>, context: &mut Context<'_, Self>) {
        let Some(geometry) = self.geometry else { return };
        let start = axis.along(position, &geometry) - grabbed_at;
        self.change_reading(context, |changed, snapshot| axis.drag_to(start, changed, snapshot, &geometry));
    }
}
