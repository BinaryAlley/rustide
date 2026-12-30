//! Behavior tests for rebuilding and cleaning the solution, and for building, rebuilding, cleaning and packing single projects of it
//! (specs/build/building.md, BUILD-003, BUILD-004, BUILD-013 to BUILD-015, BUILD-019, BUILD-045, BUILD-053, BUILD-070, BUILD-072 and BUILD-074). The test plays
//! the process that builds.

use std::path::{Path, PathBuf};

use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_host_protocol::{BuildOutcome, BuildSeverity, BuildTask, ProjectBuildOutcome, RestoreChoice};
use rustide_user_interface::{CommandDispatcher, OPEN_SOLUTIONS, ProjectUsedLast, RUN_PROGRAMS, SHOW_TOOL_WINDOW};
use serde_json::{Value, json};

use crate::{
    build_shell::{BuildShell, CANCEL, PlayedBuild, report},
    restoring_for_agents::{open_with_a_project_of_an_agent, run_as_agent},
    stand_in_windows::{ERROR_LIST, add_windows},
};

/// The commands that act on the whole solution, with what each does.
const OF_THE_SOLUTION: [(&str, BuildTask); 3] =
    [("build.build-solution", BuildTask::Build), ("build.rebuild-solution", BuildTask::Rebuild), ("build.clean-solution", BuildTask::Clean)];

/// The commands that act on projects, with what each does.
const OF_PROJECTS: [(&str, BuildTask); 4] = [
    ("build.build-project", BuildTask::Build),
    ("build.rebuild-project", BuildTask::Rebuild),
    ("build.clean-project", BuildTask::Clean),
    ("build.pack", BuildTask::Pack),
];

/// The project file of Shop.Core, in the solution's folder.
const CORE: &str = "Shop.Core/Shop.Core.csproj";

/// The project file of Shop.Web, in the solution's folder.
const WEB: &str = "Shop.Web/Shop.Web.csproj";

/// Returns the shell with the solution of Shop.Core and Shop.Web open.
///
/// # Errors
///
/// Returns why it could not be set up.
fn two_projects() -> Result<BuildShell, String> {
    with_projects(&[CORE, WEB])
}

/// Returns the shell with the solution of the projects `paths` open, which are project files in the solution's folder.
///
/// # Errors
///
/// Returns why it could not be set up.
fn with_projects(paths: &[&str]) -> Result<BuildShell, String> {
    let listed: Vec<String> = paths.iter().map(|path| format!("<Project Path=\"{path}\" />")).collect();
    let projects: Vec<_> = paths.iter().map(|path| (*path, None)).collect();
    BuildShell::with_programs(&format!("<Solution>{}</Solution>", listed.concat()), &projects, |options| options)
}

/// Returns the arguments that name `projects`.
fn naming(projects: &str) -> CommandArguments {
    CommandArguments::default().with("projects", projects)
}

/// Selects the project file `relative` in Solution Explorer, or something of no project with `None`.
fn select(shell: &BuildShell, relative: Option<&str>) {
    let project = relative.map(|path| shell.path_of(path));
    shell.context.update(|app| ProjectUsedLast::select(app, project));
    shell.context.run_until_parked();
}

/// Returns the project files that `build` was asked for, or `None` for the whole solution.
fn asked_projects(build: &PlayedBuild) -> Option<Vec<PathBuf>> {
    build.request.project_paths.as_ref().map(|paths| paths.iter().map(PathBuf::from).collect())
}

/// Returns the build that `id` with `arguments` starts.
///
/// # Errors
///
/// Returns why it does not start.
fn start(shell: &BuildShell, id: &'static str, arguments: &CommandArguments) -> Result<PlayedBuild, String> {
    let outcome = shell.run_with(id, arguments);
    if matches!(outcome, CommandOutcome::Started { .. }) {
        shell.take_started_build().map_err(|error| error.to_string())
    } else {
        Err(format!("{id}: {outcome:?}"))
    }
}

/// Ends `build` with success and without a message, and waits for that.
#[expect(clippy::expect_used, reason = "an engine that reads nothing must fail the test")]
fn succeed(shell: &BuildShell, build: &mut PlayedBuild) {
    build.send_response_with(BuildOutcome::Succeeded, [1, 0, 0, 0], [0, 0]).expect("the engine reads");
    assert_eq!(shell.wait_for_end(), "succeeded");
    shell.settle();
}

/// Returns the label of the command `id` as the menu shows it.
fn label(shell: &BuildShell, id: &str) -> Option<Value> {
    let menus = shell.state("shell.menus");
    let build = menus.as_array()?.iter().find(|menu| menu.get("label") == Some(&json!("Build")))?;
    build.get("rows")?.as_array()?.iter().find(|row| row.get("command") == Some(&json!(id)))?.get("label").cloned()
}

/// Returns the labels of the four rows for one project; `None` stands for a row that is not there.
fn labels(shell: &BuildShell) -> [Option<Value>; 4] {
    OF_PROJECTS.map(|(id, _)| label(shell, id))
}

/// Returns the labels that the four rows have when they name `project`.
fn labels_naming(project: &str) -> [Option<Value>; 4] {
    ["Build", "Rebuild", "Clean", "Pack"].map(|verb| Some(json!(format!("{verb} {project}"))))
}

/// Covers BUILD-013 and BUILD-014: each command of the solution asks for its own work with every project, and cleaning restores no packages.
#[test]
fn rebuild_solution_when_run_should_ask_for_the_work_with_the_whole_solution() {
    // Arrange
    let shell = two_projects().expect("the shell can be set up");

    for (id, task) in OF_THE_SOLUTION {
        // Act
        let mut build = start(&shell, id, &CommandArguments::default()).expect("the build starts");

        // Assert
        let restore = if task == BuildTask::Clean { RestoreChoice::LeaveOut } else { RestoreChoice::Run };
        assert_eq!((build.request.task, asked_projects(&build), build.request.restore), (task, None, restore), "{id}");
        succeed(&shell, &mut build);
    }
}

/// Covers BUILD-015, BUILD-019, BUILD-070 and BUILD-072: each command of projects asks for its own work with the named ones, and the state says so.
#[test]
fn build_project_when_projects_are_named_should_ask_for_the_work_with_these() {
    // Arrange
    let shell = two_projects().expect("the shell can be set up");
    let (core, web) = (shell.path_of(CORE), shell.path_of(WEB));

    for (id, task) in OF_PROJECTS {
        // Act
        let mut build = start(&shell, id, &naming("Shop.Web;Shop.Core")).expect("the build starts");

        // Assert
        let restore = if task == BuildTask::Clean { RestoreChoice::LeaveOut } else { RestoreChoice::Run };
        assert_eq!((build.request.task, build.request.restore), (task, restore), "{id}");
        assert_eq!(asked_projects(&build), Some(vec![web.clone(), core.clone()]), "{id}");
        let kind = json!(id.trim_start_matches("build.").trim_end_matches("-project"));
        let current = shell.current();
        assert_eq!((current.get("kind"), current.get("scope")), (Some(&kind), Some(&json!(build.request.project_paths))), "{id}");
        succeed(&shell, &mut build);
        assert_eq!(shell.state("build.status").pointer("/recent/0/kind"), Some(&kind), "{id}");
    }
}

/// Covers BUILD-072: a project is named by its name, whatever its case, or by the full path of its file, with quotes or without, and counts once.
#[test]
fn build_project_when_a_project_is_named_in_another_way_should_find_it() {
    // Arrange
    let shell = two_projects().expect("the shell can be set up");
    let path = shell.path_of(WEB).to_string_lossy().into_owned();
    let cases = ["shop.web".to_owned(), path.clone(), format!("\"{path}\""), format!(" Shop.Web ; {path};")];

    for named in cases {
        // Act
        let mut build = start(&shell, "build.build-project", &naming(&named)).expect("the build starts");

        // Assert
        assert_eq!(asked_projects(&build), Some(vec![shell.path_of(WEB)]), "case: {named}");
        succeed(&shell, &mut build);
    }
}

/// Covers BUILD-015 and BUILD-072: what names no project of the solution, or no single one, is refused with the reason, and nothing starts.
#[test]
fn build_project_when_a_name_does_not_fit_one_project_should_say_so_and_start_nothing() {
    // Arrange
    let shell = with_projects(&[CORE, WEB, "Old/Shop.Core/Shop.Core.csproj"]).expect("the shell can be set up");
    let elsewhere = shell.path_of("Shop.Mail/Shop.Mail.csproj").to_string_lossy().into_owned();
    let cases = [
        ("Shop.Mail", "Shop.Mail"),
        (elsewhere.as_str(), "Shop.Mail"),
        ("Shop.Web;Nothing", "Nothing"),
        ("Shop.Core", "several projects"),
        ("", "Name at least"),
    ];

    for (named, expected) in cases {
        // Act
        let outcome = shell.run_with("build.rebuild-project", &naming(named));

        // Assert
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains(expected)), "case: {named}: {outcome:?}");
        assert!(shell.host.try_next_start().is_none(), "case: {named}: a process was started");
    }
    let old = shell.path_of("Old/Shop.Core/Shop.Core.csproj");
    let build = start(&shell, "build.rebuild-project", &naming(&old.to_string_lossy())).expect("the full path names one of the two");
    assert_eq!(asked_projects(&build), Some(vec![old]));
}

/// Covers BUILD-003 and BUILD-004: the rows name the project of the item selected in Solution Explorer or that of the active document, whichever was used
/// last; without one they read "Selection" and are disabled, and there is no Pack row.
#[test]
fn build_menu_when_the_selection_or_the_document_changes_should_name_its_project() {
    // Arrange
    let shell = two_projects().expect("the shell can be set up");
    add_windows(&shell).expect("the windows can be added");
    let are_enabled = || OF_PROJECTS.map(|(id, _)| shell.is_enabled(id));

    // Act
    let at_first = (labels(&shell), are_enabled());
    select(&shell, Some(CORE));
    let selected = (labels(&shell), are_enabled());
    let path = shell.path_of(WEB).to_string_lossy().into_owned();
    shell.run_with("file.open-file", &CommandArguments::default().with("path", path));
    let opened = labels(&shell);
    select(&shell, Some(CORE));
    let selected_again = labels(&shell);
    shell.run_with(SHOW_TOOL_WINDOW.as_str(), &CommandArguments::default().with("toolWindow", ERROR_LIST.as_str()));
    let in_another_window = labels(&shell);

    // Assert
    let mut unnamed = labels_naming("Selection");
    unnamed[3] = None;
    assert_eq!(at_first, (unnamed, [false; 4]));
    assert_eq!(selected, (labels_naming("Shop.Core"), [true; 4]));
    assert_eq!(opened, labels_naming("Shop.Web"));
    assert_eq!(selected_again, labels_naming("Shop.Core"));
    assert_eq!(in_another_window, labels_naming("Shop.Web"), "the active document decides there");
}

/// Covers BUILD-072 and BUILD-004: without an argument the command acts on the project that the row names, and on nothing while it names none or a build runs.
#[test]
fn build_project_when_no_project_is_named_should_take_the_one_of_the_row() {
    // Arrange
    let shell = two_projects().expect("the shell can be set up");
    let without = shell.run("build.clean-project");
    select(&shell, Some(WEB));

    // Act
    let mut build = start(&shell, "build.clean-project", &CommandArguments::default()).expect("the build starts");

    // Assert
    assert!(matches!(without, CommandOutcome::Failed { .. }), "{without:?}");
    assert_eq!(asked_projects(&build), Some(vec![shell.path_of(WEB)]));
    assert_eq!(OF_PROJECTS.map(|(id, _)| shell.is_enabled(id)), [false; 4], "while a build runs");
    let second = shell.run_with("build.build-project", &naming("Shop.Core"));
    assert!(matches!(second, CommandOutcome::Failed { .. }), "another build started meanwhile: {second:?}");
    succeed(&shell, &mut build);
    assert_eq!(OF_PROJECTS.map(|(id, _)| shell.is_enabled(id)), [true; 4], "after the build");
}

/// Covers BUILD-045 and BUILD-053: the output and the status bar name the work and the project, and a project that the chosen one needs is only built.
#[test]
fn output_when_a_project_is_rebuilt_should_say_what_is_done_with_which_project() {
    // Arrange
    let shell = two_projects().expect("the shell can be set up");
    let mut build = start(&shell, "build.rebuild-project", &naming("Shop.Web")).expect("the build starts");

    // Act
    build.send_started(2).expect("the engine reads");
    build.send_project_started(1, "Shop.Core").expect("the engine reads");
    build.send_project_finished(1, "Shop.Core", ProjectBuildOutcome::Succeeded).expect("the engine reads");
    build.send_project_started(2, "Shop.Web").expect("the engine reads");
    let is_shown = shell.wait_until_shown(|waiting| waiting.status_bar().starts_with("Rebuilding 2 of 2 ("));
    let while_running = shell.status_bar();
    build.send_project_finished(2, "Shop.Web", ProjectBuildOutcome::Succeeded).expect("the engine reads");
    build.send_response_with(BuildOutcome::Succeeded, [2, 0, 0, 0], [0, 0]).expect("the engine reads");
    let end = shell.wait_for_end();
    shell.settle();

    // Assert
    assert!(is_shown && while_running.ends_with(": Shop.Web"), "the status bar shows: {while_running}");
    assert_eq!((end.as_str(), shell.status_bar().as_str()), ("succeeded", "Rebuild succeeded"));
    let expected = [
        "Rebuilding project Shop.Web (Debug, Any CPU) at 14:03:27",
        "1> --- Shop.Core: building (Debug, Any CPU)",
        "2> --- Shop.Web: rebuilding (Debug, Any CPU)",
        "=== Rebuild finished in 12.4 seconds: 2 succeeded, 0 failed, 0 up to date, 0 skipped ===",
    ];
    assert_eq!(shell.lines(), expected);
}

/// Covers BUILD-040, BUILD-045 and BUILD-053: each kind of work is cancelled as a build is, and says so with its own word.
#[test]
fn cancel_when_a_project_is_worked_on_should_end_it_with_its_own_words() {
    // Arrange
    let shell = two_projects().expect("the shell can be set up");
    let words = ["Build", "Rebuild", "Clean", "Pack"];

    for ((id, _), name) in OF_PROJECTS.into_iter().zip(words) {
        let mut build = start(&shell, id, &naming("Shop.Core")).expect("the build starts");
        build.send_started(1).expect("the engine reads");

        // Act
        let cancelled = shell.run(CANCEL);
        let while_cancelling = shell.status_bar();
        build.send_response_with(BuildOutcome::Cancelled, [0, 0, 0, 1], [0, 0]).expect("the engine reads");
        let end = shell.wait_for_end();
        shell.settle();

        // Assert
        assert_eq!((cancelled, end.as_str()), (CommandOutcome::Completed, "cancelled"), "{id}");
        assert_eq!(while_cancelling, format!("Cancelling {}...", name.to_lowercase()), "{id}");
        assert_eq!(shell.status_bar(), format!("{name} cancelled"), "{id}");
    }
}

/// Returns the names of the projects that have entries in the Error List, sorted.
fn projects_with_entries(shell: &BuildShell) -> Vec<String> {
    let mut projects: Vec<String> = shell.entries().iter().filter_map(|entry| entry.get(2)?.as_str().map(str::to_owned)).collect();
    projects.sort();
    projects
}

/// Covers BUILD-014 and BUILD-015: the entries of the projects that a build does not cover stay, and those of a project that is built or cleaned go.
#[test]
fn error_list_when_one_project_is_built_should_keep_the_entries_of_the_others() {
    // Arrange
    let shell = two_projects().expect("the shell can be set up");
    let mut first = start(&shell, "build.build-solution", &CommandArguments::default()).expect("the build starts");
    first.send_started(2).expect("the engine reads");
    for (number, name) in [(1, "Shop.Core"), (2, "Shop.Web")] {
        first.send_project_started(number, name).expect("the engine reads");
        let found = [(BuildSeverity::Error, "broken"), (BuildSeverity::Warning, "odd")]
            .map(|(severity, text)| report(Some(number), severity, text, Some(&format!("/shop/{name}.cs"))));
        first.send_outputs(0, found.to_vec()).expect("the engine reads");
        first.send_project_finished(number, name, ProjectBuildOutcome::Failed).expect("the engine reads");
    }
    first.send_response(BuildOutcome::Failed, [0, 2, 0, 0]).expect("the engine reads");
    shell.wait_for_end();
    shell.settle();
    let at_first = projects_with_entries(&shell);

    // Act
    let after = [("build.build-project", "Shop.Core"), ("build.clean-project", "Shop.Web")].map(|(id, name)| {
        let mut build = start(&shell, id, &naming(name)).expect("the build starts");
        build.send_started(1).expect("the engine reads");
        build.send_project_started(1, name).expect("the engine reads");
        build.send_project_finished(1, name, ProjectBuildOutcome::Succeeded).expect("the engine reads");
        succeed(&shell, &mut build);
        projects_with_entries(&shell)
    });

    // Assert
    assert_eq!(at_first, ["Shop.Core", "Shop.Core", "Shop.Web", "Shop.Web"]);
    assert_eq!(after, [vec!["Shop.Web".to_owned(), "Shop.Web".to_owned()], Vec::new()]);
}

/// Covers BUILD-074 and MCPOPTIONS-061: once an agent has written what the projects are built from, each command needs Open Solutions from it beside Run
/// Programs, as building the solution does.
#[test]
fn commands_when_an_agent_wrote_a_project_should_need_both_permissions() {
    // Arrange
    let restoring = open_with_a_project_of_an_agent().expect("the solution opens");
    let of_the_solution = OF_THE_SOLUTION.map(|(id, _)| (id, CommandArguments::default()));
    let commands = of_the_solution.into_iter().chain(OF_PROJECTS.map(|(id, _)| (id, naming("Shop.Web"))));

    for (id, arguments) in commands {
        for (given, missing) in [(RUN_PROGRAMS.name, OPEN_SOLUTIONS.name), (OPEN_SOLUTIONS.name, RUN_PROGRAMS.name)] {
            // Act
            let outcome = run_as_agent(&restoring, &[given], |app| CommandDispatcher::run(CommandId::new(id), &arguments, app));

            // Assert
            assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains(missing)), "{id} with {given}: {outcome:?}");
            assert!(restoring.shell.host.try_next_start().is_none(), "{id} with {given} started something");
        }
    }
}

/// Covers BUILD-006 and BUILD-072: a path with a semicolon in it stands in double quotes.
#[test]
fn build_project_when_a_path_has_a_semicolon_should_take_it_in_quotes() {
    // Arrange
    let shell = with_projects(&["Shop;Old/Shop.Old.csproj", CORE]).expect("the shell can be set up");
    let old = shell.path_of("Shop;Old/Shop.Old.csproj");

    // Act
    let build = start(&shell, "build.build-project", &naming(&format!("\"{}\";Shop.Core", old.display()))).expect("the build starts");

    // Assert
    assert_eq!(asked_projects(&build).as_deref(), Some([old.as_path(), &shell.path_of(CORE)].map(Path::to_path_buf).as_slice()));
}
