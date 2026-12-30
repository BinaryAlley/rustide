//! Unit tests for the text of a reference hint as a button.

use rustide_language::ReferenceCount;

use crate::{reference_hint_button::hint_tooltip, reference_list::SHOW_REFERENCES_KEY};

/// Covers REFHINT-063: the tooltip says how many references there are, whether there are more, and which key lists them.
#[test]
fn hint_tooltip_when_there_are_references_should_say_how_many_and_name_the_key() {
    for (count, has_more, expected) in [(1, false, "in 1 place."), (65, false, "in 65 places."), (99, true, "in more than 99 places.")] {
        // Act
        let tooltip = hint_tooltip(ReferenceCount { count, has_more });

        // Assert
        assert!(tooltip.contains(expected), "{count}: {tooltip}");
        assert!(tooltip.contains(SHOW_REFERENCES_KEY), "{count}: {tooltip}");
    }
}
