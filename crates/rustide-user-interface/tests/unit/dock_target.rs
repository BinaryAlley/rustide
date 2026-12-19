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
        DockTarget::Documents(GroupPosition::Center),
        DockTarget::Documents(GroupPosition::Inside(DockSide::Right)),
        DockTarget::Documents(GroupPosition::Outside(DockSide::Bottom)),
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
        "documents",
        "documents:",
        "documents:outside",
        "documents:outside:middle",
        "documents:center:left",
        "documents:1:center",
        "Documents:center",
    ];

    for text in cases {
        // Act
        let parsed = DockTarget::parse(text);

        // Assert
        assert_eq!(parsed, Err(DockingError::InvalidTarget { text: text.to_owned() }), "case: {text:?}");
    }
}

/// Covers the names that automation uses for the targets over the document area (DOCK-056, AGENTS.md rule 61).
#[test]
fn fmt_when_the_target_is_over_the_documents_should_name_them_and_the_place() {
    // Arrange
    let cases = [
        (GroupPosition::Center, "documents:center"),
        (GroupPosition::Inside(DockSide::Left), "documents:inside:left"),
        (GroupPosition::Outside(DockSide::Top), "documents:outside:top"),
    ];

    for (position, expected) in cases {
        // Act
        let text = DockTarget::Documents(position).to_string();

        // Assert
        assert_eq!(text, expected);
    }
}

/// Covers DOCK-056: only the outer targets over the document area do something yet. Those over tool windows and at the edges all do.
#[test]
fn is_implemented_when_the_targets_differ_should_be_false_only_for_tabs_among_and_splits_of_the_documents() {
    for side in [DockSide::Left, DockSide::Top, DockSide::Right, DockSide::Bottom] {
        // Act
        let over_documents =
            [GroupPosition::Center, GroupPosition::Inside(side), GroupPosition::Outside(side)].map(|position| DockTarget::Documents(position).is_implemented());
        let over_group = [GroupPosition::Center, GroupPosition::Inside(side), GroupPosition::Outside(side)]
            .map(|position| DockTarget::Group { group: GroupId(1), position }.is_implemented());

        // Assert
        assert_eq!(over_documents, [false, false, true], "{side:?}");
        assert_eq!((over_group, DockTarget::MainWindowEdge(side).is_implemented()), ([true; 3], true), "{side:?}");
    }
}
