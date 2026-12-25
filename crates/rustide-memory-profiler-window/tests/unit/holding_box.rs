use super::*;

/// Covers MEMPROF-141: each name leads back to its box.
#[test]
fn from_text_when_a_box_was_written_should_return_it() {
    // Arrange
    let boxes =
        [HoldingBox::SUBJECT, HoldingBox { stretch: HoldingStretch::Way(0), place: 0 }, HoldingBox { stretch: HoldingStretch::Way(4), place: 1_234_567 }];

    // Act
    let texts = boxes.map(HoldingBox::text);

    // Assert
    assert_eq!(texts, ["shared-0", "way-1-0", "way-5-1234567"]);
    assert_eq!(texts.map(|text| HoldingBox::from_text(&text)), boxes.map(Some));
}

/// Names that no box has, also hostile ones, lead nowhere.
#[test]
fn from_text_when_no_box_is_called_so_should_return_none() {
    // Arrange
    let names = ["", "-", "shared", "shared-", "way-0-1", "way-1", "way--1-0", "way-1-root", "object-1", "way-99999999999999999999-0"];

    // Act
    let found = names.map(HoldingBox::from_text);

    // Assert
    assert_eq!(found, [None; 10]);
}
