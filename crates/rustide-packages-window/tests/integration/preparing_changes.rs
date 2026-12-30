//! Behavior tests for working a change of packages out in the background (NUGET-090, NUGET-099, NUGET-102).

use std::fs;

use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, PackageRestoreEnd};
use rustide_workspace::{FileNestingChoice, FileNestingSet, SolutionFile};

use crate::{
    changing_shell::{ChangingShell, PROJECT_TEXT},
    packages_shell::failure_of,
    shop_host::ShopHost,
};

/// The names of the two projects that have Alpha.
const PROJECTS: [&str; 2] = ["Sample.Library", "Sample.Standard"];

/// Returns the shell with the window of the solution, where the two projects with Alpha 1.0.0 are checked and 1.2.0 is chosen.
fn ready_to_update() -> Result<ChangingShell, String> {
    let changing = ChangingShell::new(ShopHost { alpha_versions: vec![("Sample.Listing", None)], ..ShopHost::default() })?;
    fs::write(changing.folder.project_path("Sample.Standard"), PROJECT_TEXT).map_err(|error| error.to_string())?;
    changing.shell.run("packages.manage-solution", &[]);
    changing.shell.settle();
    changing.shell.run("packages.select-package", &[("package", "Alpha")]);
    changing.shell.settle();
    for project in PROJECTS {
        changing.shell.run("packages.check-project", &[("project", &changing.folder.project_path(project).to_string_lossy())]);
    }
    changing.shell.run("packages.choose-version", &[("version", "1.2.0")]);
    changing.shell.settle();
    Ok(changing)
}

/// Returns what the files of the two projects hold now.
fn texts(changing: &ChangingShell) -> [String; 2] {
    PROJECTS.map(|project| fs::read_to_string(changing.folder.project_path(project)).unwrap_or_default())
}

/// Runs the command `id` for a person and lets nothing else happen.
fn click(changing: &ChangingShell, id: &'static str) -> CommandOutcome {
    changing.shell.context.update(|app| CommandDispatcher::run(CommandId::new(id), &CommandArguments::default(), app))
}

/// Lets the application work until the change is being worked out, and not further.
///
/// # Panics
///
/// Panics when that does not happen, which makes the test fail.
fn work_until_preparing(changing: &ChangingShell) {
    while changing.shell.state("/change/step") != "preparing" {
        assert!(changing.shell.context.executor().tick(), "nothing is left to do: {}", changing.shell.state("/change"));
    }
}

/// Covers NUGET-090 and NUGET-102: from the click on the window counts as changing, so that a second click does nothing, and there is one change in the end.
#[test]
fn install_when_run_twice_at_once_should_change_the_packages_once() {
    // Arrange
    let changing = ready_to_update().expect("the shell starts");
    changing.restore_as([PackageRestoreEnd::Succeeded]);

    // Act
    let first = click(&changing, "packages.install");
    let is_changing = changing.shell.state("/isChanging");
    let second = click(&changing, "packages.install");
    let (result, message) = changing.wait_for_end();

    // Assert
    assert_eq!((first, is_changing), (CommandOutcome::Completed, true.into()));
    assert!(!matches!(second, CommandOutcome::Completed), "{second:?}");
    assert_eq!(result, "succeeded", "{message}");
    assert_eq!((changing.tried_out().len(), changing.turns.restored_for.borrow().len()), (2, 1));
}

/// Covers NUGET-056 and NUGET-102: while the change is worked out the step says so, and cancelling changes nothing, in the window of the solution and in that
/// of a project.
#[test]
fn cancel_change_when_it_is_being_worked_out_should_change_nothing() {
    let solution = ready_to_update().expect("the shell starts");
    let project = ChangingShell::with_alpha_selected(ShopHost::default()).expect("the shell starts");
    for (case, changing) in [("solution", solution), ("project", project)] {
        // Arrange
        let before = changing.project_text();
        click(&changing, "packages.uninstall");
        work_until_preparing(&changing);

        // Act
        let outcome = click(&changing, "packages.cancel-change");
        let (result, _) = changing.wait_for_end();

        // Assert
        assert_eq!((outcome, result.as_str()), (CommandOutcome::Completed, "canceled"), "case: {case}");
        assert_eq!((changing.project_text(), changing.tried_out().len()), (before, 0), "case: {case}");
        assert!(changing.turns.is_released(), "case: {case}");
    }
}

/// Covers NUGET-099 and NUGET-102: when a project is removed while the change is worked out, that is done again, the message names the project, and the host
/// is asked nothing.
#[test]
fn install_when_a_project_is_removed_while_it_is_worked_out_should_name_it() {
    // Arrange
    let changing = ready_to_update().expect("the shell starts");
    click(&changing, "packages.install");
    work_until_preparing(&changing);
    let text = "<Solution><Project Path=\"Sample.Library/Sample.Library.csproj\" /><Project Path=\"Sample.Listing/Sample.Listing.csproj\" /></Solution>";
    let smaller = SolutionFile::parse(&changing.folder.path("SampleSolution.slnx"), text).expect("the text is a valid solution file");

    // Act
    changing.shell.context.update(|app| changing.shell.solution.update(app, |service, context| service.take_changed_solution(smaller, context)));
    let (result, message) = changing.wait_for_end();

    // Assert
    assert_eq!(result, "failed");
    assert!(message.contains("Sample.Standard"), "{message}");
    assert_eq!((texts(&changing), changing.tried_out().len()), ([PROJECT_TEXT, PROJECT_TEXT].map(str::to_owned), 0));
}

/// Covers NUGET-099: another change of the solution meanwhile does not keep the packages from being changed.
#[test]
fn install_when_the_solution_changes_otherwise_while_it_is_worked_out_should_go_on() {
    // Arrange
    let changing = ready_to_update().expect("the shell starts");
    changing.restore_as([PackageRestoreEnd::Succeeded]);
    click(&changing, "packages.install");
    work_until_preparing(&changing);
    let nesting = FileNestingChoice { is_on: false, set: FileNestingSet::Default };

    // Act
    let is_open = changing.shell.context.update(|app| changing.shell.solution.update(app, |service, context| service.set_file_nesting(nesting, context)));
    let (result, message) = changing.wait_for_end();

    // Assert
    assert!(is_open);
    assert_eq!(result, "succeeded", "{message}");
    let expected = PROJECT_TEXT.replace("1.0.0", "1.2.0");
    assert_eq!(texts(&changing), [expected.clone(), expected]);
}

/// Covers NUGET-090: Update Checked is refused at once when a file that it changes has unsaved changes, and one of a project that it leaves alone does not
/// matter.
#[test]
fn update_checked_when_a_file_is_unsaved_should_be_refused_only_when_it_changes() {
    for (project, is_refused) in [("Sample.Standard", true), ("Sample.Listing", false)] {
        // Arrange
        let changing = ready_to_update().expect("the shell starts");
        changing.shell.run("packages.check-all-updates", &[]);
        changing.restore_as([PackageRestoreEnd::Succeeded]);
        let window = changing.shell.state("/document").as_str().unwrap_or_default().to_owned();
        changing.open_unsaved(changing.folder.project_path(project));
        let activated = changing.shell.context.update(|app| changing.shell.documents.update(app, |well, context| well.activate(window.as_ref(), context)));

        // Act
        let outcome = changing.shell.run("packages.update-checked", &[]);

        // Assert
        activated.expect("the tab of the window is open");
        if is_refused {
            assert!(failure_of(outcome).contains("Sample.Standard"), "case: {project}");
            assert_eq!((changing.shell.state("/isChanging"), changing.tried_out().len()), (false.into(), 0), "case: {project}");
        } else {
            assert_eq!((outcome, changing.wait_for_end().0.as_str()), (CommandOutcome::Completed, "succeeded"), "case: {project}");
        }
    }
}
