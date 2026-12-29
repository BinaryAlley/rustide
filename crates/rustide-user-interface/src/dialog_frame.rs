//! The frame that every dialog is drawn in.

use std::rc::Rc;

use gpui::{
    App, Div, InteractiveElement as _, MouseButton, ParentElement as _, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, Window,
    WindowControlArea, div, px,
};
use rustide_theme::{LogicalPixels, Theme, ThemeColor};

use crate::{ActiveTheme, DialogGiveUp, icon, modal_dialog::modal_blocker, resize_edges::resize_edges, to_color};

/// Returns the frame of a dialog: its border, its title bar with `title` and a close button that calls `give_up`, and `content` below in the body's colors
/// and fonts (THEMEDARK-185). The dialog moves by its title bar, and one that can be resized has edges to drag on every system. While another dialog is open
/// over it, it takes no clicks.
pub fn dialog_frame(title: SharedString, give_up: &DialogGiveUp, content: Div, window: &Window, app: &App) -> Div {
    let theme = ActiveTheme::of(app);
    let on_close = Rc::clone(give_up);
    let (colors, metrics) = (&theme.colors, &theme.metrics);
    let close_button = title_button(("dialog-close", "close"), metrics.dialog_title_bar_height, &theme, window);
    let title_bar = title_bar(&theme)
        .pl(px(metrics.dialog_title_inset.get()))
        .bg(to_color(colors.dialog_title_bar_fill))
        .child(div().flex_1().min_w_0().truncate().child(title))
        .child(close_button.on_click(move |_, _, click_app| on_close(click_app)));
    frame_around(title_bar, content, (colors.dialog_fill, colors.dialog_border), window, app)
}

/// Returns the frame of a dialog for something that the user does in between, such as finding a place: like [`dialog_frame`], with `buttons` left of the close
/// button, each made by [`dialog_title_button`], and in the colors `fill` and `border` (GOTOALL-002).
pub fn dialog_frame_with_buttons(
    (title, buttons): (SharedString, Vec<Stateful<Div>>),
    give_up: &DialogGiveUp,
    content: Div,
    (fill, border): (ThemeColor, ThemeColor),
    window: &Window,
    app: &App,
) -> Div {
    let theme = ActiveTheme::of(app);
    let on_close = Rc::clone(give_up);
    let close_button = dialog_title_button(("dialog-close", "close"), window, app).on_click(move |_, _, click_app| on_close(click_app));
    let title_bar = title_bar(&theme)
        .pl(px(theme.metrics.dialog_title_inset.get()))
        .bg(to_color(theme.colors.dialog_title_bar_fill))
        .child(div().flex_1().min_w_0().truncate().child(title))
        .children(buttons)
        .child(close_button);
    frame_around(title_bar, content, (fill, border), window, app)
}

/// Returns a button for the title bar of a dialog, called `name`, with the icon `icon_name`.
pub fn dialog_title_button((name, icon_name): (&'static str, &'static str), window: &Window, app: &App) -> Stateful<Div> {
    let theme = ActiveTheme::of(app);
    title_button((name, icon_name), theme.metrics.dialog_title_bar_height, &theme, window)
}

/// Returns the frame of a dialog that is as large as a window of its own, such as the one for new projects (NEWPROJ-003): like [`dialog_frame`], but without a
/// title and a title bar that can be seen, with a border in the accent color, and with a button that maximizes it and makes it as large as before again. Its
/// content says in a heading what it is for.
pub fn wide_dialog_frame(give_up: &DialogGiveUp, content: Div, window: &Window, app: &App) -> Div {
    let theme = ActiveTheme::of(app);
    let on_close = Rc::clone(give_up);
    let width = theme.metrics.wide_dialog_title_button_width;
    let maximize_button = title_button(("dialog-maximize", "maximize"), width, &theme, window).on_click(|_, click_window, _| click_window.zoom_window());
    let close_button = title_button(("dialog-close", "close"), width, &theme, window).on_click(move |_, _, click_app| on_close(click_app));
    let title_bar = title_bar(&theme).justify_end().child(maximize_button).child(close_button);
    frame_around(title_bar, content, (theme.colors.wide_dialog_fill, theme.colors.accent), window, app)
}

/// Returns the empty title bar of a dialog, by which it moves.
fn title_bar(theme: &Theme) -> Stateful<Div> {
    div()
        .id("dialog-title-bar")
        .h(px(theme.metrics.dialog_title_bar_height.get()))
        .flex_none()
        .flex()
        .items_center()
        .window_control_area(WindowControlArea::Drag)
        .on_mouse_down(MouseButton::Left, |_, press_window, _| press_window.start_window_move())
}

/// Returns a button of the title bar, called `name` and `width` wide, with the icon `icon_name`.
fn title_button((name, icon_name): (&'static str, &'static str), width: LogicalPixels, theme: &Theme, window: &Window) -> Stateful<Div> {
    div()
        .id(name)
        .debug_selector(move || name.to_owned())
        .w(px(width.get()))
        .h(px(theme.metrics.dialog_title_bar_height.get()))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .occlude()
        .child(icon(icon_name, window))
}

/// Returns the frame with `title_bar` over `content`, in the colors `fill` and `border`.
fn frame_around(title_bar: Stateful<Div>, content: Div, (fill, border): (ThemeColor, ThemeColor), window: &Window, app: &App) -> Div {
    let theme = ActiveTheme::of(app);
    let (colors, metrics) = (&theme.colors, &theme.metrics);
    div()
        .relative()
        .size_full()
        .flex()
        .flex_col()
        .font_family(theme.fonts.user_interface_family)
        .text_size(px(theme.fonts.user_interface_size.get()))
        .line_height(px(metrics.dialog_question_line_height.get()))
        .text_color(to_color(colors.text_primary))
        .bg(to_color(fill))
        .child(title_bar)
        .child(content.flex_1().min_h_0())
        .child(div().absolute().inset_0().border_1().border_color(to_color(border)))
        .children(resize_edges(&theme, window))
        .children(modal_blocker(window, app))
}
