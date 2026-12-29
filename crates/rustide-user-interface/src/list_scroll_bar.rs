//! The [`ListScrollBar`] type: a scroll bar of a list, or of anything else that scrolls, and the [`Scrolled`] trait of what it scrolls.

use std::{cell::Cell, rc::Rc};

use gpui::{
    Along as _, AnyElement, App, Axis, Bounds, Context, InteractiveElement as _, IntoElement, ListState, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ParentElement as _, Pixels, Point, ScrollHandle, SharedString, Styled as _, Window, canvas, div, fill, point, px, size,
};
use rustide_theme::Theme;

use crate::{ScrollThumb, pointer_capture, to_color};

/// The width of the scroll bar's thumb.
const THUMB_WIDTH: f32 = 9.0;

/// The shortest the thumb gets.
const MINIMUM_THUMB: f32 = 20.0;

/// What a [`ListScrollBar`] scrolls: something whose rows gpui lays out all at once or with one height, or a list whose parts have heights of their own.
pub trait Scrolled: Clone + 'static {
    /// Returns how far it can be scrolled.
    fn maximum_offset(&self) -> Point<Pixels>;
    /// Returns how far it is scrolled now; the numbers are negative.
    fn current_offset(&self) -> Point<Pixels>;
    /// Scrolls it to `offset`, which is negative.
    fn scroll_to_offset(&self, offset: Point<Pixels>);
    /// Returns where it was drawn last.
    fn viewport(&self) -> Bounds<Pixels>;
}

impl Scrolled for ScrollHandle {
    fn maximum_offset(&self) -> Point<Pixels> {
        self.max_offset()
    }

    fn current_offset(&self) -> Point<Pixels> {
        self.offset()
    }

    fn scroll_to_offset(&self, offset: Point<Pixels>) {
        self.set_offset(offset);
    }

    fn viewport(&self) -> Bounds<Pixels> {
        self.bounds()
    }
}

impl Scrolled for ListState {
    fn maximum_offset(&self) -> Point<Pixels> {
        self.max_offset_for_scrollbar()
    }

    fn current_offset(&self) -> Point<Pixels> {
        self.scroll_px_offset_for_scrollbar()
    }

    fn scroll_to_offset(&self, offset: Point<Pixels>) {
        self.set_offset_from_scrollbar(offset);
    }

    fn viewport(&self) -> Bounds<Pixels> {
        self.viewport_bounds()
    }
}

/// A scroll bar of a list, with the drag of its thumb that is under way. The list's view keeps it and draws it at the list's right edge, or at its bottom for
/// scrolling to the side. A page that scrolls as a whole has the same one. The default one scrolls up and down.
#[derive(Debug)]
pub struct ListScrollBar {
    /// The direction in which it scrolls.
    axis: Axis,
    /// While the thumb is dragged: the pointer's position and the scroll offset in that direction when the drag started.
    thumb_drag: Option<(Pixels, Pixels)>,
}

impl Default for ListScrollBar {
    fn default() -> Self {
        Self { axis: Axis::Vertical, thumb_drag: None }
    }
}

impl ListScrollBar {
    /// The width of the scroll bar, or its height when it scrolls to the side.
    pub const WIDTH: f32 = 17.0;

    /// Creates the scroll bar that scrolls to the side.
    pub const fn horizontal() -> Self {
        Self { axis: Axis::Horizontal, thumb_drag: None }
    }

    /// Returns whether what `scroll` scrolls did not all fit in the direction of the scroll bar when it was last laid out.
    pub fn is_needed(&self, scroll: &impl Scrolled) -> bool {
        thumb_of(scroll, self.axis).is_some()
    }

    /// Returns an element without a size that draws the view of `context` again when the scroll bar, which is drawn now when `is_drawn`, turns out to be needed
    /// or not needed any more. It comes after what `scroll` scrolls, because that is known only once it was laid out.
    pub fn keep_in_step<V: 'static, S: Scrolled>(&self, scroll: &S, is_drawn: bool, context: &Context<'_, V>) -> impl IntoElement + use<V, S> {
        let (axis, scroll, view) = (self.axis, scroll.clone(), context.weak_entity());
        let check = move |_: Bounds<Pixels>, _: &mut Window, app: &mut App| {
            if thumb_of(&scroll, axis).is_some() != is_drawn {
                app.defer(move |later_app| {
                    if view.update(later_app, |_, view_context| view_context.notify()).is_err() {
                        tracing::debug!("a view with a scroll bar is gone");
                    }
                });
            }
        };
        canvas(check, |_, (), _, _| {}).absolute().size_0()
    }

    /// Returns the scroll bar of the list that `scroll` scrolls, for the right edge of the element around it, as tall as that element, or for its bottom edge
    /// and as wide. `bar_of` returns the scroll bar of the view it is drawn in, and `selector` is its debug selector. The thumb is placed when it is painted,
    /// after the list has been laid out, so it does not lag behind the rows. While it is dragged, the pointer is followed anywhere in the window.
    pub fn render<V: 'static>(
        &self,
        scroll: &impl Scrolled,
        selector: impl Into<SharedString>,
        bar_of: impl for<'view> Fn(&'view mut V) -> &'view mut Self + Clone + 'static,
        theme: &Theme,
        context: &Context<'_, V>,
    ) -> AnyElement {
        let (axis, handle) = (self.axis, scroll.clone());
        let painted_handle = handle.clone();
        let thumb_color = to_color(theme.colors.scroll_bar_thumb);
        // Two lists can have one handle, which knows only the place of one of them, so the pointer is measured from the scroll bar itself.
        let pressed_origin = Rc::new(Cell::new(Point::default()));
        let painted_origin = Rc::clone(&pressed_origin);
        let thumb = canvas(
            move |bounds, _, _| painted_origin.set(bounds.origin),
            move |bounds, (), window, _| {
                let Some((start, length)) = thumb_of(&painted_handle, axis) else { return };
                let (start, length, beside, width) = (px(start), px(length), px((Self::WIDTH - THUMB_WIDTH) / 2.0), px(THUMB_WIDTH));
                let (origin, extent) = match axis {
                    Axis::Vertical => (point(beside, start), size(width, length)),
                    Axis::Horizontal => (point(start, beside), size(length, width)),
                };
                window.paint_quad(fill(Bounds::new(bounds.origin + origin, extent), thumb_color));
            },
        )
        .size_full();
        let dragged_scroll = scroll.clone();
        let (moved_bar, released_bar) = (bar_of.clone(), bar_of.clone());
        let selector = selector.into();
        let drag = self.is_dragged().then(|| {
            pointer_capture(
                context.listener(move |view, event: &MouseMoveEvent, _, listener_context| {
                    moved_bar(view).drag(&dragged_scroll, event);
                    listener_context.notify();
                }),
                context.listener(move |view, _: &MouseUpEvent, _, listener_context| {
                    released_bar(view).thumb_drag = None;
                    listener_context.notify();
                }),
            )
        });
        let place = div().id(selector.clone()).debug_selector(move || selector.to_string()).absolute();
        let placed = match axis {
            Axis::Vertical => place.top_0().right_0().w(px(Self::WIDTH)).h_full(),
            Axis::Horizontal => place.bottom_0().left_0().h(px(Self::WIDTH)).w_full(),
        };
        placed
            .bg(to_color(theme.colors.scroll_bar_track))
            .child(thumb)
            .children(drag)
            .on_mouse_down(
                MouseButton::Left,
                context.listener(move |view, event: &MouseDownEvent, _, listener_context| {
                    let Some((start, length)) = thumb_of(&handle, axis) else { return };
                    let pressed = f32::from(event.position.along(axis) - pressed_origin.get().along(axis));
                    if (start..start + length).contains(&pressed) {
                        listener_context.stop_propagation();
                        bar_of(view).thumb_drag = Some((event.position.along(axis), handle.current_offset().along(axis)));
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
    fn drag(&mut self, scroll: &impl Scrolled, event: &MouseMoveEvent) {
        let (axis, Some((start, start_offset))) = (self.axis, self.thumb_drag) else { return };
        if event.pressed_button != Some(MouseButton::Left) {
            self.thumb_drag = None;
            return;
        }
        let maximum = f32::from(scroll.maximum_offset().along(axis));
        let travel = f32::from(scroll.viewport().size.along(axis)) - thumb_of(scroll, axis).map_or(0.0, |(_, length)| length);
        if travel > 0.0 {
            let moved = f32::from(event.position.along(axis) - start) * maximum / travel;
            scroll.scroll_to_offset(scroll.current_offset().apply_along(axis, |_| px((f32::from(start_offset) - moved).clamp(-maximum, 0.0))));
        }
    }
}

/// Returns where the thumb begins for what `handle` scrolls along `axis`, from its top or its left edge, and how long it is, or `None` when everything fits.
fn thumb_of(handle: &impl Scrolled, axis: Axis) -> Option<(f32, f32)> {
    let maximum = f32::from(handle.maximum_offset().along(axis));
    let viewport = f32::from(handle.viewport().size.along(axis));
    if maximum <= 0.0 || viewport <= 0.0 {
        return None;
    }
    let thumb = ScrollThumb::new(-f32::from(handle.current_offset().along(axis)) / maximum, viewport / (viewport + maximum), viewport, MINIMUM_THUMB);
    Some((thumb.start, thumb.length))
}
