//! Behavior tests for the NuGet window of the solution: what it shows (NUGET-093 to NUGET-096, NUGET-099, NUGET-101).

use rustide_commands::{CommandId, CommandOrigin, CommandOutcome};
use rustide_host_protocol::MessageToHost;
use rustide_packages_window::PackagesOptions;
use rustide_user_interface::CommandDispatcher;
use rustide_workspace::fixtures::FakeLanguageHost;
use serde_json::{Value, json};

use crate::{
    changing_shell::ChangingShell,
    packages_shell::{PackagesShell, failure_of, plain_shell},
    shop_host::ShopHost,
};

/// Returns a host for which Sample.Library has Alpha in the version `library`, Sample.Standard in 0.9.0, and Sample.Listing not at all.
fn divided_host(library: &'static str) -> ShopHost {
    let alpha_versions = vec![("Sample.Library", Some(library)), ("Sample.Standard", Some("0.9.0")), ("Sample.Listing", None)];
    ShopHost { alpha_versions, ..ShopHost::default() }
}

/// Returns the shell with the window of the solution in front, whose projects are Sample.Library, Sample.Listing and Sample.Standard.
fn opened(answers: ShopHost) -> Result<ChangingShell, String> {
    let changing = ChangingShell::new(answers)?;
    changing.shell.run("packages.manage-solution", &[]);
    changing.shell.settle();
    Ok(changing)
}

/// Returns what `field` is for each project in the table.
fn table(shell: &PackagesShell, field: &str) -> Vec<Value> {
    let state = shell.state_for(CommandOrigin::User, "packages.projects");
    let projects = state.get("projects").and_then(Value::as_array).cloned().unwrap_or_default();
    projects.iter().map(|project| project.get(field).cloned().unwrap_or_default()).collect()
}

/// Covers NUGET-093 and NUGET-101: the solution has one window, beside those of the projects.
#[test]
fn manage_solution_when_run_twice_should_open_one_window() {
    // Arrange
    let changing = opened(ShopHost::default()).expect("the shell starts");

    // Act
    let outcome = changing.shell.run("packages.manage-solution", &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    let solution_titles = changing.shell.titles().into_iter().filter(|title| title == "NuGet - Solution").count();
    assert_eq!((changing.shell.titles().len(), solution_titles), (2, 1));
    assert_eq!((changing.shell.state("/isSolution"), changing.shell.state("/project")), (json!(true), Value::Null));
}

/// Covers NUGET-093: without a solution there is nothing to open, and the command says so and is dimmed.
#[test]
fn manage_solution_when_no_solution_is_open_should_be_disabled() {
    // Arrange
    let options = PackagesOptions::with_connection(FakeLanguageHost::default().connector());

    // Act
    let (context, _solution, _documents) = plain_shell(&options).expect("the shell starts");

    // Assert
    assert!(!context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new("packages.manage-solution"))));
}

/// Covers NUGET-094: a package stands there once, in the highest version, and has an update as long as one project lags behind.
#[test]
fn lists_when_projects_have_different_versions_should_have_each_package_once() {
    // Arrange
    let changing = opened(divided_host("1.2.0")).expect("the shell starts");

    // Act
    let installed = (changing.shell.column("name"), changing.shell.column("version"));
    changing.shell.run("packages.show-page", &[("page", "updates")]);
    changing.shell.run("packages.select-package", &[("package", "Alpha")]);
    changing.shell.settle();

    // Assert
    assert_eq!(installed, (vec![json!("Alpha"), json!("Sdk.Tools"), json!("Gamma")], vec![json!("1.2.0"), json!("5.0.0"), json!("3.0.0")]));
    assert_eq!((changing.shell.column("name"), changing.shell.column("updateVersion")), (vec![json!("Alpha")], vec![json!("1.2.0")]));
    assert_eq!(table(&changing.shell, "isChecked"), [json!(false), json!(false), json!(true)], "only the project that lags behind is checked");
}

/// Covers NUGET-095, NUGET-096 and NUGET-101: Consolidate has the packages with several versions, and all projects that name the selected one are checked.
#[test]
fn consolidate_when_projects_have_different_versions_should_list_the_package() {
    // Arrange
    let changing = opened(divided_host("1.0.0")).expect("the shell starts");

    // Act
    let shown = changing.shell.run("packages.show-page", &[("page", "consolidate")]);
    let selected = changing.shell.run("packages.select-package", &[("package", "Alpha")]);
    changing.shell.settle();

    // Assert
    assert_eq!((shown, selected), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert_eq!((changing.shell.column("name"), changing.shell.state("/consolidateCount")), (vec![json!("Alpha")], json!(1)));
    assert_eq!(changing.shell.state("/selected/chosenVersion"), "1.0.0");
    assert_eq!(table(&changing.shell, "name"), ["Sample.Library", "Sample.Listing", "Sample.Standard"]);
    assert_eq!(table(&changing.shell, "isChecked"), [true, false, true]);
    assert_eq!(table(&changing.shell, "installed"), [json!("1.0.0"), Value::Null, json!("0.9.0")]);
    assert_eq!(table(&changing.shell, "level"), [json!("top-level"), Value::Null, json!("top-level")]);
}

/// Covers NUGET-095: without different versions the page is empty, and a package of the other pages cannot be selected on it.
#[test]
fn consolidate_when_all_versions_are_the_same_should_be_empty() {
    // Arrange
    let changing = opened(ShopHost::default()).expect("the shell starts");
    changing.shell.run("packages.show-page", &[("page", "consolidate")]);

    // Act
    let outcome = changing.shell.run("packages.select-package", &[("package", "Alpha")]);

    // Assert
    assert!(!failure_of(outcome).is_empty());
    assert_eq!((changing.shell.column("name").len(), changing.shell.state("/consolidateCount")), (0, json!(0)));
}

/// Covers NUGET-095 and NUGET-101: the window of a project has neither the page nor the table.
#[test]
fn commands_of_the_solution_when_a_project_is_in_front_should_be_refused() {
    // Arrange
    let changing = ChangingShell::with_alpha_selected(ShopHost::default()).expect("the shell starts");
    let cases: [(&'static str, &[(&str, &str)]); 3] = [
        ("packages.show-page", &[("page", "consolidate")]),
        ("packages.check-project", &[("project", "Sample.Library/Sample.Library.csproj")]),
        ("packages.check-all-projects", &[]),
    ];
    for (id, arguments) in cases {
        // Act
        let outcome = changing.shell.run(id, arguments);

        // Assert
        assert!(failure_of(outcome).contains("solution"), "{id}");
    }
    assert_eq!((changing.shell.state("/page"), changing.shell.state("/isSolution")), (json!("installed"), json!(false)));
}

/// Covers NUGET-096: a check box changes one project, the one in the heading all, and another package begins anew.
#[test]
fn check_project_when_run_should_change_the_checks_until_another_package_is_selected() {
    // Arrange
    let changing = opened(ShopHost::default()).expect("the shell starts");
    changing.shell.run("packages.select-package", &[("package", "Alpha")]);
    changing.shell.settle();
    let library = changing.project_path().to_string_lossy().into_owned();
    let count = || changing.shell.state("/checkedProjectCount");
    let run = |id, arguments: &[(&str, &str)]| {
        changing.shell.run(id, arguments);
        count()
    };

    // Act
    let checked = [
        count(),
        run("packages.check-project", &[("project", &library)]),
        run("packages.check-all-projects", &[]),
        run("packages.check-project", &[("project", &library)]),
        run("packages.check-all-projects", &[]),
        run("packages.check-all-projects", &[]),
        run("packages.check-project", &[("project", &library)]),
        run("packages.select-package", &[("package", "Gamma")]),
    ];

    // Assert
    assert_eq!(checked, [0, 1, 3, 2, 3, 0, 1, 0]);
    assert!(!failure_of(changing.shell.run("packages.check-project", &[("project", "Not.There.csproj")])).is_empty());
}

/// Covers NUGET-099 and NUGET-102: opening the window asks for the packages of each project once.
#[test]
fn listing_when_the_window_opens_should_ask_once_for_each_project() {
    // Act
    let changing = opened(ShopHost::default()).expect("the shell starts");

    // Assert
    let asked = changing
        .shell
        .asked(|message| if let MessageToHost::ListInstalledPackagesRequest(request) = message { Some(request.project_path.clone()) } else { None });
    // The window of Sample.Library, which is open too, has asked for its own.
    assert_eq!(asked.len(), 4, "{asked:?}");
}
