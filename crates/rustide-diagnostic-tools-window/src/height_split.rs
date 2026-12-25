//! The [`HeightSplit`] type.

use std::{cell::Cell, rc::Rc};

use gpui::{
    AnyElement, App, Bounds, Context, InteractiveElement as _, IntoElement as _, MouseButton, MouseDownEvent, ParentElement as _, Pixels, Styled as _, Window,
    canvas, div, px,
};
use rustide_commands::CommandArguments;
use rustide_theme::{Theme, ThemeMetrics};
use rustide_user_interface::{ActiveTheme, pointer_capture, to_color, to_pixels};

use crate::window_commands::{MOVE_SPLITTER, run};

/// How the window divides its height between the graphs and the tabs. The splitter between them can be dragged, and each step of that runs a command
/// (DIAGTOOLS-011).
#[derive(Debug)]
pub(crate) struct HeightSplit {
    /// The graphs' part of the height that both have together.
    share: f32,
    /// Where both were drawn last, with the splitter between them.
    area: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// While the splitter is dragged, how far below its upper edge the pointer holds it.
    grab: Option<Pixels>,
}

impl HeightSplit {
    /// Creates the split of a window that was not drawn yet, with the graphs' share that `metrics` give them.
    pub(crate) fn new(metrics: &ThemeMetrics) -> Self {
        Self { share: metrics.diagnostic_graphs_fraction, area: Rc::default(), grab: None }
    }

    /// Returns the graphs' part of the height.
    pub(crate) const fn share(&self) -> f32 {
        self.share
    }

    /// Gives the graphs `share` of the height.
    pub(crate) const fn set_share(&mut self, share: f32) {
        self.share = share;
    }

    /// Returns `graphs` over `tabs` with the splitter between them. `split_of` returns the split of the view they are drawn in.
    pub(crate) fn render<V: 'static>(
        &self,
        (graphs, tabs): (AnyElement, AnyElement),
        split_of: fn(&mut V) -> &mut Self,
        theme: &Theme,
        context: &Context<'_, V>,
    ) -> AnyElement {
        let part = |share: f32, element: AnyElement| div().flex_grow(share).flex_basis(px(0.0)).min_h_0().w_full().overflow_hidden().child(element);
        let splitter = div()
            .debug_selector(|| "diagnostic-tools-splitter".to_owned())
            .flex_none()
            .w_full()
            .h(to_pixels(theme.metrics.diagnostic_splitter_height))
            .border_t_1()
            .border_color(to_color(theme.colors.diagnostic_line))
            .bg(to_color(theme.colors.diagnostic_splitter))
            .cursor_row_resize()
            // The focus stays where it is.
            .on_any_mouse_down(|_, press_window, _| press_window.prevent_default())
            .on_mouse_down(
                MouseButton::Left,
                context.listener(move |view, event: &MouseDownEvent, _, press_context| {
                    let split = split_of(view);
                    split.grab = split.room(&ActiveTheme::of(press_context).metrics).map(|(top, room)| event.position.y - top - room * split.share);
                    press_context.notify();
                }),
            );
        let area = Rc::clone(&self.area);
        let recorder = canvas(move |bounds, _: &mut Window, _: &mut App| area.set(Some(bounds)), |_, (), _, _| {}).absolute().size_full();
        div()
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(recorder)
            .child(part(self.share, graphs))
            .child(splitter)
            .child(part(1.0 - self.share, tabs))
            .children(self.grab.is_some().then(|| Self::render_drag(split_of, context)))
            .into_any_element()
    }

    /// Returns the element that follows the pointer anywhere in the window while the splitter is dragged.
    fn render_drag<V: 'static>(split_of: fn(&mut V) -> &mut Self, context: &Context<'_, V>) -> AnyElement {
        let view = context.entity();
        pointer_capture(
            move |event, _, app| {
                let metrics = ActiveTheme::of(app).metrics;
                let share = view.update(app, |moved, _| split_of(moved).share_at(event.position.y, &metrics));
                if let Some(share) = share {
                    run(MOVE_SPLITTER, &CommandArguments::default().with("share", share.to_string()), app);
                }
            },
            context.listener(move |released, _, _, release_context| {
                split_of(released).grab = None;
                release_context.notify();
            }),
        )
    }

    /// Returns where the graphs begin and how much height they have together with the tabs.
    fn room(&self, metrics: &ThemeMetrics) -> Option<(Pixels, Pixels)> {
        let area = self.area.get()?;
        Some((area.top(), area.size.height - to_pixels(metrics.diagnostic_splitter_height))).filter(|(_, room)| *room > px(0.0))
    }

    /// Returns the graphs' share with the pointer at the height `y` while the splitter is dragged.
    fn share_at(&self, y: Pixels, metrics: &ThemeMetrics) -> Option<f32> {
        let (top, room) = self.room(metrics)?;
        Some((y - top - self.grab?) / room)
    }
}
