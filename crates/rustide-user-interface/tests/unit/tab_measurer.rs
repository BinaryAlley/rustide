//! Unit tests for [`TabRoom`].

use super::TabRoom;

/// How wide each character is in these tests.
const CHARACTER_WIDTH: f32 = 10.0;

/// Returns the width of `text`.
fn width_of(text: &str) -> f32 {
    f32::from(u16::try_from(text.chars().count()).unwrap_or(u16::MAX)) * CHARACTER_WIDTH
}

/// Returns a room for tabs from `minimum` to `maximum` wide, which need 50 px for everything but the label.
const fn room(minimum: f32, maximum: f32) -> TabRoom {
    TabRoom { minimum, maximum, around_label: 50.0 }
}

#[test]
fn fit_when_the_limits_change_should_shorten_the_label_then_drop_it_then_the_pin_button() {
    // Arrange: the whole label needs 100 px, so the whole tab needs 150 px.
    let cases = [
        ("more than enough", room(60.0, 200.0), "Garden.txt", 150.0, true),
        ("exactly enough", room(60.0, 150.0), "Garden.txt", 150.0, true),
        ("widened", room(180.0, 200.0), "Garden.txt", 180.0, true),
        ("one character short", room(60.0, 149.0), "Gar...txt", 140.0, true),
        ("room for the ellipsis only", room(60.0, 85.0), "...", 80.0, true),
        ("no room for the ellipsis", room(60.0, 79.0), "", 60.0, true),
        ("room for the buttons only", room(36.0, 50.0), "", 50.0, true),
        ("no room for the pin button", room(36.0, 49.0), "", 49.0, false),
    ];

    for (case, tab_room, label, width, has_pin_button) in cases {
        // Act
        let measure = tab_room.fit("Garden.txt".into(), false, width_of);

        // Assert
        assert_eq!(measure.label.as_ref(), label, "DOCWELL-008: {case}");
        assert!((measure.width - width).abs() < f32::EPSILON, "DOCWELL-008: {case}: {}", measure.width);
        assert_eq!(measure.has_pin_button, has_pin_button, "DOCWELL-008: {case}");
    }
}
