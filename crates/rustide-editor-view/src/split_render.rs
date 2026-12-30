//! Drawing a split editor: its two panes with the divider between them, and the split buttons: that of the navigation bar, whose place the upper pane's scroll
//! bar takes, and that of the bottom bar (SPLIT-001, SPLIT-006 to SPLIT-009, SPLIT-027, SPLIT-030).

use std::{cell::Cell, rc::Rc};

use gpui::{
    AnyElement, App, Bounds, ClickEvent, Context, Div, Focusable as _, InteractiveElement as _, IntoElement as _, MouseButton, MouseDownEvent,
    ParentElement as _, Pixels, ScrollEvent, Stateful, StatefulInteractiveElement as _, Styled as _, WeakEntity, Window, canvas, div, px,
};
use rustide_theme::Theme;
use rustide_user_interface::{CommandDispatcher, ScrollArrow, TooltipView, icon, to_color, to_pixels};

use crate::{
    EditorView,
    split_direction::SplitDirection,
    split_editor::{EditorSplit, SPLIT_EDITOR, SplitPane, arguments_for},
};

impl EditorView {
    /// Returns what the editor shows under its navigation bar: its one pane, or the two panes of a split with the divider between them (SPLIT-006, SPLIT-030).
    pub(crate) fn render_panes(&mut self, theme: &Theme, window: &mut Window, context: &mut Context<'_, Self>) -> Vec<AnyElement> {
        let Some((focused, share, area)) = self.split().map(|split| (split.focused(), split.first_share(), Rc::clone(&split.area))) else {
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
        let direction = focused.direction();
        let [first, second] = direction.panes();
        let (in_first, in_second) = if focused == first { (own, other) } else { (other, own) };
        let pane = |which: SplitPane, grown: f32, parts: Vec<AnyElement>| {
            let name = pane_selector(which);
            div()
                .id(name)
                .debug_selector(move || name.to_owned())
                .flex()
                .flex_col()
                .flex_grow(grown)
                .flex_basis(px(0.0))
                .min_w_0()
                .min_h_0()
                .overflow_hidden()
                .capture_any_mouse_down(context.listener(move |view, _: &MouseDownEvent, _, pane_context| view.focus_pane(which, pane_context)))
                .children(parts)
        };
        let divider = div()
            .id("editor-split-divider")
            .debug_selector(|| "editor-split-divider".to_owned())
            .flex_none()
            .bg(to_color(theme.colors.frame_background))
            // A press on the divider leaves the keyboard focus where it is, as one on a toolbar button does.
            .on_any_mouse_down(|_, press_window, _| press_window.prevent_default())
            .on_mouse_down(MouseButton::Left, context.listener(Self::press_divider));
        let panes = div().relative().flex_1().min_h_0().flex();
        let thickness = to_pixels(theme.metrics.splitter_width);
        let (panes, divider) = match direction {
            SplitDirection::Stacked => (panes.flex_col(), divider.w_full().h(thickness).cursor_row_resize()),
            SplitDirection::SideBySide => (panes.flex_row(), divider.h_full().w(thickness).cursor_col_resize()),
        };
        let panes = panes.child(area_recorder(area)).child(pane(first, share, in_first)).child(divider).child(pane(second, 1.0 - share, in_second));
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
    /// (SPLIT-001), while it is split in an upper and a lower pane the up arrow of the upper pane's scroll bar, which begins there (SPLIT-009), and nothing in
    /// the place of the button while it is split side by side (SPLIT-030). `view` is this editor.
    pub(crate) fn render_split_end(&self, view: WeakEntity<Self>, theme: &Theme, window: &Window) -> (AnyElement, Pixels) {
        let metrics = &theme.metrics;
        let (button_width, gap) = (to_pixels(metrics.navigation_split_button_width), to_pixels(metrics.navigation_split_gap));
        match self.split().map(EditorSplit::direction) {
            Some(SplitDirection::Stacked) => {
                let is_held = self.held_pane() == Some(SplitPane::Upper) && self.holds_arrow(ScrollArrow::Up);
                render_upper_scroll_bar_end(view, is_held, theme)
            }
            Some(SplitDirection::SideBySide) => (div().flex_none().w(button_width).into_any_element(), gap),
            None => {
                let button = self.render_split_button(SplitDirection::Stacked, view, theme, window);
                (button.w(button_width).h(to_pixels(metrics.navigation_bar_height)).into_any_element(), gap)
            }
        }
    }

    /// Returns whether the bottom bar has the button that splits the editor side by side (SPLIT-027): that of a document has it while it is one pane.
    pub(crate) fn has_side_split_button(&self) -> bool {
        self.split().is_none() && !self.embedding.is_inside() && self.look_in_tab.is_none()
    }

    /// Returns the button at the right end of the bottom bar that splits the editor side by side, or `None` while there is none (SPLIT-027).
    pub(crate) fn render_side_split_button(&self, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> Option<AnyElement> {
        let button = self.has_side_split_button().then(|| self.render_split_button(SplitDirection::SideBySide, context.weak_entity(), theme, window))?;
        Some(button.w(to_pixels(theme.metrics.editor_scroll_bar_width)).h_full().into_any_element())
    }

    /// Returns the button that splits this editor, which is `view`, in `direction`, still without a size (SPLIT-001, SPLIT-027).
    fn render_split_button(&self, direction: SplitDirection, view: WeakEntity<Self>, theme: &Theme, window: &Window) -> Stateful<Div> {
        let arguments = arguments_for(self).with("direction", direction.name());
        let (name, glyph, tooltip) = match direction {
            SplitDirection::Stacked => {
                ("navigation-split-button", "split-editor", "Split the editor into an upper and a lower pane: drag down, or double-click for two equal halves.")
            }
            SplitDirection::SideBySide => (
                "editor-side-split-button",
                "split-editor-side-by-side",
                "Split the editor into a left and a right pane: drag to the left, or double-click for two equal halves.",
            ),
        };
        div()
            .id(name)
            .debug_selector(move || name.to_owned())
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .bg(to_color(theme.colors.menu_fill))
            .tooltip(TooltipView::builder(tooltip))
            .child(icon(glyph, window))
            // A press on the button leaves the keyboard focus where it is, so the pane that the editor becomes keeps it (SPLIT-005).
            .on_any_mouse_down(|_, press_window, _| press_window.prevent_default())
            .on_mouse_down(MouseButton::Left, move |event, _, press_app| {
                if view.update(press_app, |pressed, press_context| pressed.press_split_button(direction, event, press_context)).is_err() {
                    tracing::debug!("the editor closed before its split button was pressed");
                }
            })
            .on_click(move |event: &ClickEvent, _, click_app| {
                // A single click does nothing: the button splits by a drag or by a double click (SPLIT-002, SPLIT-003).
                if event.click_count() == 2 {
                    let outcome = CommandDispatcher::run(SPLIT_EDITOR, &arguments, click_app);
                    tracing::debug!(?outcome, "the split button was double-clicked");
                }
            })
    }
}

/// Returns the up arrow of the upper pane's scroll bar in the row of the navigation bar, where the split button was, and how far it is from the third box
/// (SPLIT-009). `view` is the editor, and `is_held` says whether that arrow is held.
fn render_upper_scroll_bar_end(view: WeakEntity<EditorView>, is_held: bool, theme: &Theme) -> (AnyElement, Pixels) {
    let metrics = &theme.metrics;
    let width = metrics.navigation_split_gap.get() + metrics.navigation_split_button_width.get() - metrics.navigation_split_scroll_bar_gap.get();
    // The press gives the upper pane the focus, as one on the rest of its scroll bar does.
    let up = ScrollArrow::Up.element("navigation-split-scroll-arrow", is_held, theme, move |place, press_window, press_app| {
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
    (track.into_any_element(), to_pixels(metrics.navigation_split_scroll_bar_gap))
}

/// Returns the name of the element of `pane`.
const fn pane_selector(pane: SplitPane) -> &'static str {
    match pane {
        SplitPane::Upper => "editor-pane-upper",
        SplitPane::Lower => "editor-pane-lower",
        SplitPane::Left => "editor-pane-left",
        SplitPane::Right => "editor-pane-right",
    }
}

/// Returns an element that fills the room of the panes and records where that is in `recorded`, for a drag of the divider to follow.
fn area_recorder(recorded: Rc<Cell<Option<Bounds<Pixels>>>>) -> AnyElement {
    canvas(move |bounds, _: &mut Window, _: &mut App| recorded.set(Some(bounds)), |_, (), _, _| {}).absolute().top_0().left_0().size_full().into_any_element()
}
