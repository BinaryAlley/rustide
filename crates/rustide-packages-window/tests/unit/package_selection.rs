//! Unit tests for [`PackageSelection`].

use super::*;

/// Returns the selection of the installed package Alpha, whose `versions` one source has told. The project names `range` for it, if that is given.
fn selection(versions: &[(&str, bool)], range: Option<&str>) -> PackageSelection {
    let versions = versions.iter().map(|(version, is_prerelease)| PackageVersion { version: (*version).to_owned(), is_prerelease: *is_prerelease }).collect();
    let mut selection = PackageSelection::new("Alpha".to_owned(), PackagePage::Installed, CommandOrigin::User);
    selection.take_versions("River", Ok(ListedVersions { versions, left_out_count: 0 }));
    selection.installed_version = Some("1.0.0".to_owned());
    selection.chosen_version = Some("1.0.0".to_owned());
    selection.range = range.map(str::to_owned);
    selection.is_range_chosen = range.is_some();
    selection
}

/// Returns what `choices` say.
fn labels(choices: &[VersionChoice]) -> Vec<&str> {
    choices.iter().map(|choice| choice.label.as_str()).collect()
}

/// Returns the versions that have the mark among `choices`.
fn marked(choices: &[VersionChoice]) -> Vec<&str> {
    choices.iter().filter(|choice| choice.is_marked).map(|choice| choice.version.as_str()).collect()
}

/// Covers NUGET-022: the list begins with what the project has, then come the latest versions, and below the line all of them, the newest first.
#[test]
fn choices_when_versions_are_known_should_begin_with_what_the_project_has() {
    for (range, first) in [(None, "1.0.0"), (Some("[1.0,2.0)"), "[1.0,2.0)")] {
        // Arrange
        let selection = selection(&[("1.0.0", false), ("2.0.0-beta.1", true), ("1.2.0", false)], range);

        // Act
        let (top, all) = (selection.first_choices(), selection.all_choices());

        // Assert
        assert_eq!(labels(&top), [first, "Latest stable 1.2.0", "Latest prerelease 2.0.0-beta.1"], "{range:?}");
        assert_eq!(top[0].version, first, "{range:?}");
        assert_eq!(labels(&all), ["2.0.0-beta.1", "1.2.0", "1.0.0"], "{range:?}");
        assert_eq!((marked(&top), marked(&all)), (Vec::new(), vec!["1.0.0"]), "{range:?}");
    }
}

/// Covers NUGET-022: a package that is not installed has no first entry of its own.
#[test]
fn first_choices_when_the_package_is_not_installed_should_begin_with_the_latest_version() {
    // Arrange
    let mut selection = selection(&[("1.2.0", false)], None);
    selection.installed_version = None;

    // Act
    let top = selection.first_choices();

    // Assert
    assert_eq!(labels(&top), ["Latest stable 1.2.0"]);
}

/// Covers NUGET-022: with a range the version in use stays the marked one when another is chosen; without one the mark follows the choice.
#[test]
fn all_choices_when_another_version_is_chosen_should_mark_the_one_in_use_only_with_a_range() {
    for (range, expected) in [(None, "1.2.0"), (Some("1.*"), "1.0.0")] {
        // Arrange
        let mut selection = selection(&[("1.0.0", false), ("1.2.0", false)], range);
        selection.chosen_version = Some("1.2.0".to_owned());
        selection.is_range_chosen = false;

        // Act
        let all = selection.all_choices();

        // Assert
        assert_eq!(marked(&all), [expected], "{range:?}");
    }
}

/// Covers NUGET-021 and NUGET-022: with a range there is nothing to update until a version is chosen, and then also the one in use is a change.
#[test]
fn is_other_version_chosen_when_the_project_has_a_range_should_follow_the_choice() {
    // Arrange
    let mut selection = selection(&[("1.0.0", false)], Some("[1.0,2.0)"));
    let at_first = (selection.is_other_version_chosen(), selection.chosen_text().map(str::to_owned));

    // Act
    selection.is_range_chosen = false;

    // Assert
    assert_eq!(at_first, (false, Some("[1.0,2.0)".to_owned())));
    assert_eq!((selection.is_other_version_chosen(), selection.chosen_text()), (true, Some("1.0.0")));
}
