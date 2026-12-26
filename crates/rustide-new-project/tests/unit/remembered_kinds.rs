//! Unit tests for [`RememberedKinds`].

use super::KIND_COUNT;
use crate::{kind_name::KindName, remembered_kinds::RememberedKinds};

/// Returns the name of the kind `kind` for `language`.
fn name(kind: &str, language: Option<&str>) -> KindName {
    KindName { kind: kind.to_owned(), language: language.map(str::to_owned) }
}

#[test]
fn note_when_a_kind_is_used_again_should_move_it_to_the_front() {
    // Arrange
    let mut kinds = RememberedKinds::default();
    let [first, second, third] = [name("console", Some("C#")), name("console", Some("F#")), name("river", None)];

    // Act
    for used in [&first, &second, &third, &first] {
        kinds.note(used);
    }

    // Assert
    assert_eq!(kinds.names(), [first, third, second]);
}

#[test]
fn note_when_many_kinds_are_used_should_keep_the_last_ones() {
    // Arrange
    let mut kinds = RememberedKinds::default();

    // Act
    for number in 0..=KIND_COUNT {
        kinds.note(&name(&number.to_string(), None));
    }

    // Assert
    assert_eq!(kinds.names().len(), KIND_COUNT);
    assert_eq!(kinds.names().first(), Some(&name(&KIND_COUNT.to_string(), None)));
    assert!(!kinds.names().contains(&name("0", None)));
}
