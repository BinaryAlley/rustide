//! The frame that every dialog is drawn in.

use std::rc::Rc;

use gpui::{
    App, Div, InteractiveElement as _, MouseButton, ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, Window, WindowControlArea,
    div, px,
};

use crate::{ActiveTheme, DialogGiveUp, icon, modal_dialog::modal_blocker, resize_edges::resize_edges, to_color};

/// Returns the frame of a dialog: its border, its title bar with `title` and a close button that calls `give_up`, and `content` below in the body's colors
/// and fonts (THEMEDARK-185). The dialog moves by its title bar, and one that can be resized has edges to drag on every system. While another dialog is open
/// over it, it takes no clicks.
pub fn dialog_frame(title: SharedString, give_up: &DialogGiveUp, content: Div, window: &Window, app: &App) -> Div {
    let theme = ActiveTheme::of(app);
    let on_close = Rc::clone(give_up);
    let colors = &theme.colors;
    let metrics = &theme.metrics;
    let close_button = div()
        .id("dialog-close")
        .debug_selector(|| "dialog-close".to_owned())
        .size(px(metrics.dialog_title_bar_height.get()))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .occlude()
        .child(icon("close", window))
        .on_click(move |_, _, click_app| on_close(click_app));
    let title_bar = div()
        .id("dialog-title-bar")
        .h(px(metrics.dialog_title_bar_height.get()))
        .flex_none()
        .flex()
        .items_center()
        .pl(px(metrics.dialog_title_inset.get()))
        .bg(to_color(colors.dialog_title_bar_fill))
        .window_control_area(WindowControlArea::Drag)
        .on_mouse_down(MouseButton::Left, |_, press_window, _| press_window.start_window_move())
        .child(div().flex_1().min_w_0().truncate().child(title))
        .child(close_button);
    div()
        .relative()
        .size_full()
        .flex()
        .flex_col()
        .font_family(theme.fonts.user_interface_family)
        .text_size(px(theme.fonts.user_interface_size.get()))
        .line_height(px(metrics.dialog_question_line_height.get()))
        .text_color(to_color(colors.text_primary))
        .bg(to_color(colors.dialog_fill))
        .child(title_bar)
        .child(content.flex_1().min_h_0())
        .child(div().absolute().inset_0().border_1().border_color(to_color(colors.dialog_border)))
        .children(resize_edges(&theme, window))
        .children(modal_blocker(window, app))
}
