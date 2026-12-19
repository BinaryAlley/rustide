//! The text box of a dialog (THEMEDARK-185, THEMEDARK-205).

use gpui::{
    App, Div, Entity, Focusable as _, InteractiveElement as _, ParentElement as _, SharedString, Styled as _, Window, div, prelude::FluentBuilder as _, px,
};

use crate::{ActiveTheme, TextField, TextFieldStyle, to_color, to_pixels};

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
    let is_focused = field.focus_handle(app).is_focused(window);
    let border = if is_focused { colors.focus_outline } else { colors.dialog_text_box_border };
    let inset = px(metrics.dialog_text_box_text_inset.get());
    let dimmed = || div().absolute().inset_0().pl(inset).flex().items_center().overflow_hidden().whitespace_nowrap().text_color(to_color(colors.text_dim));
    div()
        .debug_selector(|| "dialog-text-box".to_owned())
        .relative()
        .h(px(metrics.dialog_text_box_height.get()))
        .flex()
        .items_center()
        .bg(to_color(colors.dialog_text_box_fill))
        .border_1()
        .border_color(to_color(border))
        .when(field.read(app).text().is_empty(), |area| area.child(dimmed().child(example)))
        .child(div().flex_1().min_w_0().h_full().px(inset).line_height(px(metrics.search_box_caret_height.get())).child(field.clone()))
}
