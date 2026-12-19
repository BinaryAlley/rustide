//! The check boxes that dialogs, tool windows and lists share: [`check_box`] and [`outlined_check_box`].

use gpui::{
    AnyElement, App, Bounds, Div, Hsla, InteractiveElement as _, IntoElement as _, ParentElement as _, PathBuilder, Pixels, SharedString, Styled as _, Window,
    canvas, div, point,
};
use rustide_theme::{LogicalPixels, ThemeColor};

use crate::{ActiveTheme, icon, to_color, to_pixels};

/// The check mark of a filled box that is on.
const CHECK_MARK_ICON: &str = "check-box-check";

/// The corners of the line of a check mark that is drawn in a color of the theme, as shares of the box's size.
const CHECK_MARK: [(f32, f32); 3] = [(0.2, 0.5), (0.42, 0.72), (0.8, 0.28)];

/// How wide that line is, as a share of the box's size.
const CHECK_MARK_WIDTH: f32 = 0.12;

/// Returns the box of a check box, `width` wide and `height` tall, with a check mark when it `is_checked` (THEMEDARK-120). The row that holds the box and its
/// label is the gpui group `name`: the box lights up while the pointer is over any of it, and the row is what reacts to a click. Tests find the mark as `name`
/// with `-check` behind it.
pub fn check_box(is_checked: bool, name: impl Into<SharedString>, (width, height): (LogicalPixels, LogicalPixels), window: &Window, app: &App) -> Div {
    let name = name.into();
    let colors = &ActiveTheme::of(app).colors;
    let (hover_fill, hover_border) = (to_color(colors.check_box_hover_fill), to_color(colors.check_box_hover_border));
    let check_mark = is_checked.then(|| div().flex_none().child(icon(CHECK_MARK_ICON, window)));
    framed_box(&name, (width, height), colors.check_box_border, check_mark)
        .bg(to_color(colors.check_box_fill))
        .group_hover(name, move |style| style.bg(hover_fill).border_color(hover_border))
}

/// Returns the box of a check box in a dialog, `width` wide and `height` tall, with a check mark when it `is_checked` (THEMEDARK-206). Its outline has the
/// color `outline` and its mark the color `mark`, which say whether it can be used, and nothing fills it, so that it follows the theme. Tests find the mark as
/// `name` with `-check` behind it.
pub fn outlined_check_box(
    is_checked: bool,
    name: impl Into<SharedString>,
    (width, height): (LogicalPixels, LogicalPixels),
    outline: ThemeColor,
    mark: ThemeColor,
) -> Div {
    let check_mark = is_checked.then(|| div().size_full().child(drawn_check_mark(to_color(mark))));
    framed_box(&name.into(), (width, height), outline, check_mark)
}

/// Returns a box called `name`, `width` wide and `height` tall, with the outline `border` around `check_mark`.
fn framed_box(name: &SharedString, (width, height): (LogicalPixels, LogicalPixels), border: ThemeColor, check_mark: Option<Div>) -> Div {
    let mark_name = format!("{name}-check");
    div()
        .w(to_pixels(width))
        .h(to_pixels(height))
        .flex_none()
        .border_1()
        .border_color(to_color(border))
        .flex()
        .items_center()
        .justify_center()
        .children(check_mark.map(|mark| mark.debug_selector(move || mark_name)))
}

/// Returns a check mark that fills the room it gets, drawn in `color`.
fn drawn_check_mark(color: Hsla) -> AnyElement {
    let paint = move |bounds: Bounds<Pixels>, (): (), window: &mut Window, _: &mut App| {
        let corner = |(x, y): (f32, f32)| bounds.origin + point(bounds.size.width * x, bounds.size.height * y);
        let [start, low, end] = CHECK_MARK.map(corner);
        let mut builder = PathBuilder::stroke(bounds.size.width * CHECK_MARK_WIDTH);
        builder.move_to(start);
        builder.line_to(low);
        builder.line_to(end);
        match builder.build() {
            Ok(path) => window.paint_path(path, color),
            Err(error) => tracing::debug!(%error, "a check mark could not be drawn"),
        }
    };
    canvas(|_, _, _| {}, paint).size_full().into_any_element()
}
