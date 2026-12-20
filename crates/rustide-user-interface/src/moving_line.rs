//! The [`moving_line`] function.

use std::time::Duration;

use gpui::{Animation, AnimationExt as _, AnyElement, App, InteractiveElement as _, IntoElement as _, ParentElement as _, Styled as _, div, relative};

use crate::{ActiveTheme, to_color, to_pixels};

/// How long the line takes to run from the left end to the right one.
const RUN: Duration = Duration::from_millis(1_500);

/// Returns the line that runs across the element it is in while something takes long and nobody knows how long, such as a search. `name` tells it apart from
/// others, and is its debug selector.
pub fn moving_line(name: &'static str, app: &App) -> AnyElement {
    let theme = ActiveTheme::of(app);
    let width = theme.metrics.search_progress_width_fraction;
    let line = div().debug_selector(move || name.to_owned()).absolute().h_full().w(relative(width)).bg(to_color(theme.colors.accent));
    // It goes out at the right end and comes in again at the left one. It is wholly there when it begins, so that one sees at once that something runs.
    let way = 1.0 + width;
    let moving = line.with_animation(name, Animation::new(RUN).repeat(), move |part, progress| {
        let end = progress.mul_add(way, width);
        part.left(relative(if end > way { end - way } else { end } - width))
    });
    div().relative().w_full().h(to_pixels(theme.metrics.search_progress_height)).overflow_hidden().child(moving).into_any_element()
}
