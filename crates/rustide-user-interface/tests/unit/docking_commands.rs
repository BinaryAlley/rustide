//! Unit tests for the docking commands' argument parsing.

use gpui::{Bounds, DisplayId, point, px, size};
use rustide_commands::CommandArguments;

use super::{floating_bounds, floating_bounds_on, parse_split_path};
use crate::{FloatingBounds, Monitor, MonitorId};

#[test]
fn parse_split_path_when_the_text_is_empty_should_name_the_root() {
    // Act
    let path = parse_split_path("");

    // Assert
    assert_eq!(path, Ok(Vec::new()));
}

#[test]
fn parse_split_path_when_the_text_has_indexes_should_return_them_in_order() {
    // Act
    let path = parse_split_path("2/0/1");

    // Assert
    assert_eq!(path, Ok(vec![2, 0, 1]));
}

#[test]
fn parse_split_path_when_a_part_is_not_a_number_should_fail() {
    // Act
    let path = parse_split_path("1/left");

    // Assert
    assert_eq!(path, Err("1/left is not a split path".to_owned()));
}

#[test]
fn floating_bounds_when_nothing_is_given_should_use_the_defaults() {
    // Act
    let bounds = floating_bounds(&CommandArguments::default());

    // Assert
    assert_eq!(bounds.map(|given| (given.width, given.height)), Ok((360.0, 520.0)));
}

#[test]
fn floating_bounds_when_all_are_given_should_use_them() {
    // Arrange
    let arguments = CommandArguments::default().with("x", "10").with("y", "-20.5").with("width", "300").with("height", "400");

    // Act
    let bounds = floating_bounds(&arguments);

    // Assert
    assert_eq!(bounds, Ok(FloatingBounds { x: 10.0, y: -20.5, width: 300.0, height: 400.0 }));
}

#[test]
fn floating_bounds_when_a_value_is_wrong_should_fail() {
    // Arrange
    let cases = [("x", "left"), ("y", "NaN"), ("width", "0"), ("height", "-5")];

    for (name, value) in cases {
        // Act
        let bounds = floating_bounds(&CommandArguments::default().with(name, value));

        // Assert
        assert!(bounds.is_err(), "{name}={value}");
    }
}

/// Covers DOCK-043 for agents: a window opens on the monitor that is named, also when nothing says where on it.
#[test]
fn floating_bounds_on_when_a_part_of_the_place_is_left_out_should_count_it_from_the_corner_of_the_monitor() {
    // Arrange
    let usable = Bounds::new(point(px(1920.0), px(-400.0)), size(px(2560.0), px(1400.0)));
    let monitor = Monitor { id: MonitorId::new("second"), display: DisplayId::new(2), usable, scale_factor: 1.0 };
    let nothing = CommandArguments::default();
    let only_x = CommandArguments::default().with("x", "2000");
    let both = CommandArguments::default().with("x", "2000").with("y", "30");

    // Act
    let [on_first, unplaced, half_placed, placed] =
        [(&nothing, None), (&nothing, Some(&monitor)), (&only_x, Some(&monitor)), (&both, Some(&monitor))].map(|(arguments, named)| {
            let bounds = floating_bounds_on(arguments, named).expect("the arguments are numbers");
            (bounds.x, bounds.y)
        });

    // Assert
    assert_eq!(unplaced, (on_first.0 + 1920.0, on_first.1 - 400.0));
    assert_eq!(half_placed, (2000.0, on_first.1 - 400.0));
    assert_eq!(placed, (2000.0, 30.0));
}
