//! Unit tests for [`HintLayout`].

use rustide_commands::CommandId;
use rustide_user_interface::{HintPart, HintPartPlace};

use super::{HintLayout, HintTarget};

/// How wide a glyph is here. A character is one wide.
const GLYPH: f32 = 10.0;

/// Returns a part with the id `id` at `place`.
fn part(id: &'static str, place: HintPartPlace, text: Option<&str>) -> HintPart {
    HintPart { id, place, icon: "test-passed", text: text.map(str::to_owned), tooltip: "Passed".to_owned(), command: CommandId::new("sample.show") }
}

/// Lays out `parts` around "2 references".
fn layout_of(parts: &[HintPart]) -> HintLayout {
    HintLayout::measured("2 references", parts, GLYPH, |text| f32::from(u16::try_from(text.len()).expect("the texts are short")))
}

/// Covers REFHINT-070.
#[test]
fn measured_when_there_are_no_parts_should_have_the_number_alone() {
    // Act
    let layout = layout_of(&[]);

    // Assert
    assert_eq!(layout.texts, vec![(0.0, "2 references".to_owned())]);
    assert_eq!(layout.place_of(HintTarget::Count), Some(0.0..12.0));
}

/// Covers REFHINT-070: whatever the order in which a feature gives its parts, those before the number stand before it, each a button of its own.
#[test]
fn measured_when_there_are_parts_should_put_each_at_its_side_with_a_line_between() {
    // Arrange
    let parts = [part("tests", HintPartPlace::After, Some("1/2 passing")), part("test", HintPartPlace::Before, None)];

    // Act
    let layout = layout_of(&parts);

    // Assert
    let targets: Vec<HintTarget> = layout.buttons.iter().map(|(target, _)| *target).collect();
    assert_eq!(targets, vec![HintTarget::Part("test"), HintTarget::Count, HintTarget::Part("tests")]);
    let texts: Vec<&str> = layout.texts.iter().map(|(_, text)| text.as_str()).collect();
    assert_eq!(texts, vec![" | ", "2 references", " | ", "1/2 passing"]);
    assert!(layout.buttons.is_sorted_by(|(_, first), (_, second)| first.end < second.start), "the buttons do not touch: {layout:?}");
}

/// Covers REFHINT-070.
#[test]
fn target_at_when_asked_should_tell_the_parts_and_the_gaps_between_apart() {
    // Arrange
    let layout = layout_of(&[part("test", HintPartPlace::Before, None)]);

    // Act
    let targets = [0.0, GLYPH + 1.0, GLYPH + 4.0, 1000.0].map(|x| layout.target_at(x));

    // Assert
    assert_eq!(targets, [Some(HintTarget::Part("test")), None, Some(HintTarget::Count), None]);
}
