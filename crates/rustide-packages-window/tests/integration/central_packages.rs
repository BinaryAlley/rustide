//! Behavior tests for changing packages whose versions stand in a central file, and packages that a range of versions names (NUGET-022, NUGET-057, NUGET-090).

use std::fs;

use rustide_commands::{CommandOrigin, CommandOutcome};
use rustide_host_protocol::MessageToHost;
use rustide_user_interface::PackageRestoreEnd;
use serde_json::json;
use tempfile::tempdir;

use crate::{
    changing_shell::{ChangingShell, PROJECT_TEXT, ProjectFiles},
    packages_shell::{ASK_PACKAGE_SOURCES, failure_of},
    shop_host::ShopHost,
};

/// The agent of the tests.
const AGENT: CommandOrigin = CommandOrigin::Agent(None);

/// The permissions that a change needs.
const CHANGES: [&str; 2] = ["Run Programs", ASK_PACKAGE_SOURCES];

/// A project file that references Alpha in the central version.
const CENTRAL_PROJECT: &str = "<Project Sdk=\"Microsoft.NET.Sdk\">\n  <ItemGroup>\n    <PackageReference Include=\"Alpha\" />\n  </ItemGroup>\n</Project>\n";

/// A central file with the version of Alpha.
const CENTRAL_TEXT: &str = "<Project>\n  <ItemGroup>\n    <PackageVersion Include=\"Alpha\" Version=\"1.0.0\" />\n  </ItemGroup>\n</Project>\n";

/// Returns the files of a project whose versions are in the central file.
fn central() -> ProjectFiles {
    ProjectFiles { project_text: CENTRAL_PROJECT.to_owned(), alpha_version: None, central_text: Some(CENTRAL_TEXT.to_owned()), outer_folder: None }
}

/// Returns the files of a project that names `range` for Alpha.
fn ranged(range: &str) -> ProjectFiles {
    let project_text = PROJECT_TEXT.replace("Version=\"1.0.0\"", &format!("Version=\"{range}\""));
    ProjectFiles { project_text, alpha_version: Some(range.to_owned()), ..ProjectFiles::default() }
}

/// Returns the shell with `files` and with Alpha selected.
///
/// # Panics
///
/// Panics when the shell cannot be started, which makes the test fail.
#[expect(clippy::expect_used, reason = "a shell that does not start must fail the test that needs it")]
fn selected(files: &ProjectFiles) -> ChangingShell {
    let changing = ChangingShell::with_files(ShopHost::default(), files).expect("the shell starts");
    changing.shell.run("packages.select-package", &[("package", "Alpha")]);
    changing.shell.settle();
    changing
}

/// Returns a restore that has failed.
fn failed() -> PackageRestoreEnd {
    PackageRestoreEnd::Failed { reasons: vec!["NU1605: a downgrade".to_owned()] }
}

/// Covers NUGET-057 and NUGET-069: an update changes only the central file, and the host is told which other projects follow it.
#[test]
fn update_when_the_version_is_central_should_change_only_the_central_file() {
    // Arrange
    let changing = selected(&central());
    changing.restore_as([PackageRestoreEnd::Succeeded]);

    // Act
    changing.shell.run("packages.update", &[("package", "Alpha"), ("version", "1.1.0")]);
    let (result, message) = changing.wait_for_end();

    // Assert
    assert_eq!(result, "succeeded", "{message}");
    assert_eq!(changing.central_text(), CENTRAL_TEXT.replace("1.0.0", "1.1.0"));
    assert_eq!(changing.project_text(), CENTRAL_PROJECT);
    let others = changing
        .shell
        .asked(|message| if let MessageToHost::PreparePackageChangeRequest(request) = message { Some(request.central_project_paths.clone()) } else { None });
    let expected = ["Sample.Listing", "Sample.Standard"].map(|project| changing.folder.project_path(project).to_string_lossy().into_owned());
    assert_eq!(others, [expected.to_vec()]);
}

/// Covers NUGET-057: installing adds the version to the central file and a reference without a version to the project.
#[test]
fn install_when_the_versions_are_central_should_change_both_files() {
    // Arrange
    let changing = selected(&central());
    changing.find_tea();
    changing.restore_as([PackageRestoreEnd::Succeeded]);

    // Act
    changing.shell.run("packages.install", &[]);
    let (result, message) = changing.wait_for_end();

    // Assert
    assert_eq!(result, "succeeded", "{message}");
    let added = |text: &str, line: &str, new: &str| text.replace(line, &format!("{line}\n    {new}"));
    let version = "<PackageVersion Include=\"Alpha\" Version=\"1.0.0\" />";
    assert_eq!(changing.central_text(), added(CENTRAL_TEXT, version, "<PackageVersion Include=\"River.tea\" Version=\"1.0.0\" />"));
    let reference = "<PackageReference Include=\"Alpha\" />";
    assert_eq!(changing.project_text(), added(CENTRAL_PROJECT, reference, "<PackageReference Include=\"River.tea\" />"));
}

/// Covers NUGET-057: a version that the central file has already stays, and the message says which one counts.
#[test]
fn install_when_the_central_file_names_the_package_should_keep_its_version() {
    // Arrange
    let text = CENTRAL_TEXT.replace("Alpha", "River.tea").replace("1.0.0", "0.9.0");
    let changing = selected(&ProjectFiles { central_text: Some(text.clone()), ..central() });
    changing.find_tea();
    changing.restore_as([PackageRestoreEnd::Succeeded]);

    // Act
    changing.shell.run("packages.install", &[]);
    let (result, message) = changing.wait_for_end();

    // Assert
    assert_eq!(result, "succeeded", "{message}");
    assert_eq!(changing.central_text(), text);
    assert!(changing.project_text().contains("<PackageReference Include=\"River.tea\" />"), "{}", changing.project_text());
    assert!(message.contains("River.tea 0.9.0 was installed") && message.contains("not 1.0.0"), "{message}");
}

/// Covers NUGET-057: uninstalling leaves the central version where it is.
#[test]
fn uninstall_when_the_version_is_central_should_change_only_the_project_file() {
    // Arrange
    let changing = selected(&central());
    changing.restore_as([PackageRestoreEnd::Succeeded]);

    // Act
    changing.shell.run("packages.uninstall", &[]);
    let (result, message) = changing.wait_for_end();

    // Assert
    assert_eq!(result, "succeeded", "{message}");
    assert_eq!(changing.central_text(), CENTRAL_TEXT);
    assert!(!changing.project_text().contains("Alpha"));
}

/// Covers NUGET-057: a version that the project has for itself is changed there, and nothing central.
#[test]
fn update_when_the_project_overrides_the_central_version_should_change_its_own() {
    // Arrange
    let project_text = CENTRAL_PROJECT.replace("\"Alpha\"", "\"Alpha\" VersionOverride=\"1.0.0\"");
    let changing = selected(&ProjectFiles { project_text: project_text.clone(), alpha_version: Some("1.0.0".to_owned()), ..central() });
    changing.restore_as([PackageRestoreEnd::Succeeded]);

    // Act
    changing.shell.run("packages.update", &[("package", "Alpha"), ("version", "1.1.0")]);
    let (result, message) = changing.wait_for_end();

    // Assert
    assert_eq!(result, "succeeded", "{message}");
    assert_eq!((changing.project_text(), changing.central_text()), (project_text.replace("1.0.0", "1.1.0"), CENTRAL_TEXT.to_owned()));
}

/// Covers NUGET-055 and NUGET-057: when the restore fails, both files get their former texts back.
#[test]
fn install_when_the_restore_fails_should_take_both_files_back() {
    // Arrange
    let changing = selected(&central());
    changing.find_tea();
    changing.restore_as([failed(), PackageRestoreEnd::Succeeded]);

    // Act
    changing.shell.run("packages.install", &[]);
    let (result, message) = changing.wait_for_end();

    // Assert
    assert_eq!(result, "failed");
    assert!(message.contains("Directory.Packages.props has its former text") && message.contains("Sample.Library.csproj has its former text"), "{message}");
    assert_eq!((changing.project_text().as_str(), changing.central_text().as_str()), (CENTRAL_PROJECT, CENTRAL_TEXT));
    assert_eq!(changing.turns.restored_for.borrow().len(), 2);
}

/// Covers NUGET-057: when the project file cannot be written, the central file that was written before it gets its former text back.
#[test]
fn install_when_the_project_file_cannot_be_written_should_take_the_central_file_back() {
    // Arrange
    let changing = selected(&central());
    changing.find_tea();
    let former = fs::metadata(changing.project_path()).expect("the project file is there").permissions();
    let mut protected = former.clone();
    protected.set_readonly(true);
    fs::set_permissions(changing.project_path(), protected).expect("the file can be protected");

    // Act
    changing.shell.run("packages.install", &[]);
    let (result, message) = changing.wait_for_end();

    // Assert
    fs::set_permissions(changing.project_path(), former).expect("the protection can be taken away");
    assert_eq!(result, "failed");
    assert!(message.contains("Sample.Library.csproj"), "{message}");
    assert_eq!((changing.project_text().as_str(), changing.central_text().as_str()), (CENTRAL_PROJECT, CENTRAL_TEXT));
    assert!(changing.turns.restored_for.borrow().is_empty(), "nothing was changed, so nothing is restored");
}

/// Covers NUGET-057 and NUGET-090: a central file with unsaved changes is not written, but uninstalling does not need it.
#[test]
fn change_when_the_central_file_has_unsaved_changes_should_be_refused_only_when_it_is_needed() {
    // Arrange
    let changing = selected(&central());
    changing.open_unsaved(changing.central_path.clone());
    changing.restore_as([PackageRestoreEnd::Succeeded]);

    // Act
    let reason = failure_of(changing.shell.run("packages.update", &[("package", "Alpha"), ("version", "1.1.0")]));
    let uninstalled = changing.shell.run("packages.uninstall", &[("package", "Alpha")]);

    // Assert
    assert!(reason.contains("Directory.Packages.props") && reason.contains("unsaved changes"), "{reason}");
    assert_eq!((uninstalled, changing.wait_for_end().0.as_str()), (CommandOutcome::Completed, "succeeded"));
    assert_eq!(changing.central_text(), CENTRAL_TEXT);
}

/// Covers NUGET-057: a central version that is no simple case changes nothing, and the host is not asked.
#[test]
fn update_when_the_central_version_is_a_property_should_change_nothing() {
    // Arrange
    let text = CENTRAL_TEXT.replace("1.0.0", "$(AlphaVersion)");
    let changing = selected(&ProjectFiles { central_text: Some(text.clone()), ..central() });

    // Act
    changing.shell.run("packages.update", &[("package", "Alpha"), ("version", "1.1.0")]);
    let (result, message) = changing.wait_for_end();

    // Assert
    assert_eq!((result.as_str(), changing.central_text()), ("failed", text));
    assert!(message.contains("Directory.Packages.props"), "{message}");
    assert!(changing.tried_out().is_empty());
}

/// Covers NUGET-057 and AGENTS.md rule 63: a central file outside of the solution's folder is refused to an agent like any file there, whatever it is allowed.
/// It can uninstall, which leaves that file alone, and a person can update.
#[test]
fn change_when_the_central_file_is_outside_should_be_refused_to_an_agent() {
    // Arrange
    let outer = tempdir().expect("a folder can be made");
    let changing = selected(&ProjectFiles { outer_folder: Some(outer.path().to_path_buf()), ..central() });
    changing.shell.allow_agents(&CHANGES);
    let update = [("package", "Alpha"), ("version", "1.1.0")];

    // Act
    let refused = changing.shell.run_for(AGENT, "packages.update", &update);
    let asked_for_agent = changing.tried_out().len();
    let text_after_agent = changing.central_text();
    changing.restore_as([PackageRestoreEnd::Succeeded]);
    changing.shell.run("packages.update", &update);
    let (result, message) = changing.wait_for_end();
    let text_after_person = changing.central_text();
    changing.restore_as([PackageRestoreEnd::Succeeded]);
    let uninstalled = changing.shell.run_for(AGENT, "packages.uninstall", &[("package", "Alpha")]);

    // Assert
    assert!(!failure_of(refused).is_empty());
    assert_eq!((asked_for_agent, text_after_agent.as_str()), (0, CENTRAL_TEXT));
    assert_eq!((result.as_str(), text_after_person), ("succeeded", CENTRAL_TEXT.replace("1.0.0", "1.1.0")), "{message}");
    assert_eq!((uninstalled, changing.wait_for_end().0.as_str()), (CommandOutcome::Completed, "succeeded"));
}

/// Covers NUGET-021 and NUGET-022: a range is shown as the project has it beside the version in use, and there is nothing to update until a version is chosen.
/// Choosing the range goes back to that.
#[test]
fn choose_version_when_the_project_names_a_range_should_go_there_and_back() {
    // Arrange
    let changing = selected(&ranged("[1.0,2.0)"));
    let choice = || {
        ["/selected/installedVersion", "/selected/range", "/selected/isRangeChosen", "/selected/isOtherVersionChosen"].map(|field| changing.shell.state(field))
    };
    let at_first = choice();
    let refused = failure_of(changing.shell.run("packages.update", &[]));

    // Act
    changing.shell.run("packages.choose-version", &[("version", "1.0.0")]);
    let with_version = choice();
    changing.shell.run("packages.choose-version", &[("version", "[1.0,2.0)")]);
    let with_range = choice();

    // Assert
    assert_eq!(at_first, [json!("1.0.0"), json!("[1.0,2.0)"), json!(true), json!(false)]);
    assert!(refused.contains("No version"), "{refused}");
    assert_eq!(with_version, [json!("1.0.0"), json!("[1.0,2.0)"), json!(false), json!(true)]);
    assert_eq!(with_range, at_first);
    assert!(failure_of(changing.shell.run("packages.choose-version", &[("version", "[1.0,3.0)")])).contains("plain version"));
}

/// Covers NUGET-057: an update puts one plain version in place of a range or a floating version, also the version in use.
#[test]
fn update_when_the_project_names_a_range_should_replace_it_by_the_version() {
    for (range, version) in [("[1.0,2.0)", "1.1.0"), ("1.*", "1.0.0")] {
        // Arrange
        let changing = selected(&ranged(range));
        changing.shell.run("packages.choose-version", &[("version", version)]);
        changing.shell.settle();
        changing.restore_as([PackageRestoreEnd::Succeeded]);

        // Act
        changing.shell.run("packages.update", &[]);
        let (result, message) = changing.wait_for_end();

        // Assert
        assert_eq!(result, "succeeded", "{range}: {message}");
        assert_eq!(changing.project_text(), PROJECT_TEXT.replace("1.0.0", version), "{range}");
    }
}
