//! Unit tests for [`TabWidth`].

use serde_json::{Value, json};

use crate::{error::TabWidthError, tab_width::TabWidth};

#[test]
fn new_when_the_width_is_at_or_past_a_limit_should_refuse_what_is_outside() {
    // Arrange
    let cases = [(0, false), (39, false), (40, true), (500, true), (501, false), (u16::MAX, false)];

    for (width, is_allowed) in cases {
        // Act
        let limit = TabWidth::new(width);

        // Assert
        let expected = if is_allowed { Ok(width) } else { Err(TabWidthError { width, smallest: 40, largest: 500 }) };
        assert_eq!(limit.map(TabWidth::get), expected, "DOCWELL-008: {width}");
    }
}

#[test]
fn deserialize_when_the_value_is_not_allowed_should_fail_and_otherwise_give_back_what_was_written() {
    // Arrange
    let refused = [json!(39), json!(501), json!(-1), json!(100.5), json!("100"), Value::Null];

    for value in refused {
        // Act
        let limit = serde_json::from_value::<TabWidth>(value.clone());

        // Assert
        assert!(limit.is_err(), "ADR 0004: {value}");
    }
    let written = serde_json::to_value(TabWidth::DEFAULT_MAXIMUM).expect("a width can be written");
    assert_eq!(written, json!(215), "DOCWELL-008: a plain number in the settings file");
    assert_eq!(serde_json::from_value::<TabWidth>(written).ok(), Some(TabWidth::DEFAULT_MAXIMUM));
}
