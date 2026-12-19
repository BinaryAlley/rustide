//! The drop-down box of a dialog.

use gpui::{App, Div, ParentElement as _, SharedString, Styled as _, Window, div, prelude::FluentBuilder as _, px};

use crate::{ActiveTheme, icon, to_color, to_pixels};

/// Returns a box that shows the chosen value `text` and an arrow, with the look of a [`crate::dialog_text_box`] and as wide as the element it is in allows. The
/// caller opens its list. While nothing can be chosen yet because that is not implemented, the value is red and the arrow under its wash (NOTDONE-003).
pub fn dialog_drop_down_box(text: SharedString, is_implemented: bool, window: &Window, app: &App) -> Div {
    let theme = ActiveTheme::of(app);
    let (colors, metrics) = (&theme.colors, &theme.metrics);
    let text_color = if is_implemented { colors.text_primary } else { colors.not_implemented_text };
    let wash = to_color(colors.not_implemented_icon_wash);
    let arrow =
        div().relative().flex_none().child(icon("dropdown-arrow", window)).when(!is_implemented, |glyph| glyph.child(div().absolute().inset_0().bg(wash)));
    div()
        .relative()
        .h(to_pixels(metrics.dialog_text_box_height))
        .flex()
        .items_center()
        .bg(to_color(colors.dialog_text_box_fill))
        .border_1()
        .border_color(to_color(colors.dialog_text_box_border))
        .pl(px(metrics.dialog_text_box_text_inset.get()))
        .text_color(to_color(text_color))
        .child(div().flex_1().min_w_0().truncate().child(text))
        .child(arrow)
}
