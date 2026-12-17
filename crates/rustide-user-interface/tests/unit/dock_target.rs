//! Unit tests for [`DockTarget`].

use crate::{DockSide, DockTarget, DockingError, GroupId, GroupPosition};

#[test]
fn parse_when_text_was_written_by_display_should_give_the_same_target() {
    // Arrange
    let cases = [
        DockTarget::MainWindowEdge(DockSide::Bottom),
        DockTarget::Group { group: GroupId(3), position: GroupPosition::Center },
        DockTarget::Group { group: GroupId(12), position: GroupPosition::Inside(DockSide::Left) },
        DockTarget::Group { group: GroupId(1), position: GroupPosition::Outside(DockSide::Top) },
    ];

    for target in cases {
        // Act
        let parsed = DockTarget::parse(&target.to_string());

        // Assert
        assert_eq!(parsed, Ok(target), "case: {target}");
    }
}

#[test]
fn parse_when_text_is_not_a_target_should_fail() {
    // Arrange
    let cases = [
        "",
        "edge",
        "edge:middle",
        "group:x:center",
        "group:1",
        "group:1:inside",
        "group:1:inside:up",
        "group:1:center:left",
        "window:1:center",
        "group:-1:center",
    ];

    for text in cases {
        // Act
        let parsed = DockTarget::parse(text);

        // Assert
        assert_eq!(parsed, Err(DockingError::InvalidTarget { text: text.to_owned() }), "case: {text:?}");
    }
}
