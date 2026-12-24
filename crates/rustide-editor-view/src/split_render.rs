//! Drawing a split editor: its two panes one above the other with the divider between them, and what the navigation bar has at its right end, the split
//! button or the upper pane's scroll bar (SPLIT-001, SPLIT-006 to SPLIT-009).

use std::{cell::Cell, rc::Rc};

use gpui::{
    AnyElement, App, ClickEvent, Context, Focusable as _, InteractiveElement as _, IntoElement as _, MouseButton, MouseDownEvent, ParentElement as _, Pixels,
    ScrollEvent, StatefulInteractiveElement as _, Styled as _, WeakEntity, Window, canvas, div, px,
};
use rustide_theme::Theme;
use rustide_user_interface::{CommandDispatcher, ScrollArrow, TooltipView, icon, to_color, to_pixels};

use crate::{
    EditorView,
    split_editor::{SPLIT_EDITOR, SplitPane, arguments_for},
};

/// What the split button says about itself (SPLIT-001).
const SPLIT_BUTTON_TOOLTIP: &str = "Split the editor into an upper and a lower pane: drag down, or double-click for two equal halves.";

impl EditorView {
    /// Returns what the editor shows under its navigation bar: its one pane, or the two panes of a split with the divider between them (SPLIT-006).
    pub(crate) fn render_panes(&mut self, theme: &Theme, window: &mut Window, context: &mut Context<'_, Self>) -> Vec<AnyElement> {
        let Some((focused, share, area)) = self.split().map(|split| (split.focused(), split.upper_share(), Rc::clone(&split.area))) else {
            return self.render_pane(theme, window, context);
        };
        // The pane without the focus is drawn from the editor's own fields as the other one is, which are its own for that long, its zoom among them
        // (SPLIT-022).
        self.exchange_panes();
        if !self.zoom_field.0.focus_handle(context).is_focused(window) {
            self.show_zoom(context);
        }
        self.follow_hint_height(&theme.metrics);
        let other = self.render_pane(theme, window, context);
        self.exchange_panes();
        let own = self.render_pane(theme, window, context);
        let (upper, lower) = if focused == SplitPane::Upper { (own, other) } else { (other, own) };
        let pane = |name: &'static str, which: SplitPane, grown: f32, parts: Vec<AnyElement>| {
            div()
                .id(name)
                .debug_selector(move || name.to_owned())
                .flex()
                .flex_col()
                .flex_grow(grown)
                .flex_basis(px(0.0))
                .min_h_0()
                .overflow_hidden()
                .capture_any_mouse_down(context.listener(move |view, _: &MouseDownEvent, _, pane_context| view.focus_pane(which, pane_context)))
                .children(parts)
        };
        let divider = div()
            .id("editor-split-divider")
            .debug_selector(|| "editor-split-divider".to_owned())
            .flex_none()
            .w_full()
            .h(to_pixels(theme.metrics.splitter_width))
            .bg(to_color(theme.colors.frame_background))
            .cursor_row_resize()
            // A press on the divider leaves the keyboard focus where it is, as one on a toolbar button does.
            .on_any_mouse_down(|_, press_window, _| press_window.prevent_default())
            .on_mouse_down(MouseButton::Left, context.listener(Self::press_divider));
        let panes = div()
            .relative()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(area_recorder(area))
            .child(pane("editor-pane-upper", SplitPane::Upper, share, upper))
            .child(divider)
            .child(pane("editor-pane-lower", SplitPane::Lower, 1.0 - share, lower));
        vec![panes.into_any_element()]
    }

    /// Scrolls the pane without the focus, which the pointer is over, and leaves the focus where it is (SPLIT-011). With Ctrl the wheel zooms that pane,
    /// and the pane with the focus stays as it is (SPLIT-022).
    pub(crate) fn wheel_in_other_pane(&mut self, event: &ScrollEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        self.exchange_panes();
        self.wheel(event, window, context);
        self.exchange_panes();
    }

    /// Returns what the navigation bar has at its right end, and how far that is from the third box: the split button while the editor is one pane
    /// (SPLIT-001), and while it is split the up arrow of the upper pane's scroll bar, which begins there (SPLIT-009). `view` is this editor.
    pub(crate) fn render_split_end(&self, view: WeakEntity<Self>, theme: &Theme, window: &Window) -> (AnyElement, Pixels) {
        let metrics = &theme.metrics;
        if self.split().is_some() {
            let width = metrics.navigation_split_gap.get() + metrics.navigation_split_button_width.get() - metrics.navigation_split_scroll_bar_gap.get();
            // The press gives the upper pane the focus, as one on the rest of its scroll bar does.
            let up = ScrollArrow::Up.element(theme, move |place, press_window, press_app| {
                let pressed = view.update(press_app, |editor, press_context| {
                    editor.focus_pane(SplitPane::Upper, press_context);
                    editor.press_scroll_arrow(ScrollArrow::Up, *place, press_window, press_context);
                });
                if pressed.is_err() {
                    tracing::debug!("the editor closed before the arrow of its scroll bar was pressed");
                }
            });
            let track = div()
                .debug_selector(|| "navigation-split-scroll-bar".to_owned())
                .flex_none()
                .w(px(width))
                .h(to_pixels(metrics.navigation_bar_height))
                .bg(to_color(theme.colors.scroll_bar_track))
                .child(up.w_full().h(px(ScrollArrow::room(metrics))));
            return (track.into_any_element(), to_pixels(metrics.navigation_split_scroll_bar_gap));
        }
        let arguments = arguments_for(self);
        let button = div()
            .id("navigation-split-button")
            .debug_selector(|| "navigation-split-button".to_owned())
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .w(to_pixels(metrics.navigation_split_button_width))
            .h(to_pixels(metrics.navigation_bar_height))
            .bg(to_color(theme.colors.menu_fill))
            .tooltip(TooltipView::builder(SPLIT_BUTTON_TOOLTIP))
            .child(icon("split-editor", window))
            // A press on the button leaves the keyboard focus where it is, so the editor that becomes the lower pane keeps it (SPLIT-005).
            .on_any_mouse_down(|_, press_window, _| press_window.prevent_default())
            .on_mouse_down(MouseButton::Left, move |event, _, press_app| {
                if view.update(press_app, |pressed, press_context| pressed.press_split_button(event, press_context)).is_err() {
                    tracing::debug!("the editor closed before its split button was pressed");
                }
            })
            .on_click(move |event: &ClickEvent, _, click_app| {
                // A single click does nothing: the button splits by a drag or by a double click (SPLIT-002, SPLIT-003).
                if event.click_count() == 2 {
                    let outcome = CommandDispatcher::run(SPLIT_EDITOR, &arguments, click_app);
                    tracing::debug!(?outcome, "the split button was double-clicked");
                }
            });
        (button.into_any_element(), to_pixels(metrics.navigation_split_gap))
    }
}

/// Returns an element that fills the room of the panes and records its top and its height in `recorded`, for a drag of the divider to follow.
fn area_recorder(recorded: Rc<Cell<Option<(Pixels, Pixels)>>>) -> AnyElement {
    canvas(move |bounds, _: &mut Window, _: &mut App| recorded.set(Some((bounds.top(), bounds.size.height))), |_, (), _, _| {})
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .into_any_element()
}
