//! Unit tests for [`preview_question`].

use std::{collections::BTreeSet, path::PathBuf};

use rustide_commands::ReadingNeeds;

use super::*;
use crate::{
    central_versions::{CentralFollower, CentralVersions},
    packages_permission::ASK_PACKAGE_SOURCES,
};

/// Returns the plan of a change in the project Shop, whose central file Bakery and Attic follow too. Only Bakery references Alpha in the central version.
fn plan() -> PlannedChange {
    let follower = |name: &str, packages: &[&str]| CentralFollower {
        project: PathBuf::from(format!("{name}.csproj")),
        packages: packages.iter().map(|package| (*package).to_owned()).collect::<BTreeSet<_>>(),
    };
    let followers = vec![follower("Bakery", &["alpha"]), follower("Attic", &[])];
    PlannedChange {
        project: PathBuf::from("Shop.csproj"),
        project_name: "Shop".to_owned(),
        restore_folder: "notes".to_owned(),
        central: Some(CentralVersions { file: PathBuf::from("Directory.Packages.props"), is_concerned: true, followers: followers.into() }),
        changes: Vec::new(),
        origin: CommandOrigin::User,
    }
}

/// Returns the question about the plan alone, with `effects` and `notes`.
fn question_about(effects: &[PackageEffect], notes: &[PackageFileNote]) -> Question {
    preview_question(CommandOrigin::User, [(&plan(), effects, notes)])
}

/// Returns the effect on the package `name`.
fn effect(name: &str, before: Option<&str>, after: Option<&str>) -> PackageEffect {
    PackageEffect { name: name.to_owned(), version_before: before.map(str::to_owned), version_after: after.map(str::to_owned), frameworks: Vec::new() }
}

/// Returns `item` as one that an agent reads only when it may know what a person has found, and may use the files of the change.
fn guarded(item: QuestionItem) -> QuestionItem {
    let files = ["Shop.csproj", "Directory.Packages.props"].map(PathBuf::from);
    item.guarded(ReadingNeeds::of_files(files).and(Some(&ASK_PACKAGE_SOURCES)), "A line of the preview")
}

/// Returns the line `text`.
fn line(text: &str) -> QuestionItem {
    guarded(QuestionItem::new(text.to_owned()))
}

/// Returns the heading `text`.
fn heading(text: &str) -> QuestionItem {
    guarded(QuestionItem::new(text.to_owned()).bold())
}

/// Covers NUGET-034: below the large name of the project each kind of change has a heading, and the packages stand in the order of their names.
#[test]
fn preview_question_when_packages_change_should_list_them_below_their_headings() {
    // Arrange
    let effects = [
        effect("beta", Some("2.0.0"), Some("2.1.0")),
        effect("Zeta", None, Some("1.0.0")),
        effect("Old", Some("3.0.0"), None),
        effect("Alpha", Some("1.0.0"), Some("1.1.0")),
    ];

    // Act
    let question = question_about(&effects, &[]);

    // Assert
    let expected = [
        guarded(QuestionItem::new("Shop").large()),
        heading("Updates:"),
        line("Alpha.1.0.0 -> Alpha.1.1.0"),
        line("beta.2.0.0 -> beta.2.1.0"),
        heading("Installing:"),
        line("Zeta.1.0.0"),
        heading("Uninstalling:"),
        line("Old.3.0.0"),
    ];
    assert_eq!(question.items, expected);
}

/// Covers NUGET-034 and NUGET-057: a central version is listed with every project that it reaches, and not with one that overrides it.
#[test]
fn preview_question_when_a_central_version_changes_should_name_every_project_it_reaches() {
    // Arrange
    let note = PackageFileNote::CentralVersionChanged { package: "Alpha".to_owned(), former: Some("1.0.0".to_owned()), version: "1.1.0".to_owned() };

    // Act
    let question = question_about(&[], &[note]);

    // Assert
    let title = heading("Alpha.1.0.0 -> Alpha.1.1.0 in Directory.Packages.props, for these projects:");
    assert_eq!(question.items[1..], [title, line("Bakery"), line("Shop")]);
}

/// Covers NUGET-034: a central version that stays and a range that goes are said, each below a heading of its own.
#[test]
fn preview_question_when_a_version_stays_or_a_range_goes_should_say_so() {
    // Arrange
    let kept = PackageFileNote::CentralVersionKept { package: "Tea".to_owned(), version: "0.9.0".to_owned(), chosen: "1.0.0".to_owned() };
    let replaced = PackageFileNote::RangeReplaced { package: "Alpha".to_owned(), range: "[1.0,2.0)".to_owned(), version: "1.1.0".to_owned() };

    // Act
    let question = question_about(&[], &[kept, replaced]);

    // Assert
    let expected = [
        heading("Versions that stay as they are in Directory.Packages.props:"),
        line("Tea.0.9.0, not the chosen 1.0.0"),
        heading("Version ranges replaced by one version:"),
        line("Alpha: [1.0,2.0) -> 1.1.0"),
    ];
    assert_eq!(question.items[1..], expected);
}

/// Covers NUGET-034: a change without any effect on versions does not show an empty list.
#[test]
fn preview_question_when_no_version_changes_should_say_so() {
    // Act
    let question = question_about(&[], &[]);

    // Assert
    assert_eq!(question.items.len(), 2);
}

/// Covers NUGET-098: each project has its large name, with what changes there below it.
#[test]
fn preview_question_when_several_projects_change_should_list_each_below_its_name() {
    // Arrange
    let effects = [effect("Alpha", Some("1.0.0"), Some("1.1.0"))];
    let bakery = PlannedChange { project_name: "Bakery".to_owned(), ..plan() };

    // Act
    let question = preview_question(CommandOrigin::User, [(&bakery, &effects[..], &[][..]), (&plan(), &effects[..], &[][..])]);

    // Assert
    let of_project = |name: &str| [guarded(QuestionItem::new(name.to_owned()).large()), heading("Updates:"), line("Alpha.1.0.0 -> Alpha.1.1.0")];
    assert_eq!(question.items, [of_project("Bakery"), of_project("Shop")].concat());
}

/// Covers NUGET-034 and NUGET-043: Apply is the default and needs what a change needs, and Cancel is the way out.
#[test]
fn preview_changes_should_apply_by_default_and_cancel_as_the_way_out() {
    // Act
    let (apply, cancel) = (&PREVIEW_CHANGES.answers[0], &PREVIEW_CHANGES.answers[1]);

    // Assert
    assert_eq!((apply.is_default, apply.is_way_out, apply.permissions.len()), (true, false, CHANGE_NEEDS.len()));
    assert_eq!((cancel.is_default, cancel.is_way_out, cancel.permissions.len()), (false, true, 0));
}
