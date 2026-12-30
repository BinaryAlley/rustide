//! Hostile-input tests for container projects in the NuGet windows (specs/solution-explorer/tree.md, SETREE-047): one that has packages, and agents that name
//! it in every way.

use rustide_commands::{CommandOrigin, CommandOutcome};
use rustide_host_protocol::{PackageReference, RestoreFiles};
use rustide_user_interface::{CHANGE_CLOSED_FILES, OPEN_SOLUTIONS, RUN_PROGRAMS};
use rustide_workspace::fixtures::SampleSolutionLoad;

use crate::{
    packages_shell::{APP, PackagesShell},
    shop_host::ShopHost,
};

/// The container project.
const CONTAINER: &str = SampleSolutionLoad::CONTAINER_PROJECT;

/// Every state that could tell something of the project.
const STATES: [&str; 6] = ["packages.window", "packages.rows", "packages.installed", "packages.versions", "packages.projects", "packages.text"];

/// Returns the shell with a solution whose container project has a package and was restored, as a file makes it that MSBuild includes in every project of a
/// folder, and agents that may do everything which a change of packages needs. Sample.App was restored too, so a host is asked about each project that has a
/// window.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn shell_with_packages_in_the_container_project() -> Result<PackagesShell, String> {
    let sample = SampleSolutionLoad::with_container_project();
    let shell = PackagesShell::with_load(ShopHost::default(), sample.load(), || {
        sample.finish_everything();
        sample.evaluate_restored_project("Sample.App", "C:/notes");
        sample.evaluate_changed_project(CONTAINER, &["compose.yml"], |project| {
            project.package_references = vec![PackageReference { name: "Alpha".to_owned(), version: Some("0.0.1".to_owned()) }];
            project.restore = Some(RestoreFiles { folder: format!("C:/notes/{CONTAINER}"), inputs: Vec::new(), central_versions_file: None });
        });
    })?;
    shell.allow_agents(&[CHANGE_CLOSED_FILES.name, OPEN_SOLUTIONS.name, RUN_PROGRAMS.name]);
    Ok(shell)
}

/// Covers SETREE-047: whoever asks and however the project is named, it has no window, and no host is asked about it.
#[test]
fn manage_when_a_container_project_with_packages_is_named_should_open_nothing() {
    // Arrange
    let shell = shell_with_packages_in_the_container_project().expect("the shell starts");
    let path = SampleSolutionLoad::with_container_project().project_path(CONTAINER).to_string_lossy().into_owned();
    let names = [path.clone(), path.replace(".dcproj", ".DCPROJ"), format!("{CONTAINER}/{CONTAINER}.dcproj"), CONTAINER.to_owned()];

    for origin in [CommandOrigin::User, CommandOrigin::Agent(None)] {
        for name in &names {
            // Act
            let outcome = shell.run_for(origin, "packages.manage", &[("project", name)]);
            shell.settle();

            // Assert
            assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{origin:?}, project: {name}, {outcome:?}");
            assert_eq!(shell.titles(), Vec::<String>::new(), "{origin:?}, project: {name}");
        }
    }
    // Without a window no host has to run, and what one was asked is seen only when it runs: another project makes it run, and then all of it is there.
    assert_eq!(shell.run("packages.manage", &[("project", APP)]), CommandOutcome::Completed);
    shell.settle();
    assert_ne!(shell.asked(|_| Some(())).len(), 0, "a host is asked about the other project");
    assert_eq!(shell.asked(|message| format!("{message:?}").contains(CONTAINER).then(|| message.clone())).len(), 0);
}

/// Covers SETREE-047: the window of the solution leaves the project and its package out, for a person and for an agent, and asks no host about it.
#[test]
fn manage_solution_when_a_container_project_has_packages_should_leave_it_out() {
    // Arrange
    let shell = shell_with_packages_in_the_container_project().expect("the shell starts");

    // Act
    let outcome = shell.run("packages.manage-solution", &[]);
    shell.settle();

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    for origin in [CommandOrigin::User, CommandOrigin::Agent(None)] {
        for state in STATES {
            let told = shell.state_for(origin, state).to_string();
            assert!(!told.contains(CONTAINER) && !told.contains("0.0.1"), "{origin:?}, {state}: {told}");
        }
    }
    assert_ne!(shell.asked(|_| Some(())).len(), 0, "a host is asked about the other projects");
    assert_eq!(shell.asked(|message| format!("{message:?}").contains(CONTAINER).then(|| message.clone())).len(), 0);
}
