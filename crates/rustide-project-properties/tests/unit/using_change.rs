//! Unit tests for [`UsingChange`] and the usings that can be typed.

use std::path::Path;

use proptest::prelude::*;

use super::*;

/// Covers PROJPROP-043: what C# knows as a global using is taken, without the spaces around it.
#[test]
fn checked_using_when_the_name_is_valid_should_return_it() {
    let cases = [
        ((" River.Water ", "", false), ("River.Water", None)),
        (("System.Math", "", true), ("System.Math", None)),
        (("System.Collections.Generic.List<(int, string[])>", "Pairs", false), ("System.Collections.Generic.List<(int, string[])>", Some("Pairs"))),
        (("global::River", " _r ", false), ("global::River", Some("_r"))),
    ];
    for ((name, alias, is_static), (expected_name, expected_alias)) in cases {
        // Act
        let using = checked_using(name, alias, is_static);

        // Assert
        let expected = GlobalUsing { name: expected_name.to_owned(), alias: expected_alias.map(str::to_owned), is_static };
        assert_eq!(using, Ok(expected), "case: {name}");
    }
}

/// Covers PROJPROP-043: what would be no using, several, or other code is refused.
#[test]
fn checked_using_when_it_cannot_be_one_should_say_why() {
    let long = "a".repeat(1_025);
    let cases = [
        ("", "", false),
        ("   ", "", false),
        ("River;System", "", false),
        ("River.*", "", false),
        ("$(Kind)", "", false),
        ("River\n", "a\nb", false),
        ("River {", "", false),
        ("River", "1st", false),
        ("River", "a.b", false),
        ("System.Math", "M", true),
        (long.as_str(), "", false),
    ];
    for (name, alias, is_static) in cases {
        // Act
        let refused = checked_using(name, alias, is_static);

        // Assert
        assert!(refused.as_ref().is_err_and(|reason| reason.ends_with('.')), "case: {name:?} {alias:?}: {refused:?}");
    }
}

/// Covers PROJPROP-043: an entry that something else has changed is not touched.
#[test]
fn apply_when_the_using_is_gone_should_say_so() {
    // Arrange
    let file = ProjectFile::read(Path::new("River.Gate.csproj"), "<Project />").expect("the text is a project");
    let using = checked_using("River", "", false).expect("the using is valid");

    // Act
    let refused = [UsingChange::Remove(using.clone()), UsingChange::Replace { before: using.clone(), after: using }].map(|change| change.apply(&file));

    // Assert
    assert!(refused.iter().all(Result::is_err), "{refused:?}");
}

proptest! {
    /// Covers PROJPROP-043: whatever is typed, what is accepted is one entry of the project file.
    #[test]
    fn checked_using_when_given_any_text_should_accept_only_what_stays_one_entry(name in "\\PC{0,24}", alias in "\\PC{0,8}", is_static: bool) {
        // Arrange
        let file = ProjectFile::read(Path::new("River.Gate.csproj"), "<Project />").expect("the text is a project");

        // Act
        let accepted = checked_using(&name, &alias, is_static);

        // Assert
        if let Ok(using) = accepted {
            let written = UsingChange::Add(using.clone()).apply(&file).expect("a new using can be added");
            let entries = written.usings();
            prop_assert_eq!(entries.len(), 1);
            prop_assert!(entries.iter().all(|entry| entry.is_plain && entry.using == using), "{:?}", entries);
        }
    }
}
