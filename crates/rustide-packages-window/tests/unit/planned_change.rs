//! Unit tests for [`PlannedChange`].

use super::*;
use crate::central_versions::CentralFollower;

/// Returns the plan of `changes` in the project Shop.
fn plan(changes: Vec<PackageChange>) -> PlannedChange {
    PlannedChange {
        project: PathBuf::from("Shop.csproj"),
        project_name: "Shop".to_owned(),
        restore_folder: "notes".to_owned(),
        central: None,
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

/// Covers NUGET-057: a change looks at the central file only when that is concerned, and a changed version there reaches the projects that take it.
#[test]
fn files_and_changed_projects_when_versions_are_central_should_name_what_is_concerned() {
    for (is_concerned, file_count) in [(true, 2), (false, 1)] {
        // Arrange
        let follower = |name: &str, packages: &[&str]| CentralFollower {
            project: PathBuf::from(name),
            packages: packages.iter().map(|package| (*package).to_owned()).collect(),
        };
        let followers = vec![follower("Bakery.csproj", &["alpha"]), follower("Attic.csproj", &[])];
        let central = CentralVersions { file: PathBuf::from("Directory.Packages.props"), is_concerned, followers: followers.into() };
        let planned = PlannedChange { central: Some(central), ..plan(vec![PackageChange::Update { package: alpha() }]) };
        let note = PackageFileNote::CentralVersionChanged { package: "Alpha".to_owned(), former: None, version: "1.2.0".to_owned() };

        // Act
        let projects = planned.changed_projects(&[note.clone(), note]);

        // Assert
        assert_eq!(planned.files().count(), file_count);
        assert_eq!(projects, [PathBuf::from("Shop.csproj"), PathBuf::from("Bakery.csproj")]);
        assert_eq!(planned.changed_projects(&[]), [PathBuf::from("Shop.csproj")]);
    }
}

/// Covers NUGET-057: what is said at the end names the central version that has stayed.
#[test]
fn with_kept_versions_when_a_central_version_stays_should_name_that_one() {
    // Arrange
    let planned = plan(vec![PackageChange::Install { package: alpha() }]);
    let note = PackageFileNote::CentralVersionKept { package: "Alpha".to_owned(), version: "0.9.0".to_owned(), chosen: "1.2.0".to_owned() };

    // Act
    let text = planned.with_kept_versions(&[note]).success();

    // Assert
    assert!(text.contains("0.9.0") && !text.contains("1.2.0"), "{text}");
}

/// Covers NUGET-057: each case is said in a sentence of its own, with the name of the package.
#[test]
fn refusal_text_when_the_case_is_not_simple_should_say_which_it_is() {
    // Arrange
    let obstacles = [PackageObstacle::FromSdk, PackageObstacle::SomeFrameworks];

    // Act
    let mut texts: Vec<String> = obstacles.map(|obstacle| refusal_text(&PackageChangeRefusal::Obstacle { package_name: "Alpha".to_owned(), obstacle })).into();

    // Assert
    assert!(texts.iter().all(|text| text.contains("Alpha") && text.ends_with('.')), "{texts:?}");
    texts.sort();
    texts.dedup();
    assert_eq!(texts.len(), obstacles.len());
}
