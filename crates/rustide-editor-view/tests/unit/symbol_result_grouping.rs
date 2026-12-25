//! Unit tests for [`SymbolResultGrouping`].

use serde_json::json;

use crate::symbol_result_grouping::{GROUPING_CHOICES, SymbolResultGrouping};

/// Covers FINDREF-017 and FINDREF-021: every grouping has a name of its own, which commands, the state and the stored setting share, and a row in the box.
#[test]
fn from_name_when_given_the_name_of_a_grouping_should_return_it() {
    for grouping in SymbolResultGrouping::ALL {
        // Arrange
        let name = grouping.name();

        // Act
        let found = SymbolResultGrouping::from_name(name);

        // Assert
        assert_eq!(found, Some(grouping));
        assert_eq!(serde_json::to_value(grouping).ok(), Some(json!(name)));
        assert_eq!(GROUPING_CHOICES.iter().filter(|(label, choice)| *choice == Some(grouping) && *label == grouping.label()).count(), 1, "{name}");
    }
    assert_eq!(SymbolResultGrouping::from_name("path-then-definition"), None);
}
