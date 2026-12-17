//! Unit tests for the vertical labels of auto-hide tabs.

use crate::vertical_label::{LabelTurn, VerticalLabel};

/// A clockwise label as the right strip draws it.
fn label(text: &str, turn: LabelTurn) -> VerticalLabel<'_> {
    VerticalLabel { text, length: 90.0, thickness: 25.0, baseline: 9.0, family: "Segoe UI", size: 12.0, turn }
}

#[test]
fn to_svg_when_turned_clockwise_should_turn_the_text_round_its_baseline_at_the_top() {
    // Act
    let svg = label("Solution Explorer", LabelTurn::Clockwise).to_svg();

    // Assert
    assert!(svg.contains(r#"width="25" height="90""#), "{svg}");
    assert!(svg.contains(r#"transform="translate(9 0) rotate(90)""#), "{svg}");
    assert!(svg.contains(">Solution Explorer</text>"), "{svg}");
}

#[test]
fn to_svg_when_turned_counterclockwise_should_start_the_text_at_the_bottom_mirrored() {
    // Act
    let svg = label("Output", LabelTurn::Counterclockwise).to_svg();

    // Assert
    assert!(svg.contains(r#"transform="translate(16 90) rotate(-90)""#), "{svg}");
}

#[test]
fn to_svg_when_the_text_has_markup_characters_should_escape_them() {
    // Act
    let svg = label(r#"Find & <Replace> "All""#, LabelTurn::Clockwise).to_svg();

    // Assert
    assert!(svg.contains(">Find &amp; &lt;Replace&gt; &quot;All&quot;</text>"), "{svg}");
}
