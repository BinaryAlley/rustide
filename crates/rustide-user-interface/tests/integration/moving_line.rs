//! Integration tests for [`moving_line`] and [`returning_line`]: how the part of the line moves.

use std::time::Duration;

use gpui::{App, Bounds, Context, IntoElement, ParentElement as _, Pixels, Render, Styled as _, TestAppContext, Window, div, px};
use rustide_theme::{LogicalPixels, Theme};
use rustide_user_interface::{ActiveTheme, moving_line, returning_line};

/// The debug selector of the part of [`moving_line`].
const MOVING: &str = "test-moving";

/// The debug selector of the part of [`returning_line`].
const RETURNING: &str = "test-returning";

/// How wide the lines are.
const WIDTH: Pixels = px(400.0);

/// How high the second line is.
const HEIGHT: LogicalPixels = LogicalPixels::new(4.0);

/// A view with both lines.
struct Lines;

impl Render for Lines {
    fn render(&mut self, _: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let app: &App = context;
        div().w(WIDTH).child(moving_line(MOVING, app)).child(returning_line(RETURNING, HEIGHT, app))
    }
}

/// Returns where the part `name` is drawn while time passes, or `None` whenever it is wholly outside of its line.
fn places_of(name: &'static str) -> Vec<Option<Bounds<Pixels>>> {
    let mut context = TestAppContext::single();
    context.update(|app| app.set_global(ActiveTheme(Theme::dark())));
    let (_, window) = context.add_window_view(|_, _| Lines);
    let mut places = Vec::new();
    for _ in 0..200 {
        window.executor().advance_clock(Duration::from_millis(37));
        window.update(Window::simulate_next_frame);
        places.push(window.debug_bounds(name));
    }
    places
}

/// Covers FINDFILES-031 and QUICKFIND-050: the part goes to the right end and back, without a jump, and is always wholly inside the line.
#[test]
fn returning_line_when_time_passes_should_have_its_part_go_back_and_forth() {
    // Act
    let places: Vec<Bounds<Pixels>> = places_of(RETURNING).into_iter().map(|place| place.expect("it is always there")).collect();

    // Assert
    let steps: Vec<Pixels> = places.windows(2).map(|pair| pair[1].left() - pair[0].left()).collect();
    assert!(steps.iter().any(|step| *step > px(0.0)) && steps.iter().any(|step| *step < px(0.0)), "{steps:?}");
    assert!(steps.iter().all(|step| step.abs() < WIDTH / 4.0), "it jumps: {steps:?}");
    assert!(places.iter().all(|place| place.left() >= px(-0.6) && place.right() <= WIDTH + px(0.6)), "{places:?}");
    assert!(places.iter().all(|place| place.size.height == px(HEIGHT.get())), "{places:?}");
}

/// Covers SESEARCH-068: the other line has its part go to the right again and again, so that it only ever comes back from the right end at the left one.
#[test]
fn moving_line_when_time_passes_should_have_its_part_come_in_again_at_the_left() {
    // Act
    let places: Vec<Bounds<Pixels>> = places_of(MOVING).into_iter().flatten().collect();

    // Assert
    let steps: Vec<Pixels> = places.windows(2).map(|pair| pair[1].left() - pair[0].left()).collect();
    assert!(steps.iter().any(|step| *step > px(0.0)), "{steps:?}");
    assert!(steps.iter().all(|step| *step > px(0.0) || *step < -WIDTH / 2.0), "{steps:?}");
}
