//! The [`DetailsSplit`] type.

use std::{cell::Cell, rc::Rc};

use gpui::{
    AnyElement, App, Bounds, Context, InteractiveElement as _, IntoElement as _, MouseButton, MouseDownEvent, ParentElement as _, Pixels, Point, Styled as _,
    Window, canvas, div, px,
};
use rustide_commands::CommandArguments;
use rustide_theme::{Theme, ThemeMetrics};
use rustide_user_interface::{ActiveTheme, CommandDispatcher, SplitAxis, pointer_capture, to_color};

use crate::test_commands::MOVE_DETAILS_BORDER;

/// How the Test Explorer divides its room between the list and the details of the selected row: side by side, or one below the other while the window is
/// narrow (TESTEXP-001). The border between them can be dragged, and each step of that runs a command (TESTEXP-006).
#[derive(Debug)]
pub(crate) struct DetailsSplit {
    /// The list's part of the room that both have together.
    share: f32,
    /// Where both were drawn last, with the border between them.
    area: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// While the border is dragged, how far behind its left or upper edge the pointer holds it.
    grab: Option<Pixels>,
}

impl DetailsSplit {
    /// Creates the split of a window that was not drawn yet, with the list's share that `metrics` give it.
    pub(crate) fn new(metrics: &ThemeMetrics) -> Self {
        Self { share: metrics.test_explorer_list_fraction, area: Rc::default(), grab: None }
    }

    /// Returns the list's part of the room that both have together.
    pub(crate) const fn share(&self) -> f32 {
        self.share
    }

    /// Gives the list `share` of the room that both have together.
    pub(crate) const fn set_share(&mut self, share: f32) {
        self.share = share;
    }

    /// Returns how the list and the details stand in the room that they were drawn in last: side by side, also before they were drawn, or one below the other.
    pub(crate) fn axis(&self, metrics: &ThemeMetrics) -> SplitAxis {
        axis_in(self.area.get(), narrow_width(metrics))
    }

    /// Returns `list` and `details` with the border between them. `split_of` returns the split of the view they are drawn in, which is drawn again when it
    /// turns out that they have to stand the other way.
    pub(crate) fn render<V: 'static>(
        &self,
        (list, details): (AnyElement, AnyElement),
        split_of: fn(&mut V) -> &mut Self,
        theme: &Theme,
        context: &Context<'_, V>,
    ) -> AnyElement {
        let axis = self.axis(&theme.metrics);
        let part = |share: f32, element: AnyElement| div().flex_grow(share).flex_basis(px(0.0)).min_w_0().min_h_0().overflow_hidden().child(element);
        let width = px(theme.metrics.test_explorer_details_border.get());
        let border = div()
            .debug_selector(|| "test-explorer-details-border".to_owned())
            .flex_none()
            .bg(to_color(theme.colors.pane_border))
            // The focus stays where it is.
            .on_any_mouse_down(|_, press_window, _| press_window.prevent_default())
            .on_mouse_down(
                MouseButton::Left,
                context.listener(move |view, event: &MouseDownEvent, _, press_context| {
                    let metrics = ActiveTheme::of(press_context).metrics;
                    split_of(view).press(event.position, &metrics);
                    press_context.notify();
                }),
            );
        let border = if axis == SplitAxis::Row { border.w(width).h_full().cursor_col_resize() } else { border.h(width).w_full().cursor_row_resize() };
        let room = div().relative().flex().flex_1().min_h_0();
        let room = if axis == SplitAxis::Row { room.flex_row() } else { room.flex_col() };
        room.child(self.recorder(axis, narrow_width(&theme.metrics), context))
            .child(part(self.share, list))
            .child(border)
            .child(part(1.0 - self.share, details))
            .children(self.grab.is_some().then(|| Self::render_drag(split_of, context)))
            .into_any_element()
    }

    /// Returns the element that follows the pointer anywhere in the window while the border is dragged, and ends the drag when the button is released or Esc
    /// is pressed (DOCK-059).
    fn render_drag<V: 'static>(split_of: fn(&mut V) -> &mut Self, context: &Context<'_, V>) -> AnyElement {
        let view = context.entity();
        pointer_capture(
            move |event, _, app| {
                let metrics = ActiveTheme::of(app).metrics;
                let share = view.update(app, |moved, _| split_of(moved).share_at(event.position, &metrics));
                if let Some(share) = share {
                    let outcome = CommandDispatcher::run(MOVE_DETAILS_BORDER, &CommandArguments::default().with("share", share.to_string()), app);
                    tracing::trace!(?outcome, "the border before the details of a test moved");
                }
            },
            context.listener(move |released, _, _, release_context| {
                split_of(released).grab = None;
                release_context.notify();
            }),
        )
    }

    /// Returns how far behind the start of the room for the list and the details `position` is, and how much of that room both have together.
    fn place_of(&self, position: Point<Pixels>, metrics: &ThemeMetrics) -> Option<(Pixels, Pixels)> {
        let area = self.area.get()?;
        let (place, length) = match self.axis(metrics) {
            SplitAxis::Row => (position.x - area.left(), area.size.width),
            SplitAxis::Column => (position.y - area.top(), area.size.height),
        };
        Some((place, length - px(metrics.test_explorer_details_border.get()))).filter(|(_, room)| *room > px(0.0))
    }

    /// Begins a drag of the border, which was pressed at `position`.
    fn press(&mut self, position: Point<Pixels>, metrics: &ThemeMetrics) {
        self.grab = self.place_of(position, metrics).map(|(place, room)| place - room * self.share);
    }

    /// Returns the list's share with the pointer at `position` while the border is dragged, or `None` when the border is there already.
    fn share_at(&self, position: Point<Pixels>, metrics: &ThemeMetrics) -> Option<f32> {
        let (place, room) = self.place_of(position, metrics)?;
        let share = (place - self.grab?) / room;
        (share.to_bits() != self.share.to_bits()).then_some(share)
    }

    /// Returns the element that takes note of the room there is, and draws the view of `context` again when that asks for another arrangement than `drawn`.
    fn recorder<V: 'static>(&self, drawn: SplitAxis, narrow_width: Pixels, context: &Context<'_, V>) -> AnyElement {
        let (area, view) = (Rc::clone(&self.area), context.weak_entity());
        let record = move |bounds: Bounds<Pixels>, _: &mut Window, app: &mut App| {
            area.set(Some(bounds));
            if axis_in(Some(bounds), narrow_width) != drawn {
                app.defer(move |later_app| {
                    if view.update(later_app, |_, view_context| view_context.notify()).is_err() {
                        tracing::debug!("the Test Explorer's window is gone");
                    }
                });
            }
        };
        canvas(record, |_, (), _, _| {}).absolute().size_full().into_any_element()
    }
}

/// Returns the width from which on the list and the details stand side by side.
const fn narrow_width(metrics: &ThemeMetrics) -> Pixels {
    px(metrics.test_explorer_narrow_width.get())
}

/// Returns how the list and the details stand in `area`, which is `None` before they were drawn.
fn axis_in(area: Option<Bounds<Pixels>>, narrow_width: Pixels) -> SplitAxis {
    let is_narrow = area.is_some_and(|room| room.size.width < narrow_width);
    if is_narrow { SplitAxis::Column } else { SplitAxis::Row }
}
