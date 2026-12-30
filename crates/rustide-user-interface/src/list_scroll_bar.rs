//! The [`ListScrollBar`] type: the scroll bar of a list, a text, or anything else that scrolls.

use std::{cell::Cell, rc::Rc};

use gpui::{
    AnyElement, App, Axis, Bounds, Context, Div, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    ParentElement as _, Pixels, SharedString, Styled as _, Window, canvas, div, px, relative,
};
use rustide_theme::Theme;

use crate::{
    HeldRepeat, ScrollArrow, ScrollBarSizes, ScrollDirection, ScrollExtent, ScrollSource, Scrolled, held_scroll_bar::HeldScrollBar, pointer_capture,
    scroll_source::extent_of, to_color,
};

/// How often something is repeated without the bar being drawn before the repetition ends. The bar is not on the screen any more then, and nobody hears of the
/// release of the button. It is so many that a slow frame ends nothing.
const MOST_REPEATED_UNSEEN: u8 = 10;

/// A scroll bar with its arrows, its track and its thumb, and the press on it that is under way (SCROLLBAR-001 to SCROLLBAR-014). The view of a list keeps it
/// and draws it at the list's right edge, or at its bottom for scrolling to the side. A page that scrolls as a whole has the same one. The default one scrolls
/// up and down.
#[derive(Debug)]
pub struct ListScrollBar {
    /// The direction in which it scrolls.
    axis: Axis,
    /// How large its parts are; `None` for the sizes that lists have.
    sizes: Option<ScrollBarSizes>,
    /// What is held of it while the button is down.
    held: Option<HeldScrollBar>,
    /// Repeats what the press did while the button is held.
    repeat: HeldRepeat,
    /// How often that was repeated since the bar was drawn last.
    repeated_unseen: Rc<Cell<u8>>,
}

impl Default for ListScrollBar {
    fn default() -> Self {
        Self::along(Axis::Vertical)
    }
}

impl ListScrollBar {
    /// The width of the scroll bar, or its height when it scrolls to the side.
    pub const WIDTH: f32 = 17.0;

    /// Creates the scroll bar that scrolls to the side.
    pub fn horizontal() -> Self {
        Self::along(Axis::Horizontal)
    }

    /// Creates the scroll bar that scrolls along `axis`.
    pub fn along(axis: Axis) -> Self {
        Self { axis, sizes: None, held: None, repeat: HeldRepeat::default(), repeated_unseen: Rc::default() }
    }

    /// Gives its parts other sizes than those of a list from now on.
    pub const fn set_sizes(&mut self, sizes: ScrollBarSizes) {
        self.sizes = Some(sizes);
    }

    /// Returns whether what `scroll` scrolls did not all fit in the direction of the scroll bar when it was last laid out.
    pub fn is_needed(&self, scroll: &impl Scrolled) -> bool {
        extent_of(scroll, self.axis).is_some()
    }

    /// Returns an element without a size that draws the view of `context` again when the scroll bar, which is drawn now when `is_drawn`, turns out to be needed
    /// or not needed any more. It comes after what `scroll` scrolls, because that is known only once it was laid out.
    pub fn keep_in_step<V: 'static, S: Scrolled>(&self, scroll: &S, is_drawn: bool, context: &Context<'_, V>) -> impl IntoElement + use<V, S> {
        let (axis, scroll, view) = (self.axis, scroll.clone(), context.weak_entity());
        let check = move |_: Bounds<Pixels>, _: &mut Window, app: &mut App| {
            if extent_of(&scroll, axis).is_some() != is_drawn {
                app.defer(move |later_app| {
                    if view.update(later_app, |_, view_context| view_context.notify()).is_err() {
                        tracing::debug!("a view with a scroll bar is gone");
                    }
                });
            }
        };
        canvas(check, |_, (), _, _| {}).absolute().size_0()
    }

    /// Returns the square between this scroll bar, which is vertical, and a horizontal one below it, for the lower right corner of the element around both
    /// (SCROLLBAR-004). Tests call it `selector`.
    pub fn corner(selector: impl Into<SharedString>, theme: &Theme) -> Div {
        let selector = selector.into();
        let square = div().debug_selector(move || selector.to_string()).absolute().bottom_0().right_0();
        square.size(px(Self::WIDTH)).bg(to_color(theme.colors.scroll_bar_corner))
    }

    /// Returns the scroll bar of what `scroll` scrolls, for the right edge of the element around it, as tall as that element, or for its bottom edge and as
    /// wide. `bar_of` returns the scroll bar of the view it is drawn in, and `selector` is its debug selector; its parts are called the same with `thumb`,
    /// `arrow-up` and so on in place of `bar`. It comes after what it scrolls, so that the thumb does not lag behind the rows, and is empty
    /// while everything fits. While a part of it is held, the pointer is followed anywhere in the window.
    pub fn render<V: 'static, S: ScrollSource<V>>(
        &self,
        scroll: &S,
        selector: impl Into<SharedString>,
        bar_of: impl for<'view> Fn(&'view mut V) -> &'view mut Self + Clone + 'static,
        theme: &Theme,
        context: &Context<'_, V>,
    ) -> AnyElement {
        let (axis, selector) = (self.axis, selector.into());
        let sizes = self.sizes.unwrap_or_else(|| ScrollBarSizes::of_lists(&theme.metrics));
        // Two lists can have one scroll position, and one scroll bar each on the screen, so the place is that of the element drawn here.
        let place = Rc::new(Cell::new(Bounds::default()));
        let parts = self.render_parts(scroll, selector.clone(), Rc::clone(&place), sizes, theme);
        let held = self.held.is_some().then(|| render_capture(scroll, bar_of.clone(), context));
        let pressed_scroll = scroll.clone();
        let press = context.listener(move |view, event: &MouseDownEvent, window, press_context| {
            // Whatever is around the bar would take the focus or change the selection.
            press_context.stop_propagation();
            window.prevent_default();
            let Some(extent) = pressed_scroll.extent(axis, press_context) else { return };
            let pressed = HeldScrollBar::pressed(event.position, place.get(), axis, sizes, extent);
            press_bar(pressed, view, (&pressed_scroll, &bar_of), press_context);
        });
        let bar = div().id(selector.clone()).debug_selector(move || selector.to_string()).absolute();
        let placed = match axis {
            Axis::Vertical => bar.top_0().right_0().w(px(sizes.width)).h_full(),
            Axis::Horizontal => bar.bottom_0().left_0().h(px(sizes.width)).w_full(),
        };
        placed.child(parts).children(held).on_mouse_down(MouseButton::Left, press).into_any_element()
    }

    /// Returns what is to be seen of the bar called `selector`: its track, its arrows and its thumb. It records in `place` where the bar is.
    fn render_parts<V: 'static, S: ScrollSource<V>>(
        &self,
        scroll: &S,
        selector: SharedString,
        place: Rc<Cell<Bounds<Pixels>>>,
        sizes: ScrollBarSizes,
        theme: &Theme,
    ) -> impl IntoElement + use<V, S> {
        let (axis, held, scroll, theme, unseen) = (self.axis, self.held, scroll.clone(), theme.clone(), Rc::clone(&self.repeated_unseen));
        canvas(
            move |bounds, window, app| {
                place.set(bounds);
                let mut parts = parts_of_bar(scroll.extent(axis, app)?, (axis, bounds), sizes, held, &selector, &theme).into_any_element();
                parts.prepaint_as_root(bounds.origin, bounds.size.into(), window, app);
                Some(parts)
            },
            move |_, parts: Option<AnyElement>, window, app| {
                unseen.set(0);
                if let Some(mut drawn) = parts {
                    drawn.paint(window, app);
                }
            },
        )
        .size_full()
    }

    /// Returns whether a part of it is held, such as the thumb that is dragged.
    pub(crate) const fn is_held(&self) -> bool {
        self.held.is_some()
    }
}

/// Holds `pressed` of the scroll bar that `bar_of` finds in `view`, scrolls what it asks for, and goes on while the button is held.
fn press_bar<V: 'static, S: ScrollSource<V>>(
    pressed: HeldScrollBar,
    view: &mut V,
    (scroll, bar_of): (&S, &(impl for<'view> Fn(&'view mut V) -> &'view mut ListScrollBar + Clone + 'static)),
    context: &mut Context<'_, V>,
) {
    let axis = bar_of(view).axis;
    bar_of(view).held = Some(pressed);
    context.notify();
    let Some(movement) = pressed.first_movement() else { return };
    scroll.scroll(axis, movement, view, context);
    let (repeated_scroll, repeated_bar) = (scroll.clone(), bar_of.clone());
    let bar = bar_of(view);
    bar.repeated_unseen.set(0);
    bar.repeat.start(move |held_view, repeat_context| repeat_press(held_view, (&repeated_scroll, &repeated_bar), repeat_context), context);
}

/// Scrolls once more what `scroll` scrolls while a part of the bar that `bar_of` finds in `view` is held, unless that rests. Returns whether it goes on
/// (SCROLLBAR-012).
fn repeat_press<V: 'static, S: ScrollSource<V>>(
    view: &mut V,
    (scroll, bar_of): (&S, &impl for<'view> Fn(&'view mut V) -> &'view mut ListScrollBar),
    context: &mut Context<'_, V>,
) -> bool {
    let bar = bar_of(view);
    let (axis, Some(held)) = (bar.axis, bar.held) else { return false };
    let unseen = bar.repeated_unseen.get();
    if unseen >= MOST_REPEATED_UNSEEN {
        bar.held = None;
        return false;
    }
    bar.repeated_unseen.set(unseen.saturating_add(1));
    // Also while it rests: only what is drawn again and again is known to be on the screen.
    context.notify();
    let movement = scroll.extent(axis, context).and_then(|extent| held.next_movement(extent));
    movement.is_none_or(|next| scroll.scroll(axis, next, view, context))
}

/// Returns the element that follows the pointer anywhere in the window while a part of the bar that `bar_of` finds is held.
fn render_capture<V: 'static, S: ScrollSource<V>>(
    scroll: &S,
    bar_of: impl for<'view> Fn(&'view mut V) -> &'view mut ListScrollBar + Clone + 'static,
    context: &Context<'_, V>,
) -> AnyElement {
    let (scroll, released_bar) = (scroll.clone(), bar_of.clone());
    pointer_capture(
        context.listener(move |view, event: &MouseMoveEvent, _, move_context| {
            move_context.notify();
            let bar = bar_of(view);
            if event.pressed_button != Some(MouseButton::Left) {
                // The button was released outside of the window.
                bar.held = None;
                return;
            }
            let axis = bar.axis;
            let extent = scroll.extent(axis, move_context);
            if let Some(movement) = bar.held.as_mut().and_then(|held| held.follow(event.position, extent)) {
                scroll.scroll(axis, movement, view, move_context);
            }
        }),
        context.listener(move |view, _: &MouseUpEvent, _, release_context| {
            released_bar(view).held = None;
            release_context.notify();
        }),
    )
}

/// Returns the track, the arrows and the thumb of a bar along `axis` at `bounds`, whose list is scrolled as `extent` says. An arrow or the thumb is lit under
/// the pointer, and while it is what `held` holds (SCROLLBAR-001). Tests call the bar `selector`.
fn parts_of_bar(
    extent: ScrollExtent,
    (axis, bounds): (Axis, Bounds<Pixels>),
    sizes: ScrollBarSizes,
    held: Option<HeldScrollBar>,
    selector: &str,
    theme: &Theme,
) -> Div {
    let (arrows, length) = match axis {
        Axis::Vertical => ([ScrollArrow::Up, ScrollArrow::Down], bounds.size.height),
        Axis::Horizontal => ([ScrollArrow::Left, ScrollArrow::Right], bounds.size.width),
    };
    let track = sizes.track(f32::from(length));
    let thumb = sizes.thumb(extent, track);
    let drawn_arrows = arrows.map(|arrow| {
        let direction = match arrow {
            ScrollArrow::Up | ScrollArrow::Left => ScrollDirection::Back,
            ScrollArrow::Down | ScrollArrow::Right => ScrollDirection::Onward,
        };
        let is_held = held.is_some_and(|bar| bar.holds_arrow(direction));
        let name = part_name(selector, arrow.part_name());
        let drawn = arrow.lit_element(arrow.part_name(), is_held, (sizes.arrow_length, sizes.arrow_breadth), theme);
        let place = drawn.debug_selector(move || name).absolute();
        let room = px(sizes.arrow_room());
        match arrow {
            ScrollArrow::Up => place.top_0().left_0().w_full().h(room).max_h(relative(0.5)),
            ScrollArrow::Down => place.bottom_0().left_0().w_full().h(room).max_h(relative(0.5)),
            ScrollArrow::Left => place.top_0().left_0().h_full().w(room).max_w(relative(0.5)),
            ScrollArrow::Right => place.top_0().right_0().h_full().w(room).max_w(relative(0.5)),
        }
    });
    let drawn_thumb = (thumb.length > 0.0).then(|| {
        let name = part_name(selector, "thumb");
        let (color, lit) = (to_color(theme.colors.scroll_bar_thumb), to_color(theme.colors.scroll_bar_thumb_lit));
        let is_held = held.is_some_and(|bar| bar.holds_thumb());
        let shape = div().id("thumb").debug_selector(move || name).absolute().bg(if is_held { lit } else { color }).hover(move |style| style.bg(lit));
        let (start, aside) = (px(track.start + thumb.start), px((sizes.width - sizes.thumb_width) / 2.0));
        match axis {
            Axis::Vertical => shape.top(start).left(aside).w(px(sizes.thumb_width)).h(px(thumb.length)),
            Axis::Horizontal => shape.left(start).top(aside).h(px(sizes.thumb_width)).w(px(thumb.length)),
        }
    });
    div().relative().w(bounds.size.width).h(bounds.size.height).bg(to_color(theme.colors.scroll_bar_track)).children(drawn_arrows).children(drawn_thumb)
}

/// Returns the debug selector of the part `part` of the scroll bar `bar`, such as `tree-scroll-thumb` in `tree-scroll-bar`.
fn part_name(bar: &str, part: &str) -> String {
    bar.strip_suffix("bar").map_or_else(|| format!("{bar}-{part}"), |start| format!("{start}{part}"))
}

#[cfg(test)]
#[path = "../tests/unit/list_scroll_bar.rs"]
mod tests;
