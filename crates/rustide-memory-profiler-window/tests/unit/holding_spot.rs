use super::*;

/// Covers MEMPROF-141: each name leads back to what it was written for, and one that nothing has leads nowhere.
#[test]
fn from_text_when_a_spot_was_written_should_return_it() {
    // Arrange
    let spots = [
        HoldingSpot::Object(HoldingBox { stretch: HoldingStretch::Way(1), place: 7 }),
        HoldingSpot::LeftOut(HoldingStretch::Shared),
        HoldingSpot::LeftOut(HoldingStretch::Way(0)),
    ];

    // Act
    let texts = spots.map(HoldingSpot::text);
    let unknown = ["-left-out", "way-0-left-out", "shared-left-out-left-out", "left-out", "way-1-root"].map(HoldingSpot::from_text);

    // Assert
    assert_eq!(texts, ["way-2-7", "shared-left-out", "way-1-left-out"]);
    assert_eq!(texts.map(|text| HoldingSpot::from_text(&text)), spots.map(Some));
    assert_eq!(unknown, [None; 5]);
}
