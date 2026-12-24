//! Integration tests for [`StateFileName`] (ADR 0007): no name leads out of the folder in which Rustide remembers things about a solution.

use rustide_workspace::{SolutionStateError, StateFileName};

#[test]
fn try_new_when_the_name_stays_in_the_folder_should_keep_it() {
    for name in ["documents.json", "builds", "builds/3f9a.json", "builds/3f9a.void.json", "one/two/three.json", "a..b", ".hidden", "Gr\u{fc}\u{df}e.json"] {
        // Act
        let created = StateFileName::try_new(name);

        // Assert
        assert_eq!(created.as_ref().map(StateFileName::as_str), Ok(name));
    }
}

#[test]
fn try_new_when_a_part_is_empty_or_leads_elsewhere_should_refuse_the_name() {
    let names = [
        "",
        "/",
        "/documents.json",
        "//server/share",
        "builds/",
        "builds//3f9a.json",
        ".",
        "..",
        "./documents.json",
        "../documents.json",
        "builds/.",
        "builds/..",
        "builds/../../../Shop.slnx",
        "\\documents.json",
        "..\\documents.json",
        "builds\\3f9a.json",
        "C:",
        "C:documents.json",
        "C:/documents.json",
        "documents.json:stream",
        "builds:$INDEX_ALLOCATION/3f9a.json",
    ];

    for name in names {
        // Act
        let created = StateFileName::try_new(name);

        // Assert
        assert_eq!(created, Err(SolutionStateError::InvalidName { name: name.to_owned() }));
    }
}
