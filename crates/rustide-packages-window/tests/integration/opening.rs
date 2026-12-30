//! Behavior tests for opening and closing the NuGet windows.

use rustide_commands::{CommandId, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, SolutionService};

use crate::{
    packages_shell::{LIBRARY, PackagesShell, failure_of},
    shop_host::ShopHost,
};

/// Covers NUGET-001 and NUGET-002: each project has one tab with its name, which comes to the front when it is opened again, and opens on Installed.
#[test]
fn manage_when_a_project_is_named_should_open_one_tab_for_it() {
    // Arrange
    let shell = PackagesShell::with_window(ShopHost::default()).expect("the shell starts");

    // Act
    shell.run("packages.manage", &[("project", LIBRARY)]);
    let second = shell.state("/project");
    let again = shell.run("packages.manage", &[("project", &shell.sample.project_path("Sample.App").to_string_lossy())]);

    // Assert
    assert_eq!(shell.titles(), ["NuGet: Sample.Library", "NuGet: Sample.App"]);
    assert_eq!((second, again), ("Sample.Library".into(), CommandOutcome::Completed));
    assert_eq!((shell.state("/project"), shell.state("/page")), ("Sample.App".into(), "installed".into()));
}

/// Covers NUGET-001: what is no project of the solution has no window, and the reason is told.
#[test]
fn manage_when_the_project_is_not_clear_should_say_why() {
    // Arrange
    let shell = PackagesShell::new(ShopHost::default()).expect("the shell starts");
    let cases = [(None, "several projects"), (Some("Elsewhere/Elsewhere.csproj"), "no project with this file")];

    for (project, expected) in cases {
        let arguments: Vec<_> = project.map(|path| ("project", path)).into_iter().collect();

        // Act
        let outcome = shell.run("packages.manage", &arguments);

        // Assert
        assert!(failure_of(outcome).contains(expected), "{project:?}");
        assert_eq!(shell.titles(), Vec::<String>::new());
    }
}

/// Covers SECTX-058: a project that the user has unloaded has no window, and the reason is told.
#[test]
fn manage_when_the_project_is_unloaded_should_say_so() {
    // Arrange
    let shell = PackagesShell::new(ShopHost::default()).expect("the shell starts");
    let project = shell.sample.project_path("Sample.Library");
    shell.context.update(|app| shell.solution.update(app, |service, context| service.unload_projects(&[project], context)));

    // Act
    let outcome = shell.run("packages.manage", &[("project", LIBRARY)]);

    // Assert
    assert!(failure_of(outcome).contains("is unloaded"));
    assert_eq!(shell.titles(), Vec::<String>::new());
}

/// Covers NUGET-070: the tabs close with the solution, and the commands have nothing to act on.
#[test]
fn close_when_a_window_is_open_should_close_its_tab() {
    // Arrange
    let shell = PackagesShell::with_window(ShopHost::default()).expect("the shell starts");

    // Act
    shell.context.update(|app| shell.solution.update(app, SolutionService::close));
    shell.context.run_until_parked();

    // Assert
    assert_eq!(shell.titles(), Vec::<String>::new());
    assert!(shell.state("").is_null());
    assert!(failure_of(shell.run("packages.refresh", &[])).contains("No NuGet window is open"));
}

/// Covers NUGET-034 and NUGET-071: what changes packages is implemented, and the preview can be switched on also without a window.
#[test]
fn changes_when_the_feature_is_registered_should_be_implemented() {
    // Arrange
    let shell = PackagesShell::new(ShopHost::default()).expect("the shell starts");
    let changes = ["packages.install", "packages.update", "packages.uninstall", "packages.update-checked", "packages.cancel-change", "packages.toggle-preview"];

    // Act
    let outcome = shell.run("packages.toggle-preview", &[]);

    // Assert
    let is_implemented = |id| shell.context.read(|app| CommandDispatcher::is_implemented(app, CommandId::new(id)));
    assert_eq!(outcome, CommandOutcome::Completed);
    assert!(changes.into_iter().all(is_implemented));
}
