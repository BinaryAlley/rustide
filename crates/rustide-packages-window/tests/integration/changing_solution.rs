//! Behavior tests for changing packages in several projects at once (NUGET-097, NUGET-098, NUGET-101).

use std::fs;

use rustide_commands::{CommandOrigin, CommandOutcome};
use rustide_host_protocol::MessageToHost;
use rustide_user_interface::PackageRestoreEnd;

use crate::{
    changing_shell::{ChangingShell, PROJECT_TEXT},
    packages_shell::failure_of,
    shop_host::ShopHost,
};

/// Returns the text of the project file of Sample.Standard before.
fn standard_text() -> String {
    PROJECT_TEXT.replace("1.0.0", "0.9.0")
}

/// Returns the shell with Alpha selected on Consolidate: Sample.Library has 1.0.0, Sample.Standard 0.9.0 and Sample.Listing none.
fn consolidating() -> Result<ChangingShell, String> {
    let alpha_versions = vec![("Sample.Library", Some("1.0.0")), ("Sample.Standard", Some("0.9.0")), ("Sample.Listing", None)];
    let changing = ChangingShell::new(ShopHost { alpha_versions, ..ShopHost::default() })?;
    fs::write(changing.folder.project_path("Sample.Standard"), standard_text()).map_err(|error| error.to_string())?;
    changing.shell.run("packages.manage-solution", &[]);
    changing.shell.settle();
    changing.shell.run("packages.show-page", &[("page", "consolidate")]);
    changing.shell.run("packages.select-package", &[("package", "Alpha")]);
    changing.shell.settle();
    Ok(changing)
}

/// Returns what the files of Sample.Library and Sample.Standard hold now.
fn texts(changing: &ChangingShell) -> [String; 2] {
    [changing.project_text(), fs::read_to_string(changing.folder.project_path("Sample.Standard")).unwrap_or_default()]
}

/// Covers NUGET-097 and NUGET-098: every checked project gets the chosen version, and there is one restore for all.
#[test]
fn install_when_several_projects_are_checked_should_bring_the_version_to_each() {
    // Arrange
    let changing = consolidating().expect("the shell starts");
    changing.shell.run("packages.choose-version", &[("version", "1.2.0")]);
    changing.shell.settle();
    changing.restore_as([PackageRestoreEnd::Succeeded]);

    // Act
    let outcome = changing.shell.run("packages.install", &[]);
    let (result, message) = changing.wait_for_end();

    // Assert
    assert_eq!((outcome, result.as_str()), (CommandOutcome::Completed, "succeeded"), "{message}");
    let expected = PROJECT_TEXT.replace("1.0.0", "1.2.0");
    assert_eq!(texts(&changing), [expected.clone(), expected]);
    assert_eq!(changing.tried_out().len(), 2, "it is tried out for each project");
    assert_eq!(*changing.turns.restored_for.borrow(), [CommandOrigin::User]);
}

/// Covers NUGET-097: a project with the chosen version already is left as it is, and does not count as changed.
#[test]
fn install_when_a_project_has_the_version_should_change_only_the_others() {
    // Arrange
    let changing = consolidating().expect("the shell starts");
    changing.restore_as([PackageRestoreEnd::Succeeded]);

    // Act
    changing.shell.run("packages.install", &[]);
    let (result, message) = changing.wait_for_end();

    // Assert
    assert_eq!(result, "succeeded", "{message}");
    assert_eq!(texts(&changing), [PROJECT_TEXT.to_owned(), PROJECT_TEXT.to_owned()]);
    assert_eq!(changing.tried_out().len(), 1);
}

/// Covers NUGET-097: Uninstall takes the package out of each checked project that names it.
#[test]
fn uninstall_when_several_projects_are_checked_should_take_it_out_of_each() {
    // Arrange
    let changing = consolidating().expect("the shell starts");
    changing.shell.run("packages.check-all-projects", &[]);
    changing.restore_as([PackageRestoreEnd::Succeeded]);

    // Act
    changing.shell.run("packages.uninstall", &[]);
    let (result, message) = changing.wait_for_end();

    // Assert
    assert_eq!(result, "succeeded", "{message}");
    assert!(texts(&changing).iter().all(|text| !text.contains("Alpha")), "{:?}", texts(&changing));
}

/// Covers NUGET-098: when the restore fails, each file gets its former text back.
#[test]
fn install_when_the_restore_fails_should_take_every_file_back() {
    // Arrange
    let changing = consolidating().expect("the shell starts");
    changing.shell.run("packages.choose-version", &[("version", "1.2.0")]);
    changing.shell.settle();
    changing.restore_as([PackageRestoreEnd::Failed { reasons: vec!["The river is dry.".to_owned()] }, PackageRestoreEnd::Succeeded]);

    // Act
    changing.shell.run("packages.install", &[]);
    let (result, message) = changing.wait_for_end();

    // Assert
    assert_eq!(result, "failed", "{message}");
    assert_eq!(texts(&changing), [PROJECT_TEXT.to_owned(), standard_text()]);
}

/// Covers NUGET-098: a file with unsaved changes in one project keeps all of them from being changed.
#[test]
fn install_when_one_project_file_is_unsaved_should_begin_nothing() {
    // Arrange
    let changing = consolidating().expect("the shell starts");
    changing.open_unsaved(changing.folder.project_path("Sample.Standard"));

    // Act
    let outcome = changing.shell.run("packages.install", &[]);

    // Assert
    assert!(!failure_of(outcome).is_empty());
    assert_eq!((texts(&changing), changing.tried_out().len()), ([PROJECT_TEXT.to_owned(), standard_text()], 0));
}

/// Covers NUGET-097 and NUGET-101: without a checked project, and for another package than the selected one, nothing begins.
#[test]
fn change_when_nothing_is_checked_or_another_package_is_named_should_begin_nothing() {
    // Arrange
    let changing = consolidating().expect("the shell starts");

    // Act
    let other = changing.shell.run("packages.uninstall", &[("package", "Gamma")]);
    changing.shell.run("packages.check-all-projects", &[]);
    changing.shell.run("packages.check-all-projects", &[]);
    let unchecked = changing.shell.run("packages.install", &[]);

    // Assert
    assert!(failure_of(other).contains("Alpha"), "the selected package is named");
    assert!(!failure_of(unchecked).is_empty());
    let asked = changing.shell.asked(|message| matches!(message, MessageToHost::PreparePackageChangeRequest(_)).then_some(()));
    assert_eq!((asked.len(), texts(&changing)), (0, [PROJECT_TEXT.to_owned(), standard_text()]));
}

/// Covers NUGET-094: Update Checked updates the package in each project that lags behind.
#[test]
fn update_checked_when_several_projects_lag_behind_should_update_each() {
    // Arrange
    let changing = consolidating().expect("the shell starts");
    changing.shell.run("packages.check-all-updates", &[]);
    changing.restore_as([PackageRestoreEnd::Succeeded]);

    // Act
    changing.shell.run("packages.update-checked", &[]);
    let (result, message) = changing.wait_for_end();

    // Assert
    assert_eq!(result, "succeeded", "{message}");
    let expected = PROJECT_TEXT.replace("1.0.0", "1.2.0");
    assert_eq!(texts(&changing), [expected.clone(), expected]);
}
