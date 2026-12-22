//! The text box of a dialog (THEMEDARK-185, THEMEDARK-205).

use gpui::{
    App, Div, Entity, Focusable as _, InteractiveElement as _, MouseButton, ParentElement as _, SharedString, Styled as _, Window, div,
    prelude::FluentBuilder as _, px,
};
use rustide_theme::Theme;

use crate::{ActiveTheme, TextField, TextFieldStyle, text_measure::text_width, to_color, to_pixels};

/// Returns how the [`TextField`] inside a [`dialog_text_box`] draws its caret and selection.
pub fn dialog_text_field_style(app: &App) -> TextFieldStyle {
    let theme = ActiveTheme::of(app);
    TextFieldStyle {
        caret: to_color(theme.colors.search_box_caret),
        caret_width: to_pixels(theme.metrics.editor_caret_width),
        selection: to_color(theme.colors.search_box_selection_fill),
    }
}

/// Returns the text box of a dialog around `field`, as wide as the element it is in allows. While the field is empty it shows `example`, dimmed.
pub fn dialog_text_box(field: &Entity<TextField>, example: SharedString, window: &Window, app: &App) -> Div {
    let theme = ActiveTheme::of(app);
    let (colors, metrics) = (&theme.colors, &theme.metrics);
    let inset = px(metrics.dialog_text_box_text_inset.get());
    let dimmed = || div().absolute().inset_0().pl(inset).flex().items_center().overflow_hidden().whitespace_nowrap().text_color(to_color(colors.text_dim));
    dialog_text_box_frame(field.focus_handle(app).is_focused(window), &theme)
        .debug_selector(|| "dialog-text-box".to_owned())
        .when(field.read(app).text().is_empty(), |area| area.child(dimmed().child(example)))
        .child(div().flex_1().min_w_0().h_full().px(inset).line_height(px(metrics.search_box_caret_height.get())).child(field.clone()))
}

/// Returns the text box of a dialog around `field` for a number, as wide as the element it is in allows: its digits stand at its right side (OPTIONS-041).
/// A press anywhere in the box gives `field` the focus.
pub(crate) fn dialog_number_box(field: &Entity<TextField>, window: &Window, app: &App) -> Div {
    let theme = ActiveTheme::of(app);
    let metrics = &theme.metrics;
    let focus_handle = field.focus_handle(app);
    // The field draws its text from its left side, so it is as wide as its text and its caret, in whole pixels, and stands at the right side of the box.
    let text_and_caret = text_width(window, &theme, field.read(app).text()).ceil() + to_pixels(metrics.editor_caret_width);
    dialog_text_box_frame(focus_handle.is_focused(window), &theme)
        .justify_end()
        .px(px(metrics.dialog_text_box_text_inset.get()))
        .on_mouse_down(MouseButton::Left, move |_, press_window, press_app| press_window.focus(&focus_handle, press_app))
        .child(div().flex_none().w(text_and_caret).max_w_full().h_full().line_height(px(metrics.search_box_caret_height.get())).child(field.clone()))
}

/// Returns the frame of a text box of a dialog, with nothing in it: its fill and its border, which is the focus outline while it `is_focused`.
pub(crate) fn dialog_text_box_frame(is_focused: bool, theme: &Theme) -> Div {
    let (colors, metrics) = (&theme.colors, &theme.metrics);
    let border = if is_focused { colors.focus_outline } else { colors.dialog_text_box_border };
    div()
        .relative()
        .h(px(metrics.dialog_text_box_height.get()))
        .flex()
        .items_center()
        .bg(to_color(colors.dialog_text_box_fill))
        .border_1()
        .border_color(to_color(border))
}
