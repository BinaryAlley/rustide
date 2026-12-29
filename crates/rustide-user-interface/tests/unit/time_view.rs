use proptest::{collection, prelude::*};

use super::*;

/// Returns a time in milliseconds.
fn at(milliseconds: f64) -> SessionTime {
    SessionTime::from_milliseconds(milliseconds)
}

/// Returns a view `width` pixels wide that follows a session which has come to `now` in steps of a quarter of a second.
fn followed(width: f64, now: f64) -> TimeView {
    let mut view = TimeView::default();
    view.set_width(width, at(0.0));
    let mut time = 0.0;
    while time < now {
        time += 250.0;
        view.advance(at(time));
    }
    view
}

/// Covers DIAGTOOLS-021: 10 seconds are 140 pixels at first, and a wider window shows more time.
#[test]
fn default_when_drawn_should_have_the_first_scale_at_any_width() {
    for width in [387.0, 1_000.0] {
        // Act
        let view = followed(width, 0.0);

        // Assert
        assert!((view.x_of(at(10_000.0)) - 140.0).abs() < 1e-6);
        assert!((view.length() - width * 10_000.0 / 140.0).abs() < 1e-6);
        assert!(view.is_following());
    }
}

/// Covers DIAGTOOLS-024: the view stands still while it has room, and jumps on by a third of its length when the data comes to its right edge.
#[test]
fn advance_when_the_data_reaches_the_right_edge_should_jump_by_a_third() {
    // Arrange
    let mut view = followed(420.0, 29_750.0);
    let length = view.length();
    assert_eq!(view.start(), at(0.0));

    // Act
    view.advance(at(30_100.0));

    // Assert
    assert!((view.start().milliseconds() - length / 3.0).abs() < 1e-6);
    assert!(view.x_of(at(30_100.0)) >= 420.0 * 2.0 / 3.0 - 1e-6);
}

/// Covers DIAGTOOLS-026: Zoom In halves the time in the view around its middle and does not follow afterwards; Zoom Out doubles it.
#[test]
fn zoom_when_called_should_halve_and_double_around_the_middle() {
    // Arrange
    let mut view = followed(387.0, 100_000.0);
    let (length, middle) = (view.length(), view.start().milliseconds() + view.length() / 2.0);

    // Act
    view.zoom_in();

    // Assert
    assert!((view.length() - length / 2.0).abs() < 1e-6);
    assert!((view.start().milliseconds() + view.length() / 2.0 - middle).abs() < 1e-6);
    assert!(!view.is_following());

    // Act
    view.zoom_out(at(100_000.0), false);

    // Assert
    assert!((view.length() - length).abs() < 1e-6);
    assert!(view.is_following(), "the present is in the view again");
}

/// Covers DIAGTOOLS-026, DIAGTOOLS-032: after Zoom Out the view does not follow when the present is not in it, or while something is selected.
#[test]
fn zoom_out_when_the_present_is_far_or_something_is_selected_should_not_follow() {
    // Arrange
    let mut far = followed(387.0, 1_000_000.0);
    far.scroll_to(at(0.0), at(1_000_000.0), false);
    let mut selected = followed(387.0, 5_000.0);

    // Act
    far.zoom_out(at(1_000_000.0), false);
    selected.zoom_out(at(5_000.0), true);

    // Assert
    assert!(!far.is_following());
    assert!(!selected.is_following());
}

/// Covers DIAGTOOLS-131: there is an end to zooming, which the buttons show by being dimmed.
#[test]
fn zoom_when_repeated_should_come_to_an_end() {
    // Arrange
    let (mut near, mut far) = (followed(387.0, 5_000.0), followed(387.0, 5_000.0));

    // Act
    for _ in 0..100 {
        near.zoom_in();
        far.zoom_out(at(5_000.0), false);
    }

    // Assert
    assert!(!near.can_zoom_in() && near.can_zoom_out());
    assert!(!far.can_zoom_out() && far.can_zoom_in());
    assert!(near.length() > 0.0 && far.length().is_finite());
}

/// Covers DIAGTOOLS-025: the scroll bar comes when the session is longer than the view; away from the end the view stands still, back there it follows.
#[test]
fn scroll_to_when_moved_away_and_back_should_stand_still_and_follow_again() {
    // Arrange
    let now = at(100_000.0);
    let mut view = followed(387.0, 100_000.0);
    assert!(!followed(387.0, 20_000.0).is_longer_session(at(20_000.0)));
    assert!(view.is_longer_session(now));

    // Act
    view.scroll_to(at(10_000.0), now, false);
    view.advance(at(200_000.0));

    // Assert
    assert_eq!(view.start(), at(10_000.0));
    assert!(!view.is_following());

    // Act
    view.scroll_to(at(1e12), at(200_000.0), false);

    // Assert
    assert!(view.is_following());
    assert!(view.end() >= at(200_000.0));
}

/// Covers DIAGTOOLS-027: Reset View goes back to the first scale with the present in the view, and follows.
#[test]
fn reset_when_called_should_show_the_present_at_the_first_scale() {
    // Arrange
    let mut view = followed(387.0, 100_000.0);
    view.zoom_in();
    view.scroll_to(at(0.0), at(100_000.0), false);

    // Act
    view.reset(at(100_000.0));

    // Assert
    assert!(view.is_at_first_scale() && view.is_following());
    assert!(view.start() < at(100_000.0) && view.end() > at(100_000.0));
}

/// Covers DIAGTOOLS-028, DIAGTOOLS-100: a stretch and the whole session can fill the view, and the whole session still does after the window got wider.
#[test]
fn show_when_given_a_stretch_should_fill_the_view_with_it() {
    // Arrange
    let mut view = followed(400.0, 100_000.0);

    // Act
    view.show(TimeSpan::new(at(20_000.0), at(20_400.0)));

    // Assert
    assert_eq!(view.start(), at(20_000.0));
    assert!((view.length() - 400.0).abs() < 1e-6);

    // Act
    view.show_whole(at(100_000.0));
    view.set_width(800.0, at(100_000.0));

    // Assert
    assert_eq!(view.start(), at(0.0));
    assert!((view.x_of(at(100_000.0)) - 800.0).abs() < 1e-6);
}

/// Covers DIAGTOOLS-033: a stretch that a pause selects comes into view at the present scale, and only a longer one changes the scale.
#[test]
fn make_room_for_when_the_stretch_fits_should_keep_the_scale() {
    // Arrange
    let mut view = followed(387.0, 200_000.0);
    view.zoom_in();
    let length = view.length();

    // Act
    view.make_room_for(TimeSpan::new(at(100_000.0), at(101_000.0)));

    // Assert
    assert!((view.length() - length).abs() < 1e-6);
    assert!(view.start() <= at(100_000.0) && view.end() >= at(101_000.0));
    assert!(!view.is_following());

    // Act
    view.make_room_for(TimeSpan::new(at(0.0), at(150_000.0)));

    // Assert
    assert_eq!(view.start(), at(0.0));
    assert!((view.length() - 150_000.0).abs() < 1e-6);
}

/// Covers DIAGTOOLS-032, DIAGTOOLS-133: a view that stands still does not go along with the session, and one that follows again has the present in it.
#[test]
fn follow_when_called_after_standing_still_should_bring_the_present_into_view() {
    // Arrange
    let mut view = followed(387.0, 5_000.0);
    view.stand_still();
    view.advance(at(100_000.0));
    assert_eq!(view.start(), at(0.0));

    // Act
    view.follow(at(100_000.0));

    // Assert
    assert!(view.is_following() && view.is_at_first_scale());
    assert!(view.start() < at(100_000.0) && view.end() > at(100_000.0));
}

proptest! {
    /// Covers DIAGTOOLS-021, DIAGTOOLS-030: a place in the view and its time belong together at every scale, and nothing begins before 0.
    #[test]
    fn time_at_when_given_the_place_of_a_time_should_return_that_time(steps in collection::vec(0_u8..5, 0..40), x in 0.0_f64..400.0) {
        // Arrange
        let now = at(500_000.0);
        let mut view = followed(400.0, 1_000.0);
        view.advance(now);

        // Act
        for step in steps {
            match step {
                0 => view.zoom_in(),
                1 => view.zoom_out(now, false),
                2 => view.scroll_to(at(x * 1_000.0), now, false),
                3 => view.reset(now),
                _ => view.make_room_for(TimeSpan::new(at(x), at(x * 900.0))),
            }
        }

        // Assert
        prop_assert!(view.start() >= at(0.0) && view.length() > 0.0);
        prop_assert!((view.x_of(view.time_at(x)) - x).abs() < 0.01);
    }
}

/// Covers MEMPROF-018: what is below the pointer stays there, and the part in view is as much longer or shorter as was asked for.
#[test]
fn zoom_around_when_a_time_is_in_view_should_keep_its_place() {
    // Arrange
    let mut view = TimeView::default();
    view.set_width(1_000.0, SessionTime::default());
    view.show(TimeSpan::new(SessionTime::from_milliseconds(10_000.0), SessionTime::from_milliseconds(20_000.0)));
    let time = SessionTime::from_milliseconds(17_500.0);
    let before = view.x_of(time);

    // Act
    view.zoom_around(time, 0.5);

    // Assert
    assert!((view.x_of(time) - before).abs() < 1e-6 && (view.length() - 5_000.0).abs() < 1e-6, "{view:?}");
    assert!(!view.is_following());
}

/// Covers MEMPROF-018: nothing before the session comes into view.
#[test]
fn zoom_around_when_the_view_would_begin_before_the_session_should_begin_with_it() {
    // Arrange
    let mut view = TimeView::default();
    view.show(TimeSpan::new(SessionTime::from_milliseconds(1_000.0), SessionTime::from_milliseconds(2_000.0)));

    // Act
    view.zoom_around(SessionTime::from_milliseconds(1_900.0), 100.0);

    // Assert
    assert_eq!(view.start(), SessionTime::default());
}
