//! The [`SnapshotsSplit`] type.

use std::{cell::Cell, rc::Rc};

use gpui::{
    AnyElement, App, Bounds, Context, InteractiveElement as _, IntoElement as _, MouseButton, MouseDownEvent, ParentElement as _, Pixels, Styled as _, Window,
    canvas, div, px,
};
use rustide_commands::CommandArguments;
use rustide_theme::Theme;
use rustide_user_interface::{ActiveTheme, CommandDispatcher, pointer_capture, to_color, to_pixels};

use crate::profiler_commands::MOVE_SPLITTER;

/// The border between the snapshots and the view beside them (MEMPROF-003). It can be dragged, and each step of that runs a command.
#[derive(Debug, Default)]
pub(crate) struct SnapshotsSplit {
    /// Where both were drawn last, with the border between them.
    area: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// While the border is dragged, how far behind its left edge the pointer holds it.
    grab: Option<Pixels>,
}

impl SnapshotsSplit {
    /// Returns `snapshots`, with `share` of the width, and `view` beside them. `split_of` returns the split of the document that they are drawn in.
    pub(crate) fn render<V: 'static>(
        &self,
        share: f32,
        (snapshots, view): (AnyElement, AnyElement),
        split_of: fn(&mut V) -> &mut Self,
        theme: &Theme,
        context: &Context<'_, V>,
    ) -> AnyElement {
        let part = |grow: f32, element: AnyElement| div().flex_grow(grow).flex_basis(px(0.0)).min_w_0().h_full().overflow_hidden().child(element);
        let border = div()
            .debug_selector(|| "memory-profiler-splitter".to_owned())
            .flex_none()
            .h_full()
            .w(to_pixels(theme.metrics.test_explorer_details_border))
            .bg(to_color(theme.colors.pane_border))
            .cursor_col_resize()
            // The focus stays where it is.
            .on_any_mouse_down(|_, press_window, _| press_window.prevent_default())
            .on_mouse_down(
                MouseButton::Left,
                context.listener(move |document, event: &MouseDownEvent, _, press_context| {
                    let width = to_pixels(ActiveTheme::of(press_context).metrics.test_explorer_details_border);
                    let split = split_of(document);
                    split.grab = split.room(width).map(|(left, room)| event.position.x - left - room * share);
                    press_context.notify();
                }),
            );
        let area = Rc::clone(&self.area);
        let recorder = canvas(move |bounds, _: &mut Window, _: &mut App| area.set(Some(bounds)), |_, (), _, _| {}).absolute().size_full();
        div()
            .relative()
            .flex()
            .flex_row()
            .flex_1()
            .min_h_0()
            .child(recorder)
            .child(part(share, snapshots))
            .child(border)
            .child(part(1.0 - share, view))
            .children(self.grab.is_some().then(|| Self::render_drag(split_of, context)))
            .into_any_element()
    }

    /// Returns where the room for both begins, and how wide it is without the border, which is `border` wide.
    fn room(&self, border: Pixels) -> Option<(Pixels, Pixels)> {
        let area = self.area.get()?;
        Some((area.left(), area.size.width - border)).filter(|(_, room)| *room > px(0.0))
    }

    /// Returns the element that follows the pointer anywhere in the window while the border is dragged, and ends that when the button is released.
    fn render_drag<V: 'static>(split_of: fn(&mut V) -> &mut Self, context: &Context<'_, V>) -> AnyElement {
        let document = context.entity();
        pointer_capture(
            move |event, _, app| {
                let width = to_pixels(ActiveTheme::of(app).metrics.test_explorer_details_border);
                let share = document.update(app, |moved, _| {
                    let split = split_of(moved);
                    let (left, room) = split.room(width)?;
                    Some((event.position.x - left - split.grab?) / room)
                });
                if let Some(share) = share {
                    let outcome = CommandDispatcher::run(MOVE_SPLITTER, &CommandArguments::default().with("share", share.to_string()), app);
                    tracing::trace!(?outcome, "the border beside the snapshots moved");
                }
            },
            context.listener(move |released, _, _, release_context| {
                split_of(released).grab = None;
                release_context.notify();
            }),
        )
    }
}
