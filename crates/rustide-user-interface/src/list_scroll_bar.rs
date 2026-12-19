//! The [`ListScrollBar`] type: the vertical scroll bar of a list, or of anything else that scrolls.

use gpui::{
    AnyElement, App, Bounds, Context, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement as _,
    Pixels, ScrollHandle, SharedString, Styled as _, Window, canvas, div, fill, point, px, size,
};
use rustide_theme::Theme;

use crate::{ScrollThumb, pointer_capture, to_color};

/// The width of the scroll bar's thumb.
const THUMB_WIDTH: f32 = 9.0;

/// The shortest the thumb gets.
const MINIMUM_THUMB: f32 = 20.0;

/// The scroll bar of a list, with the drag of its thumb that is under way. The list's view keeps it and draws it at the list's right edge. A page that scrolls
/// as a whole has the same one.
#[derive(Debug, Default)]
pub(crate) struct ListScrollBar {
    /// While the thumb is dragged: the pointer's y position and the scroll offset when the drag started.
    thumb_drag: Option<(Pixels, Pixels)>,
}

impl ListScrollBar {
    /// The width of the scroll bar.
    pub(crate) const WIDTH: f32 = 17.0;

    /// Returns whether the rows of the list that `scroll` scrolls did not all fit when it was last laid out.
    pub(crate) fn is_needed(scroll: &ScrollHandle) -> bool {
        thumb_of(scroll).is_some()
    }

    /// Returns an element without a size that draws the view of `context` again when the scroll bar, which is drawn now when `is_drawn`, turns out to be needed
    /// or not needed any more. It comes after what `scroll` scrolls, because that is known only once it was laid out.
    pub(crate) fn keep_in_step<V: 'static>(scroll: &ScrollHandle, is_drawn: bool, context: &Context<'_, V>) -> impl IntoElement + use<V> {
        let (scroll, view) = (scroll.clone(), context.weak_entity());
        let check = move |_: Bounds<Pixels>, _: &mut Window, app: &mut App| {
            if Self::is_needed(&scroll) != is_drawn {
                app.defer(move |later_app| {
                    if view.update(later_app, |_, view_context| view_context.notify()).is_err() {
                        tracing::debug!("a view with a scroll bar is gone");
                    }
                });
            }
        };
        canvas(check, |_, (), _, _| {}).absolute().size_0()
    }

    /// Returns the scroll bar of the list that `scroll` scrolls, for the right edge of the element around it, as tall as that element. `bar_of` returns the
    /// scroll bar of the view it is drawn in, and `selector` is its debug selector. The thumb is placed when it is painted, after the list has been laid out,
    /// so it does not lag behind the rows. While it is dragged, the pointer is followed anywhere in the window.
    pub(crate) fn render<V: 'static>(
        &self,
        scroll: &ScrollHandle,
        selector: impl Into<SharedString>,
        bar_of: fn(&mut V) -> &mut Self,
        theme: &Theme,
        context: &Context<'_, V>,
    ) -> AnyElement {
        let handle = scroll.clone();
        let painted_handle = handle.clone();
        let thumb_color = to_color(theme.colors.scroll_bar_thumb);
        let thumb = canvas(
            |_, _, _| {},
            move |bounds, (), window, _| {
                let Some((top, length)) = thumb_of(&painted_handle) else { return };
                let origin = point(bounds.left() + px((Self::WIDTH - THUMB_WIDTH) / 2.0), bounds.top() + px(top));
                window.paint_quad(fill(Bounds::new(origin, size(px(THUMB_WIDTH), px(length))), thumb_color));
            },
        )
        .size_full();
        let dragged_scroll = scroll.clone();
        let selector = selector.into();
        let drag = self.is_dragged().then(|| {
            pointer_capture(
                context.listener(move |view, event: &MouseMoveEvent, _, listener_context| {
                    bar_of(view).drag(&dragged_scroll, event);
                    listener_context.notify();
                }),
                context.listener(move |view, _: &MouseUpEvent, _, listener_context| {
                    bar_of(view).thumb_drag = None;
                    listener_context.notify();
                }),
            )
        });
        div()
            .id(selector.clone())
            .debug_selector(move || selector.to_string())
            .absolute()
            .top_0()
            .right_0()
            .w(px(Self::WIDTH))
            .h_full()
            .bg(to_color(theme.colors.scroll_bar_track))
            .child(thumb)
            .children(drag)
            .on_mouse_down(
                MouseButton::Left,
                context.listener(move |view, event: &MouseDownEvent, _, listener_context| {
                    let Some((top, length)) = thumb_of(&handle) else { return };
                    let pressed = f32::from(event.position.y - handle.bounds().top());
                    if (top..top + length).contains(&pressed) {
                        listener_context.stop_propagation();
                        bar_of(view).thumb_drag = Some((event.position.y, handle.offset().y));
                        listener_context.notify();
                    }
                }),
            )
            .into_any_element()
    }

    /// Returns whether the thumb is being dragged.
    pub(crate) const fn is_dragged(&self) -> bool {
        self.thumb_drag.is_some()
    }

    /// Scrolls the list that `scroll` scrolls to where `event` drags the thumb. The drag is over when the button was released outside the window.
    fn drag(&mut self, scroll: &ScrollHandle, event: &MouseMoveEvent) {
        let Some((start_y, start_offset)) = self.thumb_drag else { return };
        if event.pressed_button != Some(MouseButton::Left) {
            self.thumb_drag = None;
            return;
        }
        let maximum = f32::from(scroll.max_offset().y);
        let travel = f32::from(scroll.bounds().size.height) - thumb_of(scroll).map_or(0.0, |(_, length)| length);
        if travel > 0.0 {
            let moved = f32::from(event.position.y - start_y) * maximum / travel;
            scroll.set_offset(point(scroll.offset().x, px((f32::from(start_offset) - moved).clamp(-maximum, 0.0))));
        }
    }
}

/// Returns the top and the length of the thumb for the list that `handle` scrolls, from the top of the list, or `None` when every row fits.
fn thumb_of(handle: &ScrollHandle) -> Option<(f32, f32)> {
    let maximum = f32::from(handle.max_offset().y);
    let viewport = f32::from(handle.bounds().size.height);
    if maximum <= 0.0 || viewport <= 0.0 {
        return None;
    }
    let thumb = ScrollThumb::new(-f32::from(handle.offset().y) / maximum, viewport / (viewport + maximum), viewport, MINIMUM_THUMB);
    Some((thumb.start, thumb.length))
}
