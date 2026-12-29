//! Unit tests for [`PlannedChange`].

use super::*;

/// Returns the plan of `changes` in the project Shop.
fn plan(changes: Vec<PackageChange>) -> PlannedChange {
    PlannedChange {
        project: PathBuf::from("Shop.csproj"),
        project_name: "Shop".to_owned(),
        restore_folder: "notes".to_owned(),
        changes,
        origin: CommandOrigin::User,
    }
}

/// Returns the package Alpha 1.2.0.
fn alpha() -> PackageIdentity {
    PackageIdentity { name: "Alpha".to_owned(), version: "1.2.0".to_owned() }
}

/// Covers NUGET-031: what is said names the package and the project, and tells success from failure.
#[test]
fn texts_when_one_package_changes_should_name_it_and_the_project() {
    let changes = [
        PackageChange::Install { package: alpha() },
        PackageChange::Update { package: alpha() },
        PackageChange::Uninstall { package_name: "Alpha".to_owned() },
    ];
    for change in changes {
        // Arrange
        let planned = plan(vec![change.clone()]);

        // Act
        let texts = [planned.beginning(), planned.success(), planned.failure()];

        // Assert
        assert!(texts.iter().all(|text| text.contains("Alpha") && text.contains("Shop")), "{change:?}: {texts:?}");
        assert!(texts[2].contains("not") && !texts[1].contains("not"), "{change:?}: {texts:?}");
    }
}

/// Covers NUGET-031.
#[test]
fn texts_when_several_packages_change_should_give_their_number() {
    // Arrange
    let planned = plan(vec![PackageChange::Update { package: alpha() }; 3]);

    // Act
    let texts = [planned.beginning(), planned.success(), planned.failure()];

    // Assert
    assert!(texts.iter().all(|text| text.contains('3')), "{texts:?}");
}

/// Covers NUGET-043: only an installation can name what a person has found.
#[test]
fn is_installing_when_only_installed_packages_change_should_be_false() {
    // Act
    let is_installing =
        [PackageChange::Install { package: alpha() }, PackageChange::Update { package: alpha() }].map(|change| plan(vec![change]).is_installing());

    // Assert
    assert_eq!(is_installing, [true, false]);
}

/// Covers NUGET-057: each case is said in a sentence of its own, with the name of the package.
#[test]
fn refusal_text_when_the_case_is_not_simple_should_say_which_it_is() {
    // Arrange
    let obstacles = [PackageObstacle::FromSdk, PackageObstacle::CentralVersions, PackageObstacle::VersionRange, PackageObstacle::SomeFrameworks];

    // Act
    let mut texts: Vec<String> = obstacles.map(|obstacle| refusal_text(&PackageChangeRefusal::Obstacle { package_name: "Alpha".to_owned(), obstacle })).into();

    // Assert
    assert!(texts.iter().all(|text| text.contains("Alpha") && text.ends_with('.')), "{texts:?}");
    texts.sort();
    texts.dedup();
    assert_eq!(texts.len(), obstacles.len());
}
