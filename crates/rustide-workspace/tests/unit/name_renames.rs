//! Unit tests for [`ConfigurationRenames`].

use crate::{ConfigurationRenames, NameRenames};

/// Returns the names of the file that `renames` have another name for, with that.
fn renamed(renames: &NameRenames) -> Vec<(&str, &str)> {
    renames.renamed().collect()
}

/// Covers BUILDCONFIG-055: several renamings count as one from the name in the file, and one that is taken back as none.
#[test]
fn rename_when_a_name_is_renamed_again_should_tell_the_last_name() {
    // Arrange
    let mut twice = NameRenames::default();
    let mut back = NameRenames::default();
    let mut swapped = NameRenames::default();

    // Act
    for (old, new) in [("Release", "Test"), ("test", "Live")] {
        twice.rename(old, new);
    }
    for (old, new) in [("Release", "Test"), ("Test", "Release")] {
        back.rename(old, new);
    }
    for (old, new) in [("Debug", "Other"), ("Release", "Debug"), ("Other", "Release")] {
        swapped.rename(old, new);
    }

    // Assert
    assert_eq!((twice.new_name("RELEASE"), twice.new_name("Test")), (Some("Live"), None));
    assert_eq!(renamed(&back), []);
    assert_eq!(renamed(&swapped), [("Debug", "Release"), ("Release", "Debug")]);
}

/// Covers BUILDCONFIG-055: a name that is gone, or that was added under a name that the file has too, is not one that was renamed.
#[test]
fn rename_when_the_name_is_not_that_of_the_file_should_tell_nothing_of_it() {
    // Arrange
    let mut added = NameRenames::default();
    let mut replaced = NameRenames::default();
    let mut gone = NameRenames::default();

    // Act
    added.add("Staging");
    added.rename("Staging", "Live");
    replaced.remove("Release");
    replaced.add("Release");
    replaced.rename("Release", "Live");
    gone.rename("Release", "Live");
    gone.remove("Live");

    // Assert
    assert_eq!([renamed(&added), renamed(&replaced), renamed(&gone)], [vec![], vec![], vec![]]);
}

/// Covers BUILDCONFIG-055: what was written already does not count again, and what happened while the file was written does.
#[test]
fn since_when_names_changed_after_the_writing_began_should_tell_only_that() {
    // Arrange
    let mut saved = ConfigurationRenames::default();
    saved.configurations.rename("Debug", "Dev");
    saved.configurations.rename("Release", "Test");
    saved.platforms.rename("x64", "AMD64");
    let mut now = saved.clone();
    now.configurations.rename("Test", "Live");
    now.configurations.rename("Nightly", "Daily");

    // Act
    let later = now.since(&saved);

    // Assert
    assert_eq!(renamed(&later.configurations), [("Test", "Live"), ("Nightly", "Daily")]);
    assert!(renamed(&later.platforms).is_empty() && !later.is_empty());
    assert!(saved.since(&saved).is_empty());
}
