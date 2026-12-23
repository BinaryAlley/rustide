//! The [`DetailsSplit`] type.

use std::{cell::Cell, rc::Rc};

use gpui::{AnyElement, App, Bounds, Context, IntoElement as _, ParentElement as _, Pixels, Styled as _, Window, canvas, div, px};
use rustide_theme::{Theme, ThemeMetrics};
use rustide_user_interface::{SplitAxis, to_color};

/// How the Test Explorer divides its room between the list and the details of the selected row: side by side, or one below the other while the window is
/// narrow (TESTEXP-001).
#[derive(Debug)]
pub(crate) struct DetailsSplit {
    /// The list's part of the room that both have together.
    share: f32,
    /// Where both were drawn last, with the border between them.
    area: Rc<Cell<Option<Bounds<Pixels>>>>,
}

impl DetailsSplit {
    /// Creates the split of a window that was not drawn yet, with the list's share that `metrics` give it.
    pub(crate) fn new(metrics: &ThemeMetrics) -> Self {
        Self { share: metrics.test_explorer_list_fraction, area: Rc::default() }
    }

    /// Returns how the list and the details stand in the room that they were drawn in last: side by side, also before they were drawn, or one below the other.
    pub(crate) fn axis(&self, metrics: &ThemeMetrics) -> SplitAxis {
        axis_in(self.area.get(), narrow_width(metrics))
    }

    /// Returns `list` and `details` with the border between them. The view of `context` is drawn again when it turns out that they have to stand the other way.
    pub(crate) fn render<V: 'static>(&self, list: AnyElement, details: AnyElement, theme: &Theme, context: &Context<'_, V>) -> AnyElement {
        let axis = self.axis(&theme.metrics);
        let part = |share: f32, element: AnyElement| div().flex_grow(share).flex_basis(px(0.0)).min_w_0().min_h_0().overflow_hidden().child(element);
        let width = px(theme.metrics.test_explorer_details_border.get());
        let border = div().flex_none().bg(to_color(theme.colors.pane_border));
        let border = if axis == SplitAxis::Row { border.w(width).h_full() } else { border.h(width).w_full() };
        let room = div().relative().flex().flex_1().min_h_0();
        let room = if axis == SplitAxis::Row { room.flex_row() } else { room.flex_col() };
        room.child(self.recorder(axis, narrow_width(&theme.metrics), context))
            .child(part(self.share, list))
            .child(border)
            .child(part(1.0 - self.share, details))
            .into_any_element()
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
