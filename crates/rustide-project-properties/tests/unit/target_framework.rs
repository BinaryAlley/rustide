//! Unit tests for [`TargetFramework`].

use super::*;

/// Covers PROJPROP-041.
#[test]
fn parse_when_a_value_names_a_system_should_take_it_apart() {
    // Arrange
    let values = ["net9.0", "net9.0-windows", "net9.0-windows10.0.19041.0", "", "strange-", "net8.0-ios17.2"];

    // Act
    let parts = values.map(|value| {
        let framework = TargetFramework::parse(value);
        [FrameworkPart::Version, FrameworkPart::System, FrameworkPart::SystemVersion].map(|part| framework.part(part).to_owned())
    });

    // Assert
    let expected =
        [["net9.0", "", ""], ["net9.0", "windows", ""], ["net9.0", "windows", "10.0.19041.0"], ["", "", ""], ["strange", "", ""], ["net8.0", "ios", "17.2"]];
    assert_eq!(parts, expected.map(|row| row.map(str::to_owned)));
}

/// Covers PROJPROP-041.
#[test]
fn with_part_when_one_part_changes_should_keep_what_still_fits() {
    // Arrange
    let framework = || TargetFramework::parse("net9.0-windows10.0.19041.0");

    // Act
    let changed = [
        framework().with_part(FrameworkPart::Version, "net8.0").value(),
        framework().with_part(FrameworkPart::System, "Windows").value(),
        framework().with_part(FrameworkPart::System, "android").value(),
        framework().with_part(FrameworkPart::System, "").value(),
        framework().with_part(FrameworkPart::SystemVersion, "").value(),
        framework().with_part(FrameworkPart::Version, "netcoreapp3.1").value(),
    ];

    // Assert
    assert_eq!(changed, ["net8.0-windows10.0.19041.0", "net9.0-Windows10.0.19041.0", "net9.0-android", "net9.0", "net9.0-windows", "netcoreapp3.1"]);
}

/// Covers PROJPROP-041.
#[test]
fn knows_systems_when_a_version_is_older_than_five_should_return_false() {
    // Act
    let known = ["net5.0", "net10.0", "netcoreapp3.1", "netstandard2.0", "net48", ""].map(|value| TargetFramework::parse(value).knows_systems());

    // Assert
    assert_eq!(known, [true, true, false, false, false, false]);
}

/// Covers PROJPROP-041.
#[test]
fn is_later_than_when_versions_are_compared_should_compare_them_as_numbers() {
    // Arrange
    let is_later = |value: &str, latest: &str| TargetFramework::parse(value).is_later_than(latest);

    // Act
    let later =
        [is_later("net10.0", "9.0"), is_later("net9.0", "10.0"), is_later("net9.0", "9.0"), is_later("netstandard2.1", "1.0"), is_later("net10.0", "?")];

    // Assert
    assert_eq!(later, [true, false, false, false, false]);
}
