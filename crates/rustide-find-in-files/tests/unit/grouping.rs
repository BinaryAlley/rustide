//! Unit tests for [`Grouping`].

use serde_json::json;

use crate::grouping::{GroupLevel, Grouping};

/// Covers FINDFILES-088: every combination of the levels has its name, is read from it again, and is kept so in the settings.
#[test]
fn from_name_when_it_names_levels_should_return_them_in_their_order() {
    let cases = [
        ("none", "No Grouping", vec![]),
        ("path", "Path only", vec![GroupLevel::Path]),
        ("path-then-file", "Path then File", vec![GroupLevel::Path, GroupLevel::File]),
        ("extension-then-file-then-path", "Extension, File then Path", vec![GroupLevel::Extension, GroupLevel::File, GroupLevel::Path]),
    ];
    for (name, label, levels) in cases {
        // Act
        let grouping = Grouping::from_name(name).expect("it is a grouping");

        // Assert
        assert_eq!((grouping.levels().collect::<Vec<_>>(), grouping.name(), grouping.label()), (levels, name.to_owned(), label.to_owned()));
        assert_eq!(serde_json::to_value(grouping).expect("it can be written"), json!(name));
        assert_eq!(serde_json::from_value::<Grouping>(json!(name)).expect("it can be read"), grouping);
    }
}

#[test]
fn from_name_when_it_makes_no_sense_should_say_so() {
    for name in ["", "color", "path-then-", "path-file", "file-then-file", "none-then-path", "path-then-file-then-extension-then-path"] {
        // Act
        let grouping = Grouping::from_name(name);

        // Assert
        assert!(grouping.is_err_and(|reason| reason.contains(name)), "{name}");
        assert!(serde_json::from_value::<Grouping>(json!(name)).is_err(), "{name}");
    }
}

/// Covers FINDFILES-088: a level that is switched on is the innermost one, and the others keep their order.
#[test]
fn with_toggled_when_called_should_take_the_level_out_or_add_it_inside() {
    // Act
    let without = Grouping::PATH_THEN_FILE.with_toggled(GroupLevel::Path);
    let with = without.with_toggled(GroupLevel::Path);

    // Assert
    assert_eq!([without, with, without.with_toggled(GroupLevel::File)].map(Grouping::name), ["file", "file-then-path", "none"]);
}
