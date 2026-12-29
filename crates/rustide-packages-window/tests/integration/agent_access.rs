//! Behavior tests for what agents do and read in the ordinary cases. What they must not get at is tested by a session of its own (AGENTS.md rule 48).

use rustide_commands::{CommandOrigin, CommandOutcome};
use serde_json::Value;

use crate::{
    packages_shell::{APP, ASK_PACKAGE_SOURCES, PackagesShell, failure_of},
    shop_host::ShopHost,
};

/// The agent of the tests.
const AGENT: CommandOrigin = CommandOrigin::Agent(None);

/// Covers NUGET-043 and NUGET-072: an agent without the permission opens a window and reads the installed packages, and no source is asked for it. When a
/// person goes on, the sources are asked.
#[test]
fn manage_when_an_agent_has_no_permission_should_ask_no_source() {
    // Arrange
    let shell = PackagesShell::new(ShopHost::default()).expect("the shell starts");
    shell.allow_agents(&[]);

    // Act
    let outcome = shell.run_for(AGENT, "packages.manage", &[("project", APP)]);
    shell.settle();
    shell.run_for(AGENT, "packages.select-package", &[("package", "Alpha")]);
    shell.settle();

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    let installed = shell.state_for(AGENT, "packages.installed");
    assert_eq!((&installed["packageCount"], &installed["packages"][0]["updateVersion"]), (&3.into(), &Value::Null));
    assert_eq!(shell.state_for(AGENT, "packages.window")["selected"]["details"]["description"], "All about Alpha");
    assert_eq!(shell.asked_source_count(), 0);
    shell.run("packages.toggle-options", &[]);
    shell.settle();
    assert_eq!(shell.state("/updateCount"), 1);
}

/// Covers NUGET-043 and NUGET-071: without the permission the commands that ask a source are refused, and the refusal names it.
#[test]
fn commands_when_an_agent_has_no_permission_should_be_refused_when_they_ask_a_source() {
    // Arrange
    let shell = PackagesShell::with_window(ShopHost::default()).expect("the shell starts");
    shell.allow_agents(&[]);
    let refused: [(&'static str, &[(&str, &str)]); 8] = [
        ("packages.show-page", &[("page", "browse")]),
        ("packages.search", &[("text", "tea")]),
        ("packages.include-prerelease", &[]),
        ("packages.choose-source", &[]),
        ("packages.refresh", &[]),
        ("packages.load-more", &[]),
        ("packages.choose-version", &[("version", "1.1.0")]),
        ("packages.check-all-updates", &[]),
    ];

    for (id, arguments) in refused {
        // Act
        let outcome = shell.run_for(AGENT, id, arguments);

        // Assert
        assert!(failure_of(outcome).contains(ASK_PACKAGE_SOURCES), "{id}");
    }
    assert_eq!(shell.run_for(AGENT, "packages.show-page", &[("page", "updates")]), CommandOutcome::Completed);
}

/// Covers NUGET-043 and NUGET-072: what a person has searched for and found is kept from an agent without the permission, and told to one with it.
#[test]
fn states_when_a_person_has_searched_should_tell_only_an_agent_with_the_permission() {
    // Arrange
    let shell = PackagesShell::with_window(ShopHost::default()).expect("the shell starts");
    shell.run("packages.search", &[("text", "secret")]);
    shell.run("packages.show-page", &[("page", "browse")]);
    shell.settle();
    shell.run("packages.select-package", &[("package", "River.secret")]);
    shell.settle();
    let states = ["packages.window", "packages.rows", "packages.installed", "packages.versions", "packages.text"];
    let told = |observed: &PackagesShell| states.map(|id| observed.state_for(AGENT, id).to_string()).concat();

    // Act
    shell.allow_agents(&[]);
    let without = told(&shell);
    shell.allow_agents(&[ASK_PACKAGE_SOURCES]);
    let with = told(&shell);

    // Assert
    assert!(!without.contains("secret") && without.contains(ASK_PACKAGE_SOURCES), "{without}");
    assert!(with.contains("River.secret"), "{with}");
}

/// Covers NUGET-041 and NUGET-043: an agent with the permission searches as a person does.
#[test]
fn search_when_an_agent_has_the_permission_should_find_packages() {
    // Arrange
    let shell = PackagesShell::new(ShopHost::default()).expect("the shell starts");
    shell.allow_agents(&[ASK_PACKAGE_SOURCES]);
    shell.run_for(AGENT, "packages.manage", &[("project", APP)]);
    shell.settle();

    // Act
    shell.run_for(AGENT, "packages.search", &[("text", "tea")]);
    shell.run_for(AGENT, "packages.show-page", &[("page", "browse")]);
    shell.settle();

    // Assert
    let rows = shell.state_for(AGENT, "packages.rows");
    assert_eq!((&rows["rowCount"], &rows["rows"][0]["name"]), (&3.into(), &"River.tea".into()));
}
