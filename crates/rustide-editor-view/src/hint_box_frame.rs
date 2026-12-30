//! The [`HintBoxFrame`] type: what the boxes at reference hints have in common (REFHINT-053, REFHINT-056, REFHINT-071).

use gpui::{
    AnyElement, App, Bounds, Context, Div, InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton, ParentElement as _, PathBuilder, Pixels, Point,
    Stateful, Styled as _, Window, anchored, canvas, deferred, div, point, px,
};
use rustide_commands::{CommandArguments, CommandId};
use rustide_theme::Theme;
use rustide_user_interface::{PopupFocus, PopupKeyboard, PressBeside, popup_backdrop, popup_panel, to_color, to_pixels};

use crate::{completion_popup::POPUP_PRIORITY, symbol_results_window::run_later};

/// How wide the border of a box is, which [`popup_panel`] draws.
pub(crate) const BORDER: f32 = 1.0;

/// Where a hint, or a part of one, is in the window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct HintPlace {
    /// The left edge of its text.
    pub(crate) left: Pixels,
    /// The middle of its text, at which the box points.
    pub(crate) middle: Pixels,
    /// The top of its line.
    pub(crate) top: Pixels,
    /// The bottom of its line.
    pub(crate) bottom: Pixels,
}

impl HintPlace {
    /// Returns whether `position` is on the text.
    fn contains(self, position: Point<Pixels>) -> bool {
        let half = self.middle - self.left;
        (self.left..self.middle + half).contains(&position.x) && (self.top..self.bottom).contains(&position.y)
    }
}

/// Where a box goes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct BoxPlace {
    /// The box without its pointer.
    pub(crate) bounds: Bounds<Pixels>,
    /// Whether it is above the hint, so that the pointer is at its lower edge.
    pub(crate) is_above: bool,
    /// How far the tip of the pointer is from the left edge of the box.
    pub(crate) pointer: Pixels,
}

/// Returns where a box that is `height` high goes at `hint` in a window of `room`: above the hint, or below it where only there is room enough (REFHINT-053).
pub(crate) fn box_place(hint: HintPlace, height: Pixels, room: gpui::Size<Pixels>, theme: &Theme) -> BoxPlace {
    let metrics = &theme.metrics;
    let width = to_pixels(metrics.reference_list_width).min(room.width);
    let tip = to_pixels(metrics.reference_list_pointer_height);
    let left = (hint.left - to_pixels(metrics.reference_list_offset)).min(room.width - width).max(px(0.0));
    let (room_above, room_below) = (hint.top - tip, room.height - hint.bottom - tip);
    let is_above = height <= room_above || room_above >= room_below;
    let top = if is_above { room_above - height } else { hint.bottom + tip };
    // The pointer stays between the corners.
    let pointer = (hint.middle - left).min(width - tip * 2.0).max(tip * 2.0);
    BoxPlace { bounds: Bounds::new(point(left, top.max(px(0.0))), gpui::size(width, height)), is_above, pointer }
}

/// What a kind of box is called.
#[derive(Debug, Clone, Copy)]
pub(crate) struct HintBoxNames {
    /// The box itself.
    pub(crate) panel: &'static str,
    /// The element around it, which has its keyboard.
    pub(crate) popup: &'static str,
    /// The command that closes it.
    pub(crate) close: CommandId,
}

/// The frame of a box over the text at a reference hint: where it is, its pointer, the keyboard, and what a press beside it does. The view of a box keeps one
/// and draws its content in it.
#[derive(Debug)]
pub(crate) struct HintBoxFrame {
    /// What the box is called.
    names: HintBoxNames,
    /// Where the hint is.
    place: HintPlace,
    /// The keyboard of the box, and what had it before.
    focus: PopupFocus,
    /// What the editor does with a press beside the box.
    press_beside: PressBeside,
}

impl HintBoxFrame {
    /// Creates the frame of the box called `names` for the hint at `place`, and gives it the keyboard when `keyboard` says so. A press beside it closes it and
    /// goes on to `press_beside`.
    pub(crate) fn new<V: 'static>(
        names: HintBoxNames,
        place: HintPlace,
        (keyboard, press_beside): (PopupKeyboard, PressBeside),
        window: &mut Window,
        context: &mut Context<'_, V>,
    ) -> Self {
        Self { names, place, focus: PopupFocus::open(keyboard, window, context), press_beside }
    }

    /// Returns the keyboard of the box, and what had it before.
    pub(crate) const fn focus(&self) -> &PopupFocus {
        &self.focus
    }

    /// Follows the hint, which is at `place` now.
    pub(crate) const fn set_place(&mut self, place: HintPlace) {
        self.place = place;
    }

    /// Returns the box, `height` high, with `content` in it and its pointer. It hands the keys to `key_down`.
    pub(crate) fn render(
        &self,
        height: Pixels,
        content: AnyElement,
        key_down: impl Fn(&KeyDownEvent, &mut Window, &mut App) + 'static,
        window: &Window,
        theme: &Theme,
    ) -> Stateful<Div> {
        let place = box_place(self.place, height, window.viewport_size(), theme);
        let tip = to_pixels(theme.metrics.reference_list_pointer_height);
        let origin = if place.is_above { place.bounds.origin } else { point(place.bounds.left(), place.bounds.top() - tip) };
        // The panel is drawn before the pointer, which covers a part of its border.
        let drawn = div()
            .relative()
            .w(place.bounds.size.width)
            .h(place.bounds.size.height + tip)
            .child(self.render_panel(place, content, theme))
            .child(render_pointer(place, theme));
        let (focus, press_beside, hint, close) = (self.focus.clone(), self.press_beside.clone(), self.place, self.names.close);
        let backdrop = popup_backdrop(window, move |event, press_window, app| {
            // Another press on the hint leaves its box open (REFHINT-006, REFHINT-071).
            if hint.contains(event.position) {
                return;
            }
            focus.give_back(press_window, app);
            run_later(close, CommandArguments::default(), app);
            press_beside.hand_on(event, press_window, app);
        });
        div()
            .id(self.names.popup)
            .track_focus(self.focus.handle())
            .on_key_down(key_down)
            .on_mouse_down(MouseButton::Left, |_, _, app| app.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, app| app.stop_propagation())
            .child(backdrop)
            .child(deferred(anchored().position(origin).child(drawn)).with_priority(POPUP_PRIORITY))
    }

    /// Returns the box at `place` without its pointer, around `content`.
    fn render_panel(&self, place: BoxPlace, content: AnyElement, theme: &Theme) -> impl IntoElement {
        let (handle, panel) = (self.focus.handle().clone(), self.names.panel);
        popup_panel(theme)
            .id(panel)
            // A box that an agent has opened gets the keyboard once somebody works in it (REFHINT-056).
            .capture_any_mouse_down(move |_, press_window, press_app| press_window.focus(&handle, press_app))
            .debug_selector(move || panel.to_owned())
            .occlude()
            .absolute()
            .left_0()
            .top(if place.is_above { px(0.0) } else { to_pixels(theme.metrics.reference_list_pointer_height) })
            .w(place.bounds.size.width)
            .h(place.bounds.size.height)
            .bg(to_color(theme.colors.reference_list_fill))
            .border_color(to_color(theme.colors.reference_list_border))
            .child(content)
    }
}

/// Returns the triangle that points from the box at `place` to the hint. It covers the border of the box where it begins.
fn render_pointer(place: BoxPlace, theme: &Theme) -> impl IntoElement {
    let tip = to_pixels(theme.metrics.reference_list_pointer_height);
    let (inside, edge) = (to_color(theme.colors.reference_list_fill), to_color(theme.colors.reference_list_border));
    let element = canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            let (base, end) = if place.is_above { (bounds.top(), bounds.bottom()) } else { (bounds.bottom(), bounds.top()) };
            let corners = [point(bounds.left(), base), point(bounds.left() + tip, end), point(bounds.right(), base)];
            for (mut builder, color) in [(PathBuilder::fill(), inside), (PathBuilder::stroke(px(BORDER)), edge)] {
                let [first, middle, last] = corners;
                builder.move_to(first);
                builder.line_to(middle);
                builder.line_to(last);
                match builder.build() {
                    Ok(path) => window.paint_path(path, color),
                    Err(error) => tracing::warn!(%error, "the pointer of the box of a reference hint could not be painted"),
                }
            }
        },
    );
    let top = if place.is_above { place.bounds.size.height - px(BORDER) } else { px(0.0) };
    div()
        .debug_selector(|| "reference-list-pointer".to_owned())
        .absolute()
        .left(place.pointer - tip)
        .top(top)
        .w(tip * 2.0)
        .h(tip + px(BORDER))
        .child(element.size_full())
}
