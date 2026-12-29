//! Behavior tests for the pages Installed and Updates.

use rustide_host_protocol::MessageToHost;
use serde_json::{Value, json};

use crate::{
    packages_shell::{APP, PackagesShell, failure_of},
    shop_host::ShopHost,
};

/// Covers NUGET-012, NUGET-036, NUGET-047, NUGET-050 and NUGET-051: the packages stand in two groups with what all sources know about them, and what the SDK
/// brings has no update.
#[test]
fn installed_when_the_project_was_restored_should_list_both_groups_with_their_marks() {
    // Act
    let shell = PackagesShell::with_window(ShopHost::default()).expect("the shell starts");

    // Assert
    assert_eq!(shell.column("name"), ["Alpha", "Sdk.Tools", "Gamma"]);
    assert_eq!(shell.column("level"), ["top-level", "top-level", "transitive"]);
    assert_eq!(shell.column("updateVersion"), [json!("1.2.0"), Value::Null, Value::Null]);
    assert_eq!(shell.column("obstacle"), [Value::Null, json!("from-sdk"), Value::Null]);
    assert!(shell.column("deprecation").last().is_some_and(|deprecation| deprecation["message"] == "Use Delta"));
    assert_eq!((shell.state("/topLevelCount"), shell.state("/transitiveCount")), (2.into(), 1.into()));
    assert_eq!((shell.state("/updateCount"), shell.state("/hasWarnings"), shell.state("/isRestored")), (1.into(), true.into(), true.into()));
}

/// Covers NUGET-012: a group folds and unfolds.
#[test]
fn toggle_group_when_run_twice_should_hide_and_show_its_packages() {
    // Arrange
    let shell = PackagesShell::with_window(ShopHost::default()).expect("the shell starts");

    // Act
    shell.run("packages.toggle-group", &[("group", "top-level")]);
    let folded = shell.column("name");
    shell.run("packages.toggle-group", &[("group", "top-level")]);

    // Assert
    assert_eq!(folded, ["Gamma"]);
    assert_eq!(shell.column("name"), ["Alpha", "Sdk.Tools", "Gamma"]);
}

/// Covers NUGET-007 and NUGET-070: the search text narrows Installed at once, whatever its capitals, stays on another page, and asks no source there.
#[test]
fn search_when_installed_is_in_view_should_narrow_it_at_once() {
    // Arrange
    let shell = PackagesShell::with_window(ShopHost::default()).expect("the shell starts");

    // Act
    shell.run("packages.search", &[("text", "GAM")]);

    // Assert
    assert_eq!(shell.column("name"), ["Gamma"]);
    shell.run("packages.show-page", &[("page", "updates")]);
    assert_eq!((shell.column("name"), shell.state("/search")), (Vec::new(), "GAM".into()));
    assert_eq!(shell.searches(), []);
}

/// Covers NUGET-014, NUGET-070 and NUGET-005: Updates lists what has an update, with check boxes, and prerelease versions count only when they are wanted.
#[test]
fn updates_when_prereleases_are_included_should_name_the_higher_version() {
    // Arrange
    let shell = PackagesShell::with_window(ShopHost::default()).expect("the shell starts");
    shell.run("packages.show-page", &[("page", "updates")]);
    let before = shell.column("updateVersion");

    // Act
    shell.run("packages.include-prerelease", &[]);
    shell.settle();

    // Assert
    assert_eq!((before, shell.column("updateVersion")), (vec![json!("1.2.0")], vec![json!("2.0.0-beta.1")]));
    shell.run("packages.check-update", &[("package", "alpha")]);
    assert_eq!((shell.column("isChecked"), shell.state("/checkedCount")), (vec![json!(true)], 1.into()));
    shell.run("packages.check-all-updates", &[]);
    assert_eq!(shell.state("/checkedCount"), 0);
    assert!(failure_of(shell.run("packages.check-update", &[("package", "Gamma")])).contains("no update"));
}

/// Covers NUGET-050: a project that was never restored shows the packages that it names, as top-level ones.
#[test]
fn installed_when_the_project_was_never_restored_should_list_what_it_names() {
    // Act
    let shell = PackagesShell::with_window(ShopHost { is_not_restored: true, ..ShopHost::default() }).expect("the shell starts");

    // Assert
    assert_eq!((shell.column("name"), shell.column("level")), (vec![json!("Sample.Package")], vec![json!("top-level")]));
    assert_eq!(shell.state("/isRestored"), false);
}

/// Covers NUGET-037 and NUGET-070: when the project is read again its packages are listed again.
#[test]
fn installed_when_the_project_is_read_again_should_be_listed_again() {
    // Arrange
    let shell = PackagesShell::with_window(ShopHost::default()).expect("the shell starts");
    let listings = |observed: &PackagesShell| observed.asked(|message| matches!(message, MessageToHost::ListInstalledPackagesRequest(_)).then_some(())).len();
    let before = listings(&shell);

    // Act
    shell.sample.evaluate_restored_project("Sample.App", "C:/other-notes");

    // Assert
    shell.wait_until(|observed| listings(observed) > before);
    shell.settle();
    assert_eq!(shell.column("name"), ["Alpha", "Sdk.Tools", "Gamma"]);
}

/// Covers NUGET-038 and NUGET-047: a source that cannot be reached hides neither the packages nor what the others know, and is named.
#[test]
fn installed_when_a_source_cannot_be_reached_should_show_what_the_others_know() {
    // Act
    let shell = PackagesShell::with_window(ShopHost { unreachable_source: Some("River"), ..ShopHost::default() }).expect("the shell starts");

    // Assert
    assert_eq!(shell.column("updateVersion"), [json!("1.1.0"), Value::Null, Value::Null]);
    assert_eq!(shell.state("/sourceTroubles/0/source"), "River");
    assert!(shell.state("/sourceTroubles/0/message").as_str().is_some_and(|message| message.contains("River is dry.")));
}

/// Covers NUGET-049: without an SDK the window says so in place of the list.
#[test]
fn window_when_there_is_no_sdk_should_say_so() {
    // Act
    let shell = PackagesShell::new(ShopHost { has_no_sdk: true, ..ShopHost::default() }).expect("the shell starts");
    shell.run("packages.manage", &[("project", APP)]);

    // Assert
    shell.wait_until(|observed| observed.state("/message").as_str().is_some_and(|message| message.contains("no .NET SDK")));
}
