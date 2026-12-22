//! Behavior tests for the startup item of the debug toolbar, read and driven as automation does it (specs/build/start-toolbar.md, STARTBAR-010 to
//! STARTBAR-014 and STARTBAR-044).

use std::path::PathBuf;

use gpui::Modifiers;
use rustide_commands::{CommandArguments, CommandOutcome};
use rustide_host_protocol::{BuildOutcome, StartTarget};
use rustide_workspace::RememberedConfigurationsFile;
use serde_json::{Value, json};

use crate::build_shell::BuildShell;

/// The command of the startup item.
const SELECT_STARTUP_ITEM: &str = "debug.select-startup-item";

/// The command that closes the startup item's list.
const CLOSE_STARTUP_ITEM_LIST: &str = "debug.close-startup-item-list";

/// A solution with a library first, then the programs Zeta and Alpha.
pub(crate) const SOLUTION: &str =
    "<Solution>\n  <Project Path=\"Lib/Lib.csproj\" />\n  <Project Path=\"Zeta/Zeta.csproj\" />\n  <Project Path=\"Alpha/Alpha.csproj\" />\n</Solution>\n";

/// A solution with two programs of the same name in different folders, and one whose name is its own.
const SAME_NAMES: &str = "<Solution>\n  <Project Path=\"Server/Tool.csproj\" />\n  <Project Path=\"Client/Tool.csproj\" />\n  <Project Path=\"Alone/Alone.csproj\" />\n</Solution>\n";

/// Returns the start target of a console program called `name`.
fn program(name: &str) -> StartTarget {
    StartTarget {
        command: format!("{name}.exe"),
        arguments: vec!["--verbose".to_owned(), "two words".to_owned()],
        working_directory: format!("bin/{name}"),
        is_console_program: true,
    }
}

/// Returns the projects of [`SOLUTION`], as its language host reports them.
pub(crate) fn projects() -> [(&'static str, Option<StartTarget>); 3] {
    [("Lib/Lib.csproj", None), ("Zeta/Zeta.csproj", Some(program("Zeta"))), ("Alpha/Alpha.csproj", Some(program("Alpha")))]
}

/// Sets up a shell with [`SOLUTION`] open and its projects loaded.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn standard_shell() -> Result<BuildShell, String> {
    BuildShell::with_programs(SOLUTION, &projects(), |options| options)
}

/// Runs the startup item's command with the project at `relative` in the solution's folder.
fn choose(shell: &BuildShell, relative: &str) -> CommandOutcome {
    let arguments = CommandArguments::default().with("project", shell.path_of(relative).to_string_lossy());
    shell.run_with(SELECT_STARTUP_ITEM, &arguments)
}

/// Returns the state `debug.startup-items`.
fn startup_items(shell: &BuildShell) -> Value {
    shell.state("debug.startup-items")
}

/// Returns the values of `name` of the items of `state`, in order.
fn items_of(state: &Value, name: &str) -> Vec<Value> {
    state.get("items").and_then(Value::as_array).into_iter().flatten().map(|item| item.get(name).cloned().unwrap_or_default()).collect()
}

/// Returns the toolbar's entry of the startup item.
fn button(shell: &BuildShell) -> Value {
    let toolbar = shell.state("shell.toolbar");
    toolbar.as_array().into_iter().flatten().find(|entry| entry.get("command") == Some(&json!(SELECT_STARTUP_ITEM))).cloned().unwrap_or_default()
}

/// Returns the path of `relative` in the solution of `shell`, as states tell paths: with the separators of this system.
pub(crate) fn path_text(shell: &BuildShell, relative: &str) -> Value {
    json!(shell.path_of(relative).components().collect::<PathBuf>().to_string_lossy())
}

/// Covers STARTBAR-010, STARTBAR-014 and STARTBAR-044: at first the startup project is the first project of the solution file that can be started, not the
/// library before it and not the first of the alphabet, and the button shows its name.
#[test]
fn startup_item_when_nothing_is_remembered_should_be_the_first_project_of_the_solution_that_can_be_started() {
    // Arrange
    let shell = standard_shell().expect("the shell can be set up");

    // Act
    let state = startup_items(&shell);
    let entry = button(&shell);

    // Assert
    assert_eq!(state.get("startupProject"), Some(&path_text(&shell, "Zeta/Zeta.csproj")));
    assert_eq!(entry.get("text"), Some(&json!("Zeta")));
    assert_eq!((entry.get("isImplemented"), entry.get("isEnabled")), (Some(&json!(true)), Some(&json!(true))));
}

/// Covers STARTBAR-011 and STARTBAR-044: the items are the projects that can be started, in alphabetical order, without the library, and the startup
/// project is the chosen one.
#[test]
fn startup_items_when_read_should_list_the_projects_that_can_be_started_in_alphabetical_order() {
    // Arrange
    let shell = standard_shell().expect("the shell can be set up");

    // Act
    let state = startup_items(&shell);

    // Assert
    assert_eq!(items_of(&state, "name"), [json!("Alpha"), json!("Zeta")]);
    assert_eq!(items_of(&state, "label"), [json!("Alpha"), json!("Zeta")]);
    assert_eq!(items_of(&state, "project"), [path_text(&shell, "Alpha/Alpha.csproj"), path_text(&shell, "Zeta/Zeta.csproj")]);
    assert_eq!(items_of(&state, "isChosen"), [json!(false), json!(true)]);
    assert_eq!((state.get("itemCount"), state.get("firstItem"), state.get("isListOpen")), (Some(&json!(2)), Some(&json!(0)), Some(&json!(false))));
}

/// Covers STARTBAR-044 and LONGSTATE-001: a part of the items is read by where it starts and how many it has, and the count is that of all items.
#[test]
fn startup_items_when_a_part_is_read_should_return_the_items_from_its_start() {
    // Arrange
    let shell = standard_shell().expect("the shell can be set up");
    let part = rustide_user_interface::StatePart::new(Some(1), Some(5));

    // Act
    let state = shell.context.read(|app| rustide_user_interface::StateRegistry::read_part(app, "debug.startup-items", part)).unwrap_or_default();

    // Assert
    assert_eq!(items_of(&state, "name"), [json!("Zeta")]);
    assert_eq!((state.get("itemCount"), state.get("firstItem")), (Some(&json!(2)), Some(&json!(1))));
}

/// Covers STARTBAR-011: two projects of one name show their folders in parentheses, and a project whose name is its own shows the name alone.
#[test]
fn startup_items_when_projects_share_a_name_should_show_their_folders() {
    // Arrange
    let projects =
        [("Server/Tool.csproj", Some(program("Tool"))), ("Client/Tool.csproj", Some(program("Tool"))), ("Alone/Alone.csproj", Some(program("Alone")))];
    let shell = BuildShell::with_programs(SAME_NAMES, &projects, |options| options).expect("the shell can be set up");

    // Act
    let state = startup_items(&shell);

    // Assert
    assert_eq!(items_of(&state, "label"), [json!("Alone"), json!("Tool (Client)"), json!("Tool (Server)")]);
    assert_eq!(items_of(&state, "name"), [json!("Alone"), json!("Tool"), json!("Tool")]);
}

/// Covers STARTBAR-013 and STARTBAR-044: the command with a project chooses it, the button and the state follow, and the choice is written for the solution
/// beside its configuration and platform.
#[test]
fn select_startup_item_when_given_a_project_should_choose_it_and_remember_it_for_the_solution() {
    // Arrange
    let remembered_folder = tempfile::tempdir().expect("a temporary folder can be created");
    let folder_path = remembered_folder.path().to_path_buf();
    let shell =
        BuildShell::with_programs(SOLUTION, &projects(), |options| options.with_configuration_folder(Some(folder_path))).expect("the shell can be set up");

    // Act
    let outcome = choose(&shell, "Alpha/Alpha.csproj");

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    let state = startup_items(&shell);
    assert_eq!(state.get("startupProject"), Some(&path_text(&shell, "Alpha/Alpha.csproj")));
    assert_eq!(items_of(&state, "isChosen"), [json!(true), json!(false)]);
    assert_eq!(button(&shell).get("text"), Some(&json!("Alpha")));
    let file = RememberedConfigurationsFile::new(remembered_folder.path());
    let expected = Some(shell.path_of("Alpha/Alpha.csproj"));
    let is_written = shell.wait_until(|_| file.read().is_ok_and(|known| known.first().is_some_and(|first| first.startup_project == expected)));
    assert!(is_written, "the file holds: {:?}", file.read());
    let known = file.read().expect("the file can be read");
    let first = known.first().expect("the solution is remembered");
    assert_eq!((first.configuration.as_str(), first.platform.as_str()), ("Debug", "Any CPU"));
    assert_eq!(first.solution_path, shell.path_of("Shop.slnx"));
}

/// Covers STARTBAR-013 and STARTBAR-014: a solution that is opened again has the startup project that was remembered for it.
#[test]
fn startup_item_when_a_project_is_remembered_for_the_solution_should_be_that_project() {
    // Arrange
    let remembered_folder = tempfile::tempdir().expect("a temporary folder can be created");
    let solution_folder = tempfile::tempdir().expect("a temporary folder can be created");
    let solution_path = solution_folder.path().join("Shop.slnx");
    let remembered_project = solution_folder.path().join("Alpha").join("Alpha.csproj");
    RememberedConfigurationsFile::new(remembered_folder.path())
        .remember_startup_project(&solution_path, "Debug", "Any CPU", &remembered_project)
        .expect("the startup project can be remembered");
    let folder_path = remembered_folder.path().to_path_buf();

    // Act
    let shell = BuildShell::with_programs_in(solution_folder, SOLUTION, &projects(), |options| options.with_configuration_folder(Some(folder_path)))
        .expect("the shell can be set up");

    // Assert
    let is_remembered = shell.wait_until(|shell| startup_items(shell).get("startupProject") == Some(&path_text(shell, "Alpha/Alpha.csproj")));
    assert!(is_remembered, "the state is: {}", startup_items(&shell));
    assert_eq!(button(&shell).get("text"), Some(&json!("Alpha")));
}

/// Covers STARTBAR-013: within one run, a solution that is closed and opened again keeps the startup project that was chosen for it.
#[test]
fn startup_item_when_the_solution_is_opened_again_should_be_the_project_chosen_before() {
    // Arrange
    let shell = standard_shell().expect("the shell can be set up");
    choose(&shell, "Alpha/Alpha.csproj");
    shell.close_solution();
    let closed = startup_items(&shell);

    // Act
    shell.open_solution().expect("the solution opens again");

    // Assert
    assert_eq!(closed.get("startupProject"), Some(&Value::Null));
    assert_eq!(startup_items(&shell).get("startupProject"), Some(&path_text(&shell, "Alpha/Alpha.csproj")));
}

/// Covers the edge case "The remembered startup project is no longer in the solution": the item at first is chosen as without a remembered one.
#[test]
fn startup_item_when_the_remembered_project_is_not_in_the_solution_should_be_the_first_that_can_be_started() {
    // Arrange
    let remembered_folder = tempfile::tempdir().expect("a temporary folder can be created");
    let solution_folder = tempfile::tempdir().expect("a temporary folder can be created");
    let solution_path = solution_folder.path().join("Shop.slnx");
    let gone = solution_folder.path().join("Gone").join("Gone.csproj");
    let file = RememberedConfigurationsFile::new(remembered_folder.path());
    file.remember_startup_project(&solution_path, "Debug", "Any CPU", &gone).expect("the startup project can be remembered");
    let folder_path = remembered_folder.path().to_path_buf();

    // Act
    let shell = BuildShell::with_programs_in(solution_folder, SOLUTION, &projects(), |options| options.with_configuration_folder(Some(folder_path)))
        .expect("the shell can be set up");
    shell.settle();

    // Assert
    assert_eq!(startup_items(&shell).get("startupProject"), Some(&path_text(&shell, "Zeta/Zeta.csproj")));
    assert_eq!(button(&shell).get("text"), Some(&json!("Zeta")));
}

/// Covers STARTBAR-014: a project that cannot be started can be made the startup project, as Set as Startup Project does it. The button shows its name,
/// and the list does not get it.
#[test]
fn select_startup_item_when_given_a_library_should_choose_it_and_leave_it_out_of_the_list() {
    // Arrange
    let shell = standard_shell().expect("the shell can be set up");

    // Act
    let outcome = choose(&shell, "Lib/Lib.csproj");

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    let state = startup_items(&shell);
    assert_eq!(state.get("startupProject"), Some(&path_text(&shell, "Lib/Lib.csproj")));
    assert_eq!(items_of(&state, "name"), [json!("Alpha"), json!("Zeta")]);
    assert_eq!(items_of(&state, "isChosen"), [json!(false), json!(false)]);
    assert_eq!(button(&shell).get("text"), Some(&json!("Lib")));
}

/// Covers STARTBAR-044: a path that is no project of the solution chooses nothing, and the command says so.
#[test]
fn select_startup_item_when_given_a_path_outside_the_solution_should_fail_and_change_nothing() {
    // Arrange
    let shell = standard_shell().expect("the shell can be set up");

    // Act
    let outcome = choose(&shell, "Other/Other.csproj");

    // Assert
    assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains("Other.csproj")), "{outcome:?}");
    assert_eq!(startup_items(&shell).get("startupProject"), Some(&path_text(&shell, "Zeta/Zeta.csproj")));
}

/// Covers STARTBAR-006 and BUILD-031: while a build runs the startup item is disabled, and a project given to its command is not chosen.
#[test]
fn select_startup_item_when_a_build_runs_should_be_disabled_and_choose_nothing() {
    // Arrange
    let shell = standard_shell().expect("the shell can be set up");
    let mut build = shell.start_build().expect("the build starts");

    // Act
    let is_enabled = shell.is_enabled(SELECT_STARTUP_ITEM);
    let outcome = choose(&shell, "Alpha/Alpha.csproj");
    let opened = shell.run(SELECT_STARTUP_ITEM);

    // Assert
    assert!(!is_enabled);
    assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains("build")), "{outcome:?}");
    assert_eq!(startup_items(&shell).get("startupProject"), Some(&path_text(&shell, "Zeta/Zeta.csproj")));
    assert_eq!(startup_items(&shell).get("isListOpen"), Some(&json!(false)), "the disabled command opens nothing: {opened:?}");
    build.send_response(BuildOutcome::Succeeded, [0; 4]).expect("the engine reads");
    assert_eq!(shell.wait_for_end(), "succeeded");
    assert!(shell.is_enabled(SELECT_STARTUP_ITEM));
}

/// Covers STARTBAR-013 and STARTBAR-044: the command without a project opens the list and closes it again, and the closing command closes it without a
/// choice.
#[test]
fn select_startup_item_when_run_without_a_project_should_open_the_list_and_close_it_again() {
    // Arrange
    let shell = standard_shell().expect("the shell can be set up");

    // Act
    let opened = shell.run(SELECT_STARTUP_ITEM);
    let open = startup_items(&shell);
    let toggled = shell.run(SELECT_STARTUP_ITEM);
    let toggled_shut = startup_items(&shell);
    shell.run(SELECT_STARTUP_ITEM);
    let closed = shell.run(CLOSE_STARTUP_ITEM_LIST);
    let shut = startup_items(&shell);

    // Assert
    assert_eq!((opened, toggled, closed), (CommandOutcome::Completed, CommandOutcome::Completed, CommandOutcome::Completed));
    assert_eq!(open.get("isListOpen"), Some(&json!(true)));
    assert_eq!(toggled_shut.get("isListOpen"), Some(&json!(false)));
    assert_eq!(shut.get("isListOpen"), Some(&json!(false)));
    assert_eq!(shut.get("startupProject"), Some(&path_text(&shell, "Zeta/Zeta.csproj")), "closing the list chooses nothing");
}

/// Covers STARTBAR-044: a project that is chosen while the list is open closes the list.
#[test]
fn select_startup_item_when_a_project_is_chosen_with_the_list_open_should_close_the_list() {
    // Arrange
    let shell = standard_shell().expect("the shell can be set up");
    shell.run(SELECT_STARTUP_ITEM);

    // Act
    choose(&shell, "Alpha/Alpha.csproj");

    // Assert
    let state = startup_items(&shell);
    assert_eq!((state.get("isListOpen"), state.get("startupProject")), (Some(&json!(false)), Some(&path_text(&shell, "Alpha/Alpha.csproj"))));
}

/// Covers the edge case "No project that can be started": the button reads "No Startup Item", the list has nothing and does not open, and Start Without
/// Debugging is disabled.
#[test]
fn startup_item_when_no_project_can_be_started_should_say_so_and_open_no_list() {
    // Arrange
    let solution = "<Solution>\n  <Project Path=\"Lib/Lib.csproj\" />\n</Solution>\n";
    let shell = BuildShell::with_programs(solution, &[("Lib/Lib.csproj", None)], |options| options).expect("the shell can be set up");

    // Act
    let outcome = shell.run(SELECT_STARTUP_ITEM);

    // Assert
    assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains("can be started")), "{outcome:?}");
    let state = startup_items(&shell);
    assert_eq!((state.get("startupProject"), state.get("itemCount"), state.get("isListOpen")), (Some(&Value::Null), Some(&json!(0)), Some(&json!(false))));
    assert_eq!(button(&shell).get("text"), Some(&json!("No Startup Item")));
    assert!(!shell.is_enabled("debug.start-without-debugging"));
}

/// Covers the edge case "No solution open": the startup item is disabled and shows nothing, and its command chooses nothing.
#[test]
fn startup_item_when_no_solution_is_open_should_be_disabled_and_show_nothing() {
    // Arrange
    let shell = standard_shell().expect("the shell can be set up");
    let project = shell.path_of("Alpha/Alpha.csproj");
    shell.close_solution();

    // Act
    let outcome = shell.run_with(SELECT_STARTUP_ITEM, &CommandArguments::default().with("project", project.to_string_lossy()));

    // Assert
    assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{outcome:?}");
    let entry = button(&shell);
    assert_eq!(entry.get("text"), None);
    assert_eq!(entry.get("isEnabled"), Some(&json!(false)));
    let state = startup_items(&shell);
    assert_eq!((state.get("startupProject"), state.get("itemCount")), (Some(&Value::Null), Some(&json!(0))));
}

/// Covers STARTBAR-011, STARTBAR-012 and STARTBAR-013: a click on the button opens the list as a menu under it, with a row for each project that can be
/// started; a click on a row chooses its project and closes the list.
#[test]
fn startup_item_list_when_the_button_is_clicked_should_draw_the_projects_and_choose_the_clicked_one() {
    // Arrange
    let mut shell = standard_shell().expect("the shell can be set up");
    let mut window = shell.open_window();
    let button_bounds = window.debug_bounds("debug.select-startup-item-button").expect("the startup item is drawn");

    // Act
    window.simulate_click(button_bounds.center(), Modifiers::none());
    window.run_until_parked();
    let is_open = startup_items(&shell).get("isListOpen") == Some(&json!(true));
    let first_row = window.debug_bounds("menu-choice-0").expect("the row of Alpha is drawn");
    let second_row = window.debug_bounds("menu-choice-1").expect("the row of Zeta is drawn");
    let has_third_row = window.debug_bounds("menu-choice-2").is_some();
    window.simulate_click(first_row.center(), Modifiers::none());
    window.run_until_parked();

    // Assert
    assert!(is_open, "the click opens the list");
    assert!(first_row.top() >= button_bounds.bottom() - gpui::px(1.0), "the list hangs under the button");
    assert!(second_row.top() >= first_row.bottom());
    assert!(!has_third_row, "the library has no row");
    let state = startup_items(&shell);
    assert_eq!((state.get("isListOpen"), state.get("startupProject")), (Some(&json!(false)), Some(&path_text(&shell, "Alpha/Alpha.csproj"))));
    assert!(window.debug_bounds("menu-choice-0").is_none(), "the list is gone");
}

/// Covers STARTBAR-013: Esc closes the open list without a choice.
#[test]
fn startup_item_list_when_escape_is_pressed_should_close_without_a_choice() {
    // Arrange
    let mut shell = standard_shell().expect("the shell can be set up");
    let mut window = shell.open_window();
    shell.run(SELECT_STARTUP_ITEM);
    window.run_until_parked();
    let was_drawn = window.debug_bounds("menu-choice-0").is_some();

    // Act
    window.simulate_keystrokes("escape");
    window.run_until_parked();

    // Assert
    assert!(was_drawn, "the list is drawn when the command opens it");
    let state = startup_items(&shell);
    assert_eq!((state.get("isListOpen"), state.get("startupProject")), (Some(&json!(false)), Some(&path_text(&shell, "Zeta/Zeta.csproj"))));
    assert!(window.debug_bounds("menu-choice-0").is_none());
}
