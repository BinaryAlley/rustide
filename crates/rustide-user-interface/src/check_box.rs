//! The [`check_box`] function.

use gpui::{App, Div, InteractiveElement as _, ParentElement as _, SharedString, Styled as _, Window, div};
use rustide_theme::LogicalPixels;

use crate::{ActiveTheme, icon, to_color, to_pixels};

/// The check mark of a box that is on.
const CHECK_MARK_ICON: &str = "check-box-check";

/// Returns the box of a check box, `width` wide and `height` tall, with a check mark when it `is_checked` (THEMEDARK-120). The row that holds the box and its
/// label is the gpui group `name`: the box lights up while the pointer is over any of it, and the row is what reacts to a click. Tests find the mark as `name`
/// with `-check` behind it.
pub fn check_box(is_checked: bool, name: impl Into<SharedString>, (width, height): (LogicalPixels, LogicalPixels), window: &Window, app: &App) -> Div {
    let name = name.into();
    let mark_name = format!("{name}-check");
    let colors = &ActiveTheme::of(app).colors;
    let (hover_fill, hover_border) = (to_color(colors.check_box_hover_fill), to_color(colors.check_box_hover_border));
    let check_mark = is_checked.then(|| div().debug_selector(move || mark_name).flex_none().child(icon(CHECK_MARK_ICON, window)));
    div()
        .w(to_pixels(width))
        .h(to_pixels(height))
        .flex_none()
        .bg(to_color(colors.check_box_fill))
        .border_1()
        .border_color(to_color(colors.check_box_border))
        .group_hover(name, move |style| style.bg(hover_fill).border_color(hover_border))
        .flex()
        .items_center()
        .justify_center()
        .children(check_mark)
}
