//! The [`moving_line`], [`returning_line`] and [`progress_line`] functions.

use std::time::Duration;

use gpui::{Animation, AnimationExt as _, AnyElement, App, Div, InteractiveElement as _, IntoElement as _, ParentElement as _, Styled as _, div, relative};
use rustide_theme::LogicalPixels;

use crate::{ActiveTheme, to_color, to_pixels};

/// How long the line takes to run from the left end to the right one.
const RUN: Duration = Duration::from_millis(1_500);

/// How long a part that goes to the right end and back takes for both.
pub(crate) const RETURNING_ROUND: Duration = RUN.saturating_mul(2);

/// Returns the line that runs across the element it is in while something takes long and nobody knows how long, such as a search. `name` tells it apart from
/// others, and is its debug selector.
pub fn moving_line(name: &'static str, app: &App) -> AnyElement {
    // It goes out at the right end and comes in again at the left one. It is wholly there when it begins, so that one sees at once that something runs.
    line_with_part(name, (ActiveTheme::of(app).metrics.search_progress_height, RUN), app, |progress, width| {
        let way = 1.0 + width;
        let end = progress.mul_add(way, width);
        if end > way { end - way - width } else { end - width }
    })
}

/// Returns the line as [`moving_line`] does, `height` high, for places where it must never look as if it had stopped: its part goes to the right end and back
/// again, and is always wholly there.
pub fn returning_line(name: &'static str, height: LogicalPixels, app: &App) -> AnyElement {
    line_with_part(name, (height, RETURNING_ROUND), app, returning_left)
}

/// Returns where the left end of a part is that goes to the right end and back again, from how much of the round is over and how wide the part is. All are
/// shares of the whole width.
pub(crate) fn returning_left(progress: f32, width: f32) -> f32 {
    let share_of_way = 1.0 - progress.mul_add(2.0, -1.0).abs();
    share_of_way * (1.0 - width)
}

/// Returns the line that says that a search for results goes on (FINDFILES-031, FINDREF-004), along the lower edge of the element it is in. `name` and the name
/// of its moving part are their debug selectors.
pub fn progress_line((name, name_of_part): (&'static str, &'static str), app: &App) -> Div {
    let theme = ActiveTheme::of(app);
    let moving = returning_line(name_of_part, theme.metrics.search_progress_height, app);
    let around = div().debug_selector(move || name.to_owned()).absolute().bottom_0().left_0().right_0();
    around.bg(to_color(theme.colors.find_results_progress_rest)).child(moving)
}

/// Returns a line of the height and with the time for one round that are given. `left_of` says where the left end of its part is, as a share of the whole
/// width, from how much of the round is over and how wide the part is, both as shares too.
fn line_with_part(name: &'static str, (height, round): (LogicalPixels, Duration), app: &App, left_of: fn(f32, f32) -> f32) -> AnyElement {
    let theme = ActiveTheme::of(app);
    let width = theme.metrics.search_progress_width_fraction;
    let line = div().debug_selector(move || name.to_owned()).absolute().h_full().w(relative(width)).bg(to_color(theme.colors.accent));
    let moving = line.with_animation(name, Animation::new(round).repeat(), move |part, progress| part.left(relative(left_of(progress, width))));
    div().relative().w_full().h(to_pixels(height)).overflow_hidden().child(moving).into_any_element()
}
