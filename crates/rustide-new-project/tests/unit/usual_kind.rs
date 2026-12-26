//! Unit tests for [`UsualKind`], [`picture_of`] and [`language_mark`].

use std::collections::BTreeSet;

use crate::{
    fixtures::offered_kind,
    usual_kind::{USUAL_KINDS, UsualKind, language_mark, picture_of},
};

/// Covers NEWPROJ-070: a kind is known by any of its short names, in any letter case, and Rustide claims nothing about one that it does not know.
#[test]
fn usual_kind_of_when_a_short_name_is_known_should_say_what_it_is() {
    // Arrange
    let cases = [("console", Some(3)), ("RAZOR", Some(3)), ("wpf", Some(1)), ("blazorwebworker", None), ("river", None)];

    for (name, platform_count) in cases {
        // Act
        let usual = UsualKind::of(&offered_kind(name, None));

        // Assert
        assert_eq!(usual.map(|known| known.platforms.len()), platform_count, "case: {name}");
        assert!(usual.is_none_or(|known| known.sentence.ends_with('.')), "case: {name}");
    }
}

/// Covers NEWPROJ-070: a kind for Windows is one whose sentence speaks of Windows Forms or WPF.
#[test]
fn usual_kinds_when_they_speak_of_windows_should_run_only_there() {
    for usual in USUAL_KINDS {
        let speaks_of_windows = ["Windows Forms", "WPF", "for Windows"].iter().any(|word| usual.sentence.contains(word));
        assert_eq!(usual.platforms == ["Windows"], speaks_of_windows, "case: {usual:?}");
    }
}

/// Covers NEWPROJ-070: no short name stands for two kinds, because the first one would hide the other.
#[test]
fn usual_kinds_when_compared_should_share_no_short_name() {
    let names: Vec<&str> = USUAL_KINDS.iter().flat_map(|usual| usual.short_names.iter().copied()).collect();
    assert_eq!(names.iter().collect::<BTreeSet<_>>().len(), names.len());
}

/// Covers NEWPROJ-070: the picture of a usual kind, that of the parts for Blazor, and the general one for every other kind.
#[test]
fn picture_of_when_a_kind_is_given_should_name_its_picture() {
    // Arrange
    let cases = [("worker", "service"), ("blazorwasm-servicedefaults", "class-library"), ("river", "other")];

    for (name, expected) in cases {
        // Act
        let picture = picture_of(&offered_kind(name, None));

        // Assert
        assert_eq!(picture, expected, "case: {name}");
    }
}

/// Covers NEWPROJ-070: three languages have a mark, and another one has none.
#[test]
fn language_mark_when_a_language_is_given_should_name_its_mark() {
    assert_eq!(["C#", "f#", "VB", "Latin"].map(language_mark), [Some("language-csharp"), Some("language-fsharp"), Some("language-visual-basic"), None]);
}
