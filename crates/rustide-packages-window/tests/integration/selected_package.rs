//! Behavior tests for the details of the selected package.

use rustide_commands::CommandOrigin;
use serde_json::{Value, json};

use crate::{
    packages_shell::{PackagesShell, failure_of},
    shop_host::ShopHost,
};

/// Returns the shell with Alpha selected on Installed.
///
/// # Panics
///
/// Panics when the shell cannot be started, which makes the test fail.
#[expect(clippy::expect_used, reason = "a shell that does not start must fail the test that needs it")]
fn selected() -> PackagesShell {
    let shell = PackagesShell::with_window(ShopHost::default()).expect("the shell starts");
    shell.run("packages.select-package", &[("package", "alpha")]);
    shell.settle();
    shell
}

/// Returns the lines of the text in view.
fn text(shell: &PackagesShell) -> Vec<Value> {
    let state = shell.state_for(CommandOrigin::User, "packages.text");
    let lines = state.get("lines").and_then(Value::as_array).cloned().unwrap_or_default();
    lines.iter().map(|line| line.get("text").cloned().unwrap_or_default()).collect()
}

/// Covers NUGET-006, NUGET-021, NUGET-026, NUGET-052 and NUGET-070: nothing is selected at first; an installed package shows its installed version, with the
/// details and the README from this computer.
#[test]
fn select_package_when_it_is_installed_should_show_what_this_computer_knows() {
    // Arrange
    let untouched = PackagesShell::with_window(ShopHost::default()).expect("the shell starts");

    // Act
    let shell = selected();

    // Assert
    assert!(untouched.state("/selected").is_null());
    assert_eq!((shell.state("/selected/installedVersion"), shell.state("/selected/chosenVersion")), ("1.0.0".into(), "1.0.0".into()));
    assert_eq!((shell.state("/selected/isOtherVersionChosen"), shell.state("/selected/source")), (false.into(), Value::Null));
    assert_eq!(shell.state("/selected/details/description"), "All about Alpha");
    assert_eq!(text(&shell), ["# Alpha", "from this computer"]);
}

/// Covers NUGET-022: the versions of all sources stand in one list, the newest first and each once, with the latest ones named.
#[test]
fn versions_when_prereleases_are_included_should_name_both_latest_ones() {
    // Arrange
    let shell = selected();
    let versions = |observed: &PackagesShell| {
        let state = observed.state_for(CommandOrigin::User, "packages.versions");
        state["versions"].as_array().into_iter().flatten().map(|version| version["version"].clone()).collect::<Vec<_>>()
    };
    let releases = versions(&shell);

    // Act
    shell.run("packages.include-prerelease", &[("value", "true")]);
    shell.settle();

    // Assert
    assert_eq!(releases, ["1.2.0", "1.1.0", "1.0.0"]);
    assert_eq!(versions(&shell), ["2.0.0-beta.1", "1.2.0", "1.1.0", "1.0.0"]);
    assert_eq!(shell.state("/selected/latestStableVersion"), "1.2.0");
    assert_eq!(shell.state("/selected/latestPrereleaseVersion"), "2.0.0-beta.1");
}

/// Covers NUGET-022, NUGET-026 and NUGET-070: another version brings its own details, from the source that has it, on the page that was chosen last.
#[test]
fn choose_version_when_another_one_is_named_should_show_its_details() {
    // Arrange
    let shell = selected();

    // Act
    shell.run("packages.choose-version", &[("version", "1.1.0")]);
    shell.settle();

    // Assert
    assert_eq!((shell.state("/selected/source"), shell.state("/selected/isOtherVersionChosen")), ("Lake".into(), true.into()));
    assert_eq!(text(&shell), ["# Alpha", "from Lake"]);
    for version in ["1.*", "[1.0,2.0)", ""] {
        assert!(failure_of(shell.run("packages.choose-version", &[("version", version)])).contains("plain version"), "{version}");
    }
}

/// Covers NUGET-026: the page of the details stays for the next package, and a package without a license of its own has no text there.
#[test]
fn show_details_when_another_package_is_selected_should_stay() {
    // Arrange
    let shell = selected();

    // Act
    shell.run("packages.show-details", &[("page", "license")]);
    shell.run("packages.select-package", &[("package", "Gamma")]);
    shell.settle();

    // Assert
    assert_eq!((shell.state("/detailsPage"), shell.state("/selected/name")), ("license".into(), "Gamma".into()));
    assert_eq!(text(&shell), Vec::<Value>::new());
}

/// Covers NUGET-006 and NUGET-070: only what the page lists can be selected, and another page begins without a selection.
#[test]
fn select_package_when_the_page_does_not_list_it_should_refuse() {
    // Arrange
    let shell = selected();

    // Act
    let outcome = shell.run("packages.select-package", &[("package", "Delta")]);

    // Assert
    assert!(failure_of(outcome).contains("no package with this name"));
    shell.run("packages.show-page", &[("page", "updates")]);
    assert!(shell.state("/selected").is_null());
    shell.run("packages.select-package", &[("package", "Alpha")]);
    assert_eq!(shell.state("/selected/chosenVersion"), json!("1.2.0"));
}
