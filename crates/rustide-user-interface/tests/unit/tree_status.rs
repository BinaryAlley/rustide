//! Unit tests for [`TreeStatus`].

use std::path::Path;

use crate::TreeStatus;

/// Every status, in the order the tests check them.
const STATUSES: [TreeStatus; 5] = [TreeStatus::Unchanged, TreeStatus::Modified, TreeStatus::New, TreeStatus::Ignored, TreeStatus::InConflict];

/// Covers GITLINK-020: every status has a glyph that was drawn and is in the icon sources.
#[test]
fn icon_when_called_should_name_a_drawn_icon_for_every_status() {
    // Arrange
    let sources = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/icons/source");

    for status in STATUSES {
        // Act
        let icon = status.icon();

        // Assert
        assert!(sources.join(format!("{icon}.pcraft")).is_file(), "{status:?}: {icon} was drawn");
    }
}

/// Covers GITLINK-020: no two statuses share a glyph.
#[test]
fn icon_when_called_should_give_each_status_an_icon_of_its_own() {
    // Arrange
    let mut icons: Vec<&str> = STATUSES.iter().map(|status| status.icon()).collect();

    // Act
    icons.sort_unstable();
    icons.dedup();

    // Assert
    assert_eq!(icons.len(), STATUSES.len());
}

/// Covers GITLINK-023: every status has its words for the tooltip.
#[test]
fn tooltip_when_called_should_say_the_state_in_words() {
    // Arrange
    let cases = [
        (TreeStatus::Unchanged, "Unchanged"),
        (TreeStatus::Modified, "Modified"),
        (TreeStatus::New, "New"),
        (TreeStatus::Ignored, "Ignored"),
        (TreeStatus::InConflict, "In conflict"),
    ];

    for (status, words) in cases {
        // Act
        let tooltip = status.tooltip();

        // Assert
        assert_eq!(tooltip, words, "{status:?}");
    }
}

/// Covers GITLINK-023: every status has a lower-case name of its own for automation.
#[test]
fn name_when_called_should_be_lower_case_and_unique() {
    // Arrange
    let names = STATUSES.map(TreeStatus::name);

    // Act
    let mut unique = names.to_vec();
    unique.sort_unstable();
    unique.dedup();

    // Assert
    assert!(names.iter().all(|name| !name.is_empty() && name.chars().all(|character| character.is_ascii_lowercase() || character == '-')));
    assert_eq!(unique.len(), STATUSES.len(), "names: {names:?}");
    assert_eq!(names, ["unchanged", "modified", "new", "ignored", "conflict"], "the names states use");
}
