//! Unit tests for [`CrateRole`].

use crate::{CrateRole, Layer};

#[test]
fn of_crate_when_crate_is_in_the_table_should_return_its_role() {
    // Arrange
    let cases = [
        ("rustide-text", CrateRole::Layered(Layer::Zero)),
        ("rustide-workspace", CrateRole::Layered(Layer::Three)),
        ("rustide-cli", CrateRole::Layered(Layer::Applications)),
        ("rustide-testkit", CrateRole::TestSupport),
        ("xtask", CrateRole::BuildTooling),
    ];

    for (crate_name, expected) in cases {
        // Act
        let role = CrateRole::of_crate(crate_name);

        // Assert
        assert_eq!(role, Some(expected), "case: {crate_name}");
    }
}

#[test]
fn of_crate_when_crate_is_not_in_the_table_should_return_none() {
    // Arrange
    let cases = ["", "rustide-unknown", "RUSTIDE-TEXT", "rustide-text "];

    for crate_name in cases {
        // Act
        let role = CrateRole::of_crate(crate_name);

        // Assert
        assert_eq!(role, None, "case: {crate_name:?}");
    }
}
