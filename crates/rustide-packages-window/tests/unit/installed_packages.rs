//! Tests for [`InstalledPackages`].

use super::*;

/// Returns the package `name` in version 1.0.0, which the project names unless `is_transitive`.
fn package(name: &str, is_transitive: bool, obstacle: Option<PackageObstacle>) -> InstalledPackage {
    let level = if is_transitive { InstalledPackageLevel::Transitive } else { InstalledPackageLevel::TopLevel { version_range: None, obstacle } };
    InstalledPackage { name: name.to_owned(), version: Some("1.0.0".to_owned()), level, frameworks: Vec::new(), description: None, authors: None }
}

/// Covers NUGET-012: the top-level packages come first, a name counts once whatever its capitals, and each is found by its name.
#[test]
fn restored_when_the_levels_are_mixed_should_put_the_top_level_ones_first() {
    // Act
    let packages = InstalledPackages::restored(vec![package("Deep", true, None), package("Top", false, None), package("TOP", true, None)], 3);

    // Assert
    let names: Vec<&str> = packages.entries().iter().map(|entry| entry.package.name.as_str()).collect();
    assert_eq!(names, ["Top", "Deep"]);
    assert_eq!((packages.top_level_count(), packages.transitive_count(), packages.left_out_count(), packages.is_restored()), (1, 1, 3, true));
    assert_eq!(packages.find("dEEP").map(|entry| entry.package.name.as_str()), Some("Deep"));
    assert_eq!(packages.find("Other"), None);
}

/// Covers NUGET-050: before the first restore a range is no version that a source can be asked about.
#[test]
fn named_when_a_reference_has_a_range_should_have_no_identity_for_it() {
    // Arrange
    let reference = |name: &str, version: Option<&str>| PackageReference { name: name.to_owned(), version: version.map(str::to_owned) };

    // Act
    let packages = InstalledPackages::named(&[reference("Plain", Some("1.0.0")), reference("Range", Some("[1.0,2.0)")), reference("Central", None)]);

    // Assert
    let known: Vec<bool> = packages.entries().iter().map(|entry| entry.identity().is_some()).collect();
    assert_eq!((known, packages.is_restored()), (vec![true, false, false], false));
}

/// Covers NUGET-022: a range is told as the project has it, and one in a central file as NuGet writes it. One version is no range, however it is written.
#[test]
fn range_when_the_project_or_the_central_file_names_one_should_be_told() {
    let cases = [
        ("a plain version", Some("1.0.0"), Some("[1.0.0, )"), None),
        ("a range", Some("[1.0,2.0)"), Some("[1.0.0, 2.0.0)"), Some("[1.0,2.0)")),
        ("a floating version", Some("1.*"), Some("[1.*, )"), Some("1.*")),
        ("a central version", None, Some("[1.0.0, )"), None),
        ("a central range", None, Some("[1.0.0, 2.0.0)"), Some("[1.0.0, 2.0.0)")),
        ("a central floating version", None, Some("[1.*, )"), Some("1.*")),
        ("nothing", None, None, None),
    ];
    for (case, named, restored, expected) in cases {
        // Arrange
        let level = InstalledPackageLevel::TopLevel { version_range: restored.map(str::to_owned), obstacle: None };
        let packages = InstalledPackages::restored(vec![InstalledPackage { level, ..package("Alpha", false, None) }], 0);
        let references = [PackageReference { name: "alpha".to_owned(), version: named.map(str::to_owned) }];

        // Act
        let range = packages.find("Alpha").and_then(|entry| entry.range(&references));

        // Assert
        assert_eq!(range.as_deref(), expected, "case: {case}");
    }
}

/// Covers NUGET-036: only a package that the project names has an update, and not one that the SDK brings.
#[test]
fn update_of_when_the_package_is_not_the_projects_own_should_be_none() {
    // Arrange
    let listed = vec![package("Own", false, None), package("Sdk", false, Some(PackageObstacle::FromSdk)), package("Deep", true, None)];
    let packages = InstalledPackages::restored(listed, 0);
    let latest = PackageNews { latest_stable_version: Some("2.0.0".to_owned()), ..PackageNews::default() };
    let news: HashMap<String, PackageNews> = ["own", "sdk", "deep"].map(|key| (key.to_owned(), latest.clone())).into();

    // Act
    let updates: Vec<Option<&str>> = packages.entries().iter().map(|entry| InstalledPackages::update_of(entry, &news, false)).collect();

    // Assert
    assert_eq!(updates, [Some("2.0.0"), None, None]);
}
