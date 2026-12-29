//! Integration tests for [`RememberedPackageChoices`] (specs/shell/solution-folder-state.md, SOLSTATE-012; specs/packages/nuget-window.md, NUGET-007).

use rustide_workspace::{RememberedPackageChoices, fixtures::SolutionOnDisk};
use serde_json::{Value, json};

/// Covers SOLSTATE-012 and NUGET-007: what was written is read again, with a source and without one.
#[test]
fn read_when_choices_were_written_should_return_them() {
    // Arrange
    let files = SolutionOnDisk::new();
    let cases = [(Some("River"), false), (Some("River"), true), (None, true)];

    for (source, should_include_prerelease) in cases {
        let written = RememberedPackageChoices { source: source.map(str::to_owned), should_include_prerelease };

        // Act
        written.write(&files.state_folder()).expect("the folder is writable");
        let read = RememberedPackageChoices::read(&files.state_folder());

        // Assert
        assert_eq!(read, Some(written));
    }
}

/// Covers SOLSTATE-004: when the choices are the ones of a new solution again the file goes.
#[test]
fn write_when_the_choices_are_the_first_ones_should_forget_the_earlier_ones() {
    // Arrange
    let files = SolutionOnDisk::new();
    let folder = files.state_folder();
    RememberedPackageChoices { source: None, should_include_prerelease: true }.write(&folder).expect("the folder is writable");

    // Act
    let written = RememberedPackageChoices::default().write(&folder);

    // Assert
    assert_eq!((written, RememberedPackageChoices::read(&folder)), (Ok(()), None));
}

/// Covers SOLSTATE-012: what makes no sense is not taken, and a name that no source can have counts as none.
#[test]
fn read_when_the_content_makes_no_sense_should_not_take_it() {
    // Arrange
    let files = SolutionOnDisk::new();
    let folder = files.state_folder();
    let without_source = RememberedPackageChoices { source: None, should_include_prerelease: true };
    let cases: [(Value, Option<RememberedPackageChoices>); 6] = [
        (json!([]), None),
        (json!([null]), None),
        (json!([{ "source": "River" }]), None),
        (json!([{ "source": "River", "prerelease": "yes" }]), None),
        (json!([{ "source": 5, "prerelease": true }]), Some(without_source.clone())),
        (json!([{ "source": "a".repeat(257), "prerelease": true }]), Some(without_source)),
    ];

    for (choices, expected) in cases {
        let content = json!({ "kind": "packages", "format": 1, "choices": choices });
        folder.write(&SolutionOnDisk::state_name("packages.json"), content.to_string().as_bytes()).expect("the folder is writable");

        // Act
        let read = RememberedPackageChoices::read(&folder);

        // Assert
        assert_eq!(read, expected, "content: {content}");
    }
}
