//! Unit tests for the size of items of long states (specs/shell/reading-long-state.md).

use serde_json::{Value, json};

use super::{cut_off, json_size_within};

/// The most bytes that the texts of a cut item take (LONGSTATE-012).
const MEBIBYTE: usize = 1024 * 1024;

/// Returns the text in the field `field` of `item`.
fn text<'item>(item: &'item Value, field: &str) -> &'item str {
    item.get(field).and_then(Value::as_str).unwrap_or_default()
}

/// Covers LONGSTATE-012: the size is that of the text that is sent, with every escape in it.
#[test]
fn json_size_within_when_a_value_fits_exactly_should_return_the_length_of_its_json() {
    // Arrange
    let values = [json!(null), json!({}), json!({"name": "a\"\\\n\t\r\u{1}\u{8}\u{c}\u{7f}ß🦀", "rows": [1, 2.5, true]}), json!("\0".repeat(1_000))];

    for value in values {
        let length = value.to_string().len();

        // Act
        let sizes = [length, length - 1, usize::MAX].map(|limit| json_size_within(&value, limit));

        // Assert
        assert_eq!(sizes, [Some(length), None, Some(length)], "{value}");
    }
}

/// Covers LONGSTATE-012: the long texts share the mebibyte, the short ones stay whole, and the item says that it is cut off.
#[test]
fn cut_off_when_texts_are_long_should_cut_only_those_to_a_mebibyte_in_all() {
    // Arrange
    let item = json!({"id": "7", "name": "a".repeat(3 * MEBIBYTE), "level": 2, "parts": [{"text": "b".repeat(2 * MEBIBYTE)}, {"text": "short"}]});

    // Act
    let cut = cut_off(item);

    // Assert
    let long = [text(&cut, "name"), cut.pointer("/parts/0/text").and_then(Value::as_str).unwrap_or_default()].map(str::len);
    assert_eq!((text(&cut, "id"), cut.get("level"), cut.pointer("/parts/1/text")), ("7", Some(&json!(2)), Some(&json!("short"))));
    assert_eq!(cut.get("isCutOff"), Some(&json!(true)));
    assert!(long.iter().sum::<usize>() <= MEBIBYTE && long.iter().all(|length| *length > MEBIBYTE / 3), "{long:?}");
}

/// Covers LONGSTATE-012: characters that take several bytes, or an escape, are never cut apart and count as what they take in the answer.
#[test]
fn cut_off_when_characters_take_several_bytes_should_keep_whole_ones_and_count_them_as_json() {
    for character in ["🦀", "ß", "\u{1}", "\"", "\n"] {
        // Arrange
        let whole = character.repeat(5 * MEBIBYTE);

        // Act
        let cut = cut_off(json!({"value": whole}));

        // Assert
        let kept = text(&cut, "value");
        let size = json!(kept).to_string().len();
        assert!(whole.starts_with(kept), "{character:?}");
        assert!((MEBIBYTE - 8..=MEBIBYTE + 2).contains(&size), "{character:?} takes {size} bytes with its quotation marks");
    }
}

/// Covers LONGSTATE-012: an item without long texts is not changed.
#[test]
fn cut_off_when_no_text_is_long_should_return_the_item_as_it_is() {
    // Arrange
    let items = [json!({"name": "a".repeat(MEBIBYTE)}), json!({}), json!([1, 2, 3]), json!(null)];

    for item in items {
        // Act
        let same = cut_off(item.clone());

        // Assert
        assert!(same == item, "an item was changed");
    }
}
