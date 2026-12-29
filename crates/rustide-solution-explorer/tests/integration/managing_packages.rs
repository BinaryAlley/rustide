//! Integration tests for Manage NuGet Packages... of the Solution Explorer (NUGET-001), with a stand-in for the feature with the NuGet windows.

use std::{cell::RefCell, path::Path, rc::Rc};

use rustide_commands::{Command, CommandId, CommandOutcome, CommandParameter, ParameterKind};
use rustide_user_interface::{CommandDispatcher, MANAGE_PACKAGES};

use crate::search_shell::{SOLUTION_ROW, SearchShell};

/// The command of a project's context menu that opens its NuGet window.
const MANAGE_PROJECT_PACKAGES: &str = "solution-explorer.manage-packages";

/// The parameter of the stand-in, which is the one that the feature gives its command.
const PROJECT_PARAMETERS: &[CommandParameter] =
    &[CommandParameter { name: "project", description: "The project file.", kind: ParameterKind::Path, is_required: false }];

/// Registers a stand-in for the command that opens a NuGet window, and returns the projects it was run with.
fn register_packages(shell: &SearchShell) -> Rc<RefCell<Vec<String>>> {
    let opened: Rc<RefCell<Vec<String>>> = Rc::default();
    let recorded = Rc::clone(&opened);
    let command = Command::new(MANAGE_PACKAGES, "Manage NuGet Packages...").with_parameters(PROJECT_PARAMETERS);
    let registered = shell.context.update(|app| {
        CommandDispatcher::register(
            app,
            command,
            Some(Rc::new(move |arguments, _| {
                recorded.borrow_mut().push(arguments.get("project").unwrap_or_default().to_owned());
                Ok(())
            })),
        )
    });
    assert_eq!(registered.map_err(|error| error.to_string()), Ok(()), "the stand-in registers");
    opened
}

/// Covers NUGET-001: the command opens the window of the project of the given node or of the selected one, and of nothing that is in no project.
#[test]
fn manage_packages_when_run_should_name_the_project_of_the_node_or_of_the_selected_one() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");
    let opened = register_packages(&shell);

    // Act
    let given = shell.run_on(MANAGE_PROJECT_PACKAGES, "Sample.App");
    shell.run_on("solution-explorer.select-node", "Sample.Library");
    let is_enabled = shell.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new(MANAGE_PROJECT_PACKAGES)));
    let selected = shell.run(MANAGE_PROJECT_PACKAGES, &[]);
    let of_the_solution = shell.run_on(MANAGE_PROJECT_PACKAGES, SOLUTION_ROW);

    // Assert
    assert_eq!((given, selected, is_enabled), (CommandOutcome::Completed, CommandOutcome::Completed, true));
    assert!(matches!(of_the_solution, CommandOutcome::Failed { .. }), "{of_the_solution:?}");
    let opened = opened.borrow();
    let names: Vec<Option<&str>> = opened.iter().map(|path| Path::new(path).file_name().and_then(|name| name.to_str())).collect();
    assert_eq!(names, [Some("Sample.App.csproj"), Some("Sample.Library.csproj")]);
}

/// Covers AGENTS.md rules 30 and 60: without the feature the command is disabled, and running it says why nothing happens.
#[test]
fn manage_packages_when_nothing_manages_packages_should_be_disabled_and_say_so() {
    // Arrange
    let shell = SearchShell::with_solution().expect("the shell can be set up");

    // Act
    let outcome = shell.run_on(MANAGE_PROJECT_PACKAGES, "Sample.App");

    // Assert
    assert!(!shell.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new(MANAGE_PROJECT_PACKAGES))));
    assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains("manages packages")), "{outcome:?}");
}
