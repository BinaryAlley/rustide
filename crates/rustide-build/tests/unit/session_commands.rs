//! Unit tests for the controls of a debugging session on the toolbar.

use std::{collections::BTreeSet, path::Path};

use crate::session_commands::TOOLBAR_GROUPS;

/// Covers DEBUGRUN-010 and AGENTS.md rule 16: every control of a session names an icon that was drawn, and no two controls share one.
#[test]
fn toolbar_groups_when_read_should_name_icons_that_were_drawn() {
    // Arrange
    let sources = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/icons/source");

    // Act
    let icons: Vec<&str> = TOOLBAR_GROUPS.iter().flat_map(|(_, _, buttons)| buttons.iter().map(|(_, icon, _)| *icon)).collect();

    // Assert
    for icon in &icons {
        assert!(sources.join(format!("{icon}.pcraft")).is_file(), "{icon} was not drawn");
    }
    let distinct: BTreeSet<&str> = icons.iter().copied().collect();
    assert_eq!(distinct.len(), icons.len(), "two controls share an icon: {icons:?}");
}
