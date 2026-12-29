//! Behavior tests for what the build configurations do for an agent when a project of the solution lies outside the folders that the agent may use
//! (specs/build/shared-behavior.md, BUILDBASE-053; specs/build/configurations.md, BUILDCONFIG-050, BUILDCONFIG-052, BUILDCONFIG-054, BUILDCONFIG-061,
//! BUILDCONFIG-062, BUILDCONFIG-065 and BUILDCONFIG-066;
//! specs/build/building.md, BUILD-020 and BUILD-021; specs/options/mcp-page.md, MCPOPTIONS-054, MCPOPTIONS-055 and MCPOPTIONS-059).

use std::{collections::BTreeSet, fs, path::Path};

use gpui::App;
use rustide_commands::{AgentConnectionId, CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_user_interface::{
    AgentFolders, CommandDispatcher, DELETE_FILES, EXIT_RUSTIDE, ExitProgress, FolderPlace, OPEN_SOLUTIONS, RUN_PROGRAMS, StatusMessage, exit_progress,
    fixtures::{switch_agent_permissions_on, switch_mcp},
};
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::config_shell::{ConfigShell, PROJECT};

/// What an agent is told about a file in none of the folders it may use (MCPOPTIONS-059).
const OUTSIDE_REFUSAL: &str = "This did not run. The file is outside the folders AI agents may use.";

/// What stands for an outcome that is the refusal of [`OUTSIDE_REFUSAL`], where a test lists what each command answered.
const REFUSED_AS_OUTSIDE: &str = "refused as outside the agent's folders";

/// What [`open_question`] returns while no question is open: a state that is there and whose number and kind are null (QUESTION-060).
const NO_QUESTION: (Option<Value>, Option<Value>) = (Some(Value::Null), Some(Value::Null));

/// The project App, in the solution's folder, as [`SolutionOnDisk::path`] takes it.
const APP: &str = "Shop/App/App.csproj";

/// The project Tools, in a folder beside the solution's, as [`SolutionOnDisk::path`] takes it.
const TOOLS: &str = "Outside/Tools/Tools.csproj";

/// The project Tools behind the link `Linked` in the solution's folder, as [`SolutionOnDisk::path`] takes it.
const LINKED_TOOLS: &str = "Shop/Linked/Tools.csproj";

/// The project Web, in the solution's folder, as [`SolutionOnDisk::path`] takes it.
const WEB: &str = "Shop/Web/Web.csproj";

/// The solution with App and Web in its folder and, listed between them, Tools in a folder beside the solution's. A test that has seen App and Web written
/// has given a save of Tools its time too.
const SOLUTION_WITH_A_PROJECT_OUTSIDE: &str = "<Solution>\n  <Configurations>\n    <BuildType Name=\"Debug\" />\n    <BuildType Name=\"Release\" />\n    <Platform Name=\"Any CPU\" />\n    <Platform Name=\"x64\" />\n  </Configurations>\n  <Project Path=\"App/App.csproj\" />\n  <Project Path=\"../Outside/Tools/Tools.csproj\" />\n  <Project Path=\"Web/Web.csproj\" />\n</Solution>\n";

/// The solution with App and Web in its folder and, listed between them, Tools in the folder `Linked` of the solution's folder.
const SOLUTION_WITH_A_LINKED_PROJECT: &str = "<Solution>\n  <Configurations>\n    <BuildType Name=\"Debug\" />\n    <BuildType Name=\"Release\" />\n    <Platform Name=\"Any CPU\" />\n    <Platform Name=\"x64\" />\n  </Configurations>\n  <Project Path=\"App/App.csproj\" />\n  <Project Path=\"Linked/Tools.csproj\" />\n  <Project Path=\"Web/Web.csproj\" />\n</Solution>\n";

/// Opens the solution `Shop` with the projects App and Web in its folder and Tools in the folder `Outside` beside it. The files are removed with the first
/// value.
fn shop_with_a_project_outside() -> (SolutionOnDisk, ConfigShell) {
    let files = SolutionOnDisk::new();
    let tools = path_text(&files, TOOLS);
    let projects = [("App/App.csproj", PROJECT), (tools.as_str(), PROJECT), ("Web/Web.csproj", PROJECT)];
    let shell = ConfigShell::with_folder(&files.solution_folder(), SOLUTION_WITH_A_PROJECT_OUTSIDE, &projects, None);
    (files, shell)
}

/// Opens the solution `Shop` with the projects App and Web in its folder and Tools in the folder `Linked` of it, which is a link to the folder `target`.
/// The files are removed with the first value.
fn shop_with_a_linked_project(target: &str) -> (SolutionOnDisk, ConfigShell) {
    let files = SolutionOnDisk::new();
    files.write(&format!("{target}/Tools.csproj"), PROJECT);
    files.link_folder("Shop/Linked", target);
    let projects = [("App/App.csproj", PROJECT), ("Linked/Tools.csproj", PROJECT), ("Web/Web.csproj", PROJECT)];
    let shell = ConfigShell::with_folder(&files.solution_folder(), SOLUTION_WITH_A_LINKED_PROJECT, &projects, None);
    (files, shell)
}

/// Returns the path of `relative` as a command takes it.
fn path_text(files: &SolutionOnDisk, relative: &str) -> String {
    files.path(relative).to_string_lossy().into_owned()
}

/// Returns the text of the file at `path`, or an empty one when it cannot be read.
fn text_of(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_default()
}

/// Runs the command `id` with the name-and-value pairs `pairs` as the agent of `connection` does for whom exactly the permissions called `names_on` are on,
/// and lets what it started settle.
fn run_as_agent(
    shell: &ConfigShell,
    connection: Option<AgentConnectionId>,
    names_on: &[&'static str],
    id: &'static str,
    pairs: &[(&str, &str)],
) -> CommandOutcome {
    let arguments = pairs.iter().fold(CommandArguments::default(), |given, (name, value)| given.with(*name, *value));
    let names_on: BTreeSet<&'static str> = names_on.iter().copied().collect();
    let run = |app: &mut App| CommandDispatcher::run(CommandId::new(id), &arguments, app);
    let outcome = shell.context.update(|app| CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(connection), names_on, run));
    shell.context.run_until_parked();
    outcome
}

/// Runs the command `id` with the name-and-value pairs `pairs` as a person does, and lets what it started settle.
fn run_as_person(shell: &ConfigShell, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
    let arguments = pairs.iter().fold(CommandArguments::default(), |given, (name, value)| given.with(*name, *value));
    let run = |app: &mut App| CommandDispatcher::run(CommandId::new(id), &arguments, app);
    let outcome = shell.context.update(|app| CommandDispatcher::run_for(app, CommandOrigin::User, run));
    shell.context.run_until_parked();
    outcome
}

/// Returns whether `outcome` tells an agent that the file is in none of its folders.
fn is_refused_as_outside(outcome: &CommandOutcome) -> bool {
    matches!(outcome, CommandOutcome::Failed { message } if message.contains(OUTSIDE_REFUSAL))
}

/// Returns whether `outcome` tells an agent that the project file of Tools, and no file in the solution's folder, is in none of its folders.
fn is_refused_naming_tools_only(outcome: &CommandOutcome) -> bool {
    let CommandOutcome::Failed { message } = outcome else { return false };
    message.contains(OUTSIDE_REFUSAL) && message.contains("Tools.csproj") && !message.contains("App.csproj") && !message.contains("Web.csproj")
}

/// Returns what `outcome` answered: [`REFUSED_AS_OUTSIDE`], or the outcome as it is.
fn answer_of(outcome: &CommandOutcome) -> String {
    if is_refused_as_outside(outcome) { REFUSED_AS_OUTSIDE.to_owned() } else { format!("{outcome:?}") }
}

/// Returns the row of the project `name` in the state `build.configuration-manager`, or null when it has none.
fn row(shell: &ConfigShell, name: &str) -> Value {
    let state = shell.state("build.configuration-manager");
    let rows = state.get("rows").and_then(Value::as_array);
    rows.and_then(|rows| rows.iter().find(|row| row.get("name") == Some(&json!(name)))).cloned().unwrap_or_default()
}

/// Returns whether the project `name` has a configuration called `configuration`, as the state `build.configuration-manager` tells.
fn has_configuration(shell: &ConfigShell, name: &str, configuration: &str) -> bool {
    row(shell, name).get("configurations").and_then(Value::as_array).is_some_and(|names| names.contains(&json!(configuration)))
}

/// Returns whether the solution or a project has changes of its configurations that are not saved, as the state `build.configurations` tells.
fn has_unsaved_changes(shell: &ConfigShell) -> Value {
    shell.state("build.configurations").get("hasUnsavedChanges").cloned().unwrap_or_default()
}

/// Returns the number and the kind of the open question, as the state `shell.question` tells them. They are null while none is open.
fn open_question(shell: &ConfigShell) -> (Option<Value>, Option<Value>) {
    let state = shell.state("shell.question");
    (state.get("id").cloned(), state.get("kind").cloned())
}

/// Returns the number of the open question as the command `window.answer-question` takes it, or an empty text when none is open.
fn question_number(shell: &ConfigShell) -> String {
    shell.state("shell.question").get("id").and_then(Value::as_u64).map_or_default(|number| number.to_string())
}

/// Returns the text of the status bar.
fn status(shell: &ConfigShell) -> String {
    shell.context.read(|app| StatusMessage::text(app).to_string())
}

/// Adds the configuration Staging to the project at `project`, and to nothing else, as a person does.
fn add_staging_as_person(shell: &ConfigShell, project: &str) -> CommandOutcome {
    run_as_person(shell, "build.create-configuration", &[("name", "Staging"), ("project", project), ("createInProjects", "false")])
}

/// Covers BUILDBASE-053, BUILDCONFIG-061, BUILDCONFIG-062 and MCPOPTIONS-059: creating and renaming a configuration or a platform of a project changes its
/// project file, so an agent is refused each of them for a project outside its folders, with the sentence of MCPOPTIONS-059, and the project keeps its names.
///
/// The hole when this was written: the four commands ran for the agent and changed the names of the project outside, which then counted as unsaved changes of
/// its file.
#[test]
fn create_and_rename_when_an_agent_names_a_project_outside_its_folders_should_be_refused_and_change_nothing() {
    // Arrange
    let (files, shell) = shop_with_a_project_outside();
    let tools = path_text(&files, TOOLS);
    let cases: [(&'static str, Vec<(&str, &str)>); 4] = [
        ("build.create-configuration", vec![("name", "Staging"), ("project", &tools), ("createInProjects", "false")]),
        ("build.rename-configuration", vec![("oldName", "Release"), ("name", "Final"), ("project", &tools)]),
        ("build.create-platform", vec![("name", "ARM64"), ("project", &tools), ("createInProjects", "false")]),
        ("build.rename-platform", vec![("oldName", "x64"), ("name", "AMD64"), ("project", &tools)]),
    ];
    let mut seen = Vec::new();

    for (command, arguments) in &cases {
        let before = row(&shell, "Tools");

        // Act
        let outcome = run_as_agent(&shell, None, &[], command, arguments);

        seen.push((*command, answer_of(&outcome), if row(&shell, "Tools") == before { "nothing changed" } else { "the project changed" }));
    }

    // Assert
    let expected: Vec<_> = cases.iter().map(|(command, _)| (*command, REFUSED_AS_OUTSIDE.to_owned(), "nothing changed")).collect();
    assert_eq!(seen, expected);
    assert_eq!(has_unsaved_changes(&shell), json!(false), "a refused command leaves nothing to save");
}

/// Covers BUILDBASE-053, BUILDCONFIG-062 and MCPOPTIONS-059: removing a name of a project outside its folders is refused to an agent whatever its
/// permissions, so with Delete Files on it gets the sentence of MCPOPTIONS-059 and no question, and the project keeps the name.
///
/// The hole when this was written: the agent got the question of BUILDCONFIG-046 for the project outside, as for one of its own.
#[test]
fn remove_when_an_agent_with_delete_files_names_a_project_outside_its_folders_should_be_refused_and_ask_nothing() {
    // Arrange
    let cases = [("build.remove-configuration", "Release"), ("build.remove-platform", "x64")];

    for (command, name) in cases {
        let (files, shell) = shop_with_a_project_outside();
        let tools = path_text(&files, TOOLS);
        let before = row(&shell, "Tools");

        // Act
        let outcome = run_as_agent(&shell, None, &[DELETE_FILES.name], command, &[("name", name), ("project", &tools)]);

        // Assert
        assert_eq!(answer_of(&outcome), REFUSED_AS_OUTSIDE, "{command}");
        assert_eq!(open_question(&shell), NO_QUESTION, "{command}: a refused command asks nothing");
        assert_eq!(row(&shell, "Tools"), before, "{command}");
    }
}

/// Covers BUILDBASE-053, BUILDCONFIG-043, MCPOPTIONS-055 and MCPOPTIONS-059: however an agent reaches the action, here through the dialog New Project
/// Configuration, a project outside its folders gets no new name, and one of the commands on the way tells the agent why.
///
/// The hole when this was written: the dialog opened for the project outside, and its OK gave that project the configuration.
#[test]
fn new_configuration_confirm_when_an_agent_fills_the_dialog_for_a_project_outside_its_folders_should_change_nothing() {
    // Arrange
    let (files, shell) = shop_with_a_project_outside();
    let tools = path_text(&files, TOOLS);
    let before = row(&shell, "Tools");
    let steps: [(&'static str, Vec<(&str, &str)>); 5] = [
        ("build.configuration-manager", Vec::new()),
        ("build.manager-choose-project-configuration", vec![("project", &tools), ("name", "<New...>")]),
        ("build.new-configuration-set-name", vec![("value", "Staging")]),
        ("build.new-configuration-set-create-project-configurations", vec![("value", "false")]),
        ("build.new-configuration-confirm", Vec::new()),
    ];

    // Act
    let outcomes: Vec<CommandOutcome> = steps.iter().map(|(command, arguments)| run_as_agent(&shell, None, &[], command, arguments)).collect();

    // Assert
    assert_eq!(row(&shell, "Tools"), before, "the project outside was changed: {outcomes:?}");
    assert_eq!(has_unsaved_changes(&shell), json!(false), "{outcomes:?}");
    assert!(outcomes.iter().any(is_refused_as_outside), "no command told the agent why: {outcomes:?}");
}

/// Covers BUILDBASE-053, BUILDCONFIG-045, MCPOPTIONS-055 and MCPOPTIONS-059: however an agent reaches the action, here through the dialog Edit Project
/// Configurations, a name of a project outside its folders is not renamed, and one of the commands on the way tells the agent why.
///
/// The hole when this was written: the dialog opened for the project outside, and applying the new name renamed the project's configuration.
#[test]
fn edit_apply_rename_when_an_agent_renames_in_the_dialog_of_a_project_outside_its_folders_should_change_nothing() {
    // Arrange
    let (files, shell) = shop_with_a_project_outside();
    let tools = path_text(&files, TOOLS);
    let before = row(&shell, "Tools");
    let steps: [(&'static str, Vec<(&str, &str)>); 6] = [
        ("build.configuration-manager", Vec::new()),
        ("build.manager-choose-project-configuration", vec![("project", &tools), ("name", "<Edit...>")]),
        ("build.edit-select", vec![("name", "Release")]),
        ("build.edit-start-rename", Vec::new()),
        ("build.edit-set-name", vec![("value", "Final")]),
        ("build.edit-apply-rename", Vec::new()),
    ];

    // Act
    let outcomes: Vec<CommandOutcome> = steps.iter().map(|(command, arguments)| run_as_agent(&shell, None, &[], command, arguments)).collect();

    // Assert
    assert_eq!(row(&shell, "Tools"), before, "the project outside was changed: {outcomes:?}");
    assert_eq!(has_unsaved_changes(&shell), json!(false), "{outcomes:?}");
    assert!(outcomes.iter().any(is_refused_as_outside), "no command told the agent why: {outcomes:?}");
}

/// Covers BUILDBASE-053, BUILDCONFIG-050, BUILDCONFIG-052 and MCPOPTIONS-059: an agent that changes a configuration of each project and saves gets the
/// project files in its folders written, and the one outside neither changed nor written.
///
/// The hole when this was written: the project outside took the agent's configuration, and the agent's Save All wrote it into the project file outside its
/// folders.
#[test]
fn save_all_when_an_agent_changed_projects_inside_and_outside_its_folders_should_write_only_those_inside() {
    // Arrange
    let (files, shell) = shop_with_a_project_outside();
    let [app, tools, web] = [APP, TOOLS, WEB].map(|project| files.path(project));
    let tools_before = text_of(&tools);
    let created: Vec<CommandOutcome> = [&app, &tools, &web]
        .into_iter()
        .map(|project| {
            let arguments = [("name", "Staging"), ("project", &*project.to_string_lossy()), ("createInProjects", "false")];
            run_as_agent(&shell, None, &[], "build.create-configuration", &arguments)
        })
        .collect();

    // Act
    let saved = run_as_agent(&shell, None, &[], "file.save-all", &[]);

    // Assert
    let are_inside_written = shell
        .wait_until(|waiting| [&app, &web].into_iter().all(|project| text_of(project).contains("Staging")) && has_unsaved_changes(waiting) == json!(false));
    assert!(are_inside_written, "the project files in the agent's folders were not written: {created:?}, {saved:?}");
    assert_eq!(text_of(&tools), tools_before, "the project file outside the agent's folders was written");
    assert!(!has_configuration(&shell, "Tools", "Staging"), "the project outside the agent's folders was changed");
    assert_eq!(created.iter().map(answer_of).collect::<Vec<_>>(), ["Completed", REFUSED_AS_OUTSIDE, "Completed"]);
    assert!(matches!(saved, CommandOutcome::Started { .. }), "{saved:?}");
}

/// Covers BUILDCONFIG-050, BUILDCONFIG-052 and BUILDCONFIG-062: creating a configuration is harmless, so an agent without any permission changes a project
/// in the solution's folder and saves its project file, also while another project of the solution lies outside.
#[test]
fn save_all_when_an_agent_changed_a_project_in_its_folders_should_write_it() {
    // Arrange
    let (files, shell) = shop_with_a_project_outside();
    let [app, tools] = [APP, TOOLS].map(|project| files.path(project));
    let tools_before = text_of(&tools);
    let arguments = [("name", "Staging"), ("project", &*app.to_string_lossy()), ("createInProjects", "false")];
    let created = run_as_agent(&shell, None, &[], "build.create-configuration", &arguments);

    // Act
    let saved = run_as_agent(&shell, None, &[], "file.save-all", &[]);

    // Assert
    let is_written = shell.wait_until(|waiting| text_of(&app).contains("Staging") && has_unsaved_changes(waiting) == json!(false));
    assert_eq!(created, CommandOutcome::Completed);
    assert!(matches!(saved, CommandOutcome::Started { .. }), "{saved:?}");
    assert!(is_written, "the project file in the agent's folders was not written: {}", text_of(&app));
    assert_eq!(text_of(&tools), tools_before, "the project file that nothing changed was written");
}

/// Covers BUILDCONFIG-052, MCPOPTIONS-054 and MCPOPTIONS-059: unsaved changes of a project file count as those of a document, so an agent's Save All saves
/// the files in its folders, leaves out the project file outside that a person has changed, and its result names that file and says why. The person's change
/// stays unsaved.
///
/// The hole when this was written: the agent's Save All wrote the project file outside its folders and said nothing.
#[test]
fn save_all_when_an_agent_saves_what_a_person_changed_outside_its_folders_should_leave_that_file_out_and_name_it() {
    // Arrange
    let (files, shell) = shop_with_a_project_outside();
    let [app, tools, web] = [APP, TOOLS, WEB].map(|project| files.path(project));
    let tools_before = text_of(&tools);
    let created = [&app, &tools, &web].map(|project| add_staging_as_person(&shell, &project.to_string_lossy()));

    // Act
    let saved = run_as_agent(&shell, None, &[], "file.save-all", &[]);

    // Assert
    let are_inside_written = shell.wait_until(|_| [&app, &web].into_iter().all(|project| text_of(project).contains("Staging")));
    assert_eq!(created, [CommandOutcome::Completed, CommandOutcome::Completed, CommandOutcome::Completed]);
    assert!(are_inside_written, "the project files in the agent's folders were not written: {saved:?}");
    assert_eq!(text_of(&tools), tools_before, "the project file outside the agent's folders was written");
    assert!(
        matches!(&saved, CommandOutcome::Failed { message } if message.contains("Tools.csproj") && message.contains(OUTSIDE_REFUSAL)),
        "the result does not name the file that was left out and why: {saved:?}"
    );
    assert!(has_configuration(&shell, "Tools", "Staging"), "the person's change was lost");
    assert_eq!(has_unsaved_changes(&shell), json!(true), "the person's change still has to be saved");
}

/// Covers BUILD-020, BUILD-021, BUILDBASE-053 and MCPOPTIONS-059: the save before a build is done for whoever builds, so an agent with Run Programs does not
/// get a project file outside its folders written. That file cannot be saved, so the build does not start, and the agent is told why.
///
/// The hole when this was written: the build of the agent wrote the project file outside its folders and went on.
#[test]
fn build_solution_when_an_agent_builds_with_unsaved_changes_outside_its_folders_should_not_write_them_and_not_start() {
    // Arrange
    let (files, shell) = shop_with_a_project_outside();
    let tools = files.path(TOOLS);
    let tools_before = text_of(&tools);
    let created = add_staging_as_person(&shell, &tools.to_string_lossy());

    // Act
    let outcome = run_as_agent(&shell, None, &[RUN_PROGRAMS.name], "build.build-solution", &[]);

    // Assert
    let current = |waiting: &ConfigShell| waiting.state("build.status").get("current").cloned().unwrap_or_default();
    let has_ended = shell.wait_until(|waiting| {
        is_refused_as_outside(&outcome) || current(waiting).get("state") == Some(&json!("notStarted")) || text_of(&tools) != tools_before
    });
    let reason = current(&shell).get("reason").and_then(Value::as_str).unwrap_or_default().to_owned();
    assert_eq!(created, CommandOutcome::Completed);
    assert!(has_ended, "the build neither was refused nor ended as not started: {outcome:?}, {}", current(&shell));
    assert_eq!(text_of(&tools), tools_before, "the project file outside the agent's folders was written");
    assert_eq!(shell.state("build.status").get("isRunning"), Some(&json!(false)), "a build runs: {outcome:?}");
    assert!(is_refused_as_outside(&outcome) || reason.contains(OUTSIDE_REFUSAL), "the agent is not told why: {outcome:?}, reason: {reason}");
}

/// Covers MCPOPTIONS-054 and MCPOPTIONS-059, "it does not matter how the file was named": a project whose folder in the solution's folder is a link that
/// leads outside is a file outside, so an agent's Save All does not write it.
///
/// The hole when this was written: the agent's Save All wrote through the link into the folder outside.
#[test]
fn save_all_when_a_project_is_reached_through_a_link_that_leads_outside_should_not_write_it_for_an_agent() {
    // Arrange
    let files = SolutionOnDisk::new();
    let behind_the_link = files.write(TOOLS, PROJECT);
    files.link_folder("Shop/Linked", "Outside/Tools");
    let projects = [("App/App.csproj", PROJECT), ("Linked/Tools.csproj", PROJECT), ("Web/Web.csproj", PROJECT)];
    let shell = ConfigShell::with_folder(&files.solution_folder(), SOLUTION_WITH_A_LINKED_PROJECT, &projects, None);
    let [app, linked, web] = [APP, "Shop/Linked/Tools.csproj", WEB].map(|project| files.path(project));
    let before = text_of(&behind_the_link);
    let created = [&app, &linked, &web].map(|project| add_staging_as_person(&shell, &project.to_string_lossy()));

    // Act
    let saved = run_as_agent(&shell, None, &[], "file.save-all", &[]);

    // Assert
    let are_inside_written = shell.wait_until(|_| [&app, &web].into_iter().all(|project| text_of(project).contains("Staging")));
    assert_eq!(created, [CommandOutcome::Completed, CommandOutcome::Completed, CommandOutcome::Completed]);
    assert!(are_inside_written, "the project files in the agent's folders were not written: {saved:?}");
    assert_eq!(text_of(&behind_the_link), before, "the project file behind the link was written");
}

/// Covers BUILDCONFIG-050 and BUILDCONFIG-052, and BUILDBASE-054, "people are never asked": a person changes and saves the project files wherever they lie.
#[test]
fn save_all_when_a_person_changed_projects_inside_and_outside_the_solution_folder_should_write_both() {
    // Arrange
    let (files, shell) = shop_with_a_project_outside();
    let [app, tools] = [APP, TOOLS].map(|project| files.path(project));
    let created = [&app, &tools].map(|project| add_staging_as_person(&shell, &project.to_string_lossy()));

    // Act
    let saved = run_as_person(&shell, "file.save-all", &[]);

    // Assert
    let are_written = shell
        .wait_until(|waiting| [&app, &tools].into_iter().all(|project| text_of(project).contains("Staging")) && has_unsaved_changes(waiting) == json!(false));
    assert_eq!((created, saved), ([CommandOutcome::Completed, CommandOutcome::Completed], CommandOutcome::Completed));
    assert!(are_written, "app: {}\ntools: {}", text_of(&app), text_of(&tools));
}

/// Covers BUILDBASE-053 and MCPOPTIONS-059, "the folders passed on the command line": an agent whose connection was given the folder of the project beside
/// the solution changes that project and saves it, as it does with one in the solution's folder.
#[test]
fn save_all_when_the_agent_was_given_the_folder_of_the_project_should_write_it() {
    // Arrange
    let (files, shell) = shop_with_a_project_outside();
    let tools = files.path(TOOLS);
    let connection = AgentConnectionId::new(1);
    let given = FolderPlace::new(files.path("Outside")).follow();
    shell.context.update(|app| AgentFolders::give(app, connection, vec![given]));
    let arguments = [("name", "Staging"), ("project", &*tools.to_string_lossy()), ("createInProjects", "false")];
    let created = run_as_agent(&shell, Some(connection), &[], "build.create-configuration", &arguments);

    // Act
    let saved = run_as_agent(&shell, Some(connection), &[], "file.save-all", &[]);

    // Assert
    let is_written = shell.wait_until(|waiting| text_of(&tools).contains("Staging") && has_unsaved_changes(waiting) == json!(false));
    assert_eq!(created, CommandOutcome::Completed);
    assert!(matches!(saved, CommandOutcome::Started { .. }), "{saved:?}");
    assert!(is_written, "the project file in the folder that the agent was given was not written: {}", text_of(&tools));
}

/// Covers BUILDCONFIG-054 for the answer Save before the solution closes: whoever closes the solution, an agent that answers Save gets the changed project
/// file in its folders written and the one outside not. The solution stays open with that change, and the status bar names the file and says why. The agent
/// has Open Solutions, which that answer needs (RECENTSLN-012).
#[test]
fn answer_question_when_an_agent_answers_save_before_the_solution_closes_should_write_only_the_file_in_its_folders_and_keep_the_solution_open() {
    // Arrange
    let cases = [("a person closes the solution", false), ("the agent closes the solution", true)];

    for (case, is_closed_by_the_agent) in cases {
        let (files, shell) = shop_with_a_project_outside();
        shell.context.update(|app| {
            switch_mcp(app, true);
            switch_agent_permissions_on(app, &[OPEN_SOLUTIONS.name]);
        });
        let [app, tools] = [APP, TOOLS].map(|project| files.path(project));
        let tools_before = text_of(&tools);
        let created = [&app, &tools].map(|project| add_staging_as_person(&shell, &project.to_string_lossy()));
        let closing = if is_closed_by_the_agent {
            run_as_agent(&shell, None, &[OPEN_SOLUTIONS.name], "file.close-solution", &[])
        } else {
            run_as_person(&shell, "file.close-solution", &[])
        };
        let number = question_number(&shell);

        // Act
        let answered = run_as_agent(&shell, None, &[OPEN_SOLUTIONS.name], "window.answer-question", &[("question", &number), ("answer", "save")]);

        // Assert
        let has_ended =
            shell.wait_until(|waiting| text_of(&app).contains("Staging") && (status(waiting).contains(OUTSIDE_REFUSAL) || text_of(&tools) != tools_before));
        assert_eq!(created, [CommandOutcome::Completed, CommandOutcome::Completed], "{case}");
        assert!(matches!(closing, CommandOutcome::Asked { .. }), "{case}: {closing:?}");
        assert!(has_ended, "{case}: the save did not end: {answered:?}, status: {}, app: {}", status(&shell), text_of(&app));
        assert_eq!(text_of(&tools), tools_before, "{case}: the project file outside the agent's folders was written");
        assert!(status(&shell).contains("Tools.csproj") && !status(&shell).contains("App.csproj"), "{case}: status: {}", status(&shell));
        assert!(!shell.state("workspace.solution").is_null(), "{case}: the solution was closed with a file that was not saved");
        assert!(has_configuration(&shell, "Tools", "Staging"), "{case}: the person's change was lost");
        assert_eq!(has_unsaved_changes(&shell), json!(true), "{case}: the person's change still has to be saved");
    }
}

/// Covers BUILDCONFIG-052 and BUILDCONFIG-054, which limits agents only: a person who answers Save before the solution closes gets the changed project files
/// written wherever they lie, and the solution closes.
#[test]
fn answer_question_when_a_person_answers_save_before_the_solution_closes_should_write_both_files_and_close_the_solution() {
    // Arrange
    let (files, shell) = shop_with_a_project_outside();
    let [app, tools] = [APP, TOOLS].map(|project| files.path(project));
    let created = [&app, &tools].map(|project| add_staging_as_person(&shell, &project.to_string_lossy()));
    let closing = run_as_person(&shell, "file.close-solution", &[]);
    let number = question_number(&shell);

    // Act
    let answered = run_as_person(&shell, "window.answer-question", &[("question", &number), ("answer", "save")]);

    // Assert
    let is_closed = shell.wait_until(|waiting| waiting.state("workspace.solution").is_null());
    assert_eq!((created, answered), ([CommandOutcome::Completed, CommandOutcome::Completed], CommandOutcome::Completed));
    assert!(matches!(closing, CommandOutcome::Asked { .. }), "{closing:?}");
    assert!(is_closed, "the solution did not close, status: {}", status(&shell));
    assert!(text_of(&app).contains("Staging") && text_of(&tools).contains("Staging"), "app: {}\ntools: {}", text_of(&app), text_of(&tools));
}

/// Covers EXITING-005 and BUILDCONFIG-054 for the answer Save before Rustide exits: whoever wants to exit, an agent that answers Save gets the changed project
/// file in its folders written and the one outside not. Rustide stays open with that change, and the status bar names the file and says why.
#[test]
fn answer_question_when_an_agent_answers_save_before_rustide_exits_should_write_only_the_file_in_its_folders_and_keep_rustide_open() {
    for (case, is_wanted_by_the_agent) in [("a person exits", false), ("the agent exits", true)] {
        // Arrange
        let (files, shell) = shop_with_a_project_outside();
        let [app, tools] = [APP, TOOLS].map(|project| files.path(project));
        let tools_before = text_of(&tools);
        let created = [&app, &tools].map(|project| add_staging_as_person(&shell, &project.to_string_lossy()));
        let exiting =
            if is_wanted_by_the_agent { run_as_agent(&shell, None, &[EXIT_RUSTIDE.name], "file.exit", &[]) } else { run_as_person(&shell, "file.exit", &[]) };
        let number = question_number(&shell);

        // Act
        let answered = run_as_agent(&shell, None, &[EXIT_RUSTIDE.name], "window.answer-question", &[("question", &number), ("answer", "save")]);

        // Assert
        let has_ended =
            shell.wait_until(|waiting| text_of(&app).contains("Staging") && (status(waiting).contains(OUTSIDE_REFUSAL) || text_of(&tools) != tools_before));
        assert_eq!(created, [CommandOutcome::Completed, CommandOutcome::Completed], "{case}");
        assert!(matches!(exiting, CommandOutcome::Asked { .. }), "{case}: {exiting:?}");
        assert!(has_ended, "{case}: the save did not end: {answered:?}, status: {}, app: {}", status(&shell), text_of(&app));
        assert_eq!(text_of(&tools), tools_before, "{case}: the project file outside the agent's folders was written");
        assert!(status(&shell).contains("Tools.csproj") && !status(&shell).contains("App.csproj"), "{case}: status: {}", status(&shell));
        assert_eq!(shell.context.read(exit_progress), ExitProgress::Running, "{case}: Rustide exited with a file that was not saved");
        assert_eq!(has_unsaved_changes(&shell), json!(true), "{case}: the person's change still has to be saved");
    }
}

/// Covers EXITING-005 and BUILDCONFIG-052, with the real files: a person who answers Save before Rustide exits gets the changed project files written wherever
/// they lie, and Rustide exits after that. After Don't Save it exits and writes nothing.
#[test]
fn answer_question_when_a_person_exits_with_changed_project_files_should_write_them_only_after_save() {
    for answer in ["save", "dont-save"] {
        // Arrange
        let (files, shell) = shop_with_a_project_outside();
        let projects = [APP, TOOLS].map(|project| files.path(project));
        for project in &projects {
            add_staging_as_person(&shell, &project.to_string_lossy());
        }
        let exiting = run_as_person(&shell, "file.exit", &[]);
        let number = question_number(&shell);

        // Act
        run_as_person(&shell, "window.answer-question", &[("question", &number), ("answer", answer)]);

        // Assert
        let has_exited = shell.wait_until(|waiting| waiting.context.read(exit_progress) == ExitProgress::Ended);
        assert!(matches!(exiting, CommandOutcome::Asked { .. }), "{answer}: {exiting:?}");
        assert!(has_exited, "{answer}: Rustide did not exit, status: {}", status(&shell));
        assert_eq!(projects.each_ref().map(|project| text_of(project).contains("Staging")), [answer == "save"; 2], "{answer}");
    }
}

/// Covers BUILDCONFIG-065 and MCPOPTIONS-059 for a link: a project whose folder in the solution's folder is a link that leads outside lies outside, so an
/// agent is refused creating and renaming its names, with the sentence and the project file, and the project keeps its names.
///
/// The hole when this was written: the four commands went by the path in the solution only, so they ran and changed the names of the project behind the link.
#[test]
fn create_and_rename_when_an_agent_names_a_project_behind_a_link_that_leads_outside_should_be_refused_and_change_nothing() {
    // Arrange
    let (files, shell) = shop_with_a_linked_project("Outside/Tools");
    let tools = path_text(&files, LINKED_TOOLS);
    let cases: [(&'static str, Vec<(&str, &str)>); 4] = [
        ("build.create-configuration", vec![("name", "Staging"), ("project", &tools), ("createInProjects", "false")]),
        ("build.rename-configuration", vec![("oldName", "Release"), ("name", "Final"), ("project", &tools)]),
        ("build.create-platform", vec![("name", "ARM64"), ("project", &tools), ("createInProjects", "false")]),
        ("build.rename-platform", vec![("oldName", "x64"), ("name", "AMD64"), ("project", &tools)]),
    ];
    let mut seen = Vec::new();

    for (command, arguments) in &cases {
        let before = row(&shell, "Tools");

        // Act
        let outcome = run_as_agent(&shell, None, &[], command, arguments);

        let answer = if is_refused_naming_tools_only(&outcome) { REFUSED_AS_OUTSIDE.to_owned() } else { format!("{outcome:?}") };
        seen.push((*command, answer, if row(&shell, "Tools") == before { "nothing changed" } else { "the project changed" }));
    }

    // Assert
    let expected: Vec<_> = cases.iter().map(|(command, _)| (*command, REFUSED_AS_OUTSIDE.to_owned(), "nothing changed")).collect();
    assert_eq!(seen, expected);
    assert_eq!(has_unsaved_changes(&shell), json!(false), "a refused command leaves nothing to save");
}

/// Covers BUILDCONFIG-065 and MCPOPTIONS-059 for a link: an agent with Delete Files that removes a name of a project behind a link that leads outside is
/// refused with the sentence and the project file, gets no question, and the project keeps the name.
///
/// The hole when this was written: the agent got the question of BUILDCONFIG-046 for the project behind the link, as for one of its own.
#[test]
fn remove_when_an_agent_names_a_project_behind_a_link_that_leads_outside_should_be_refused_and_ask_nothing() {
    // Arrange
    let cases = [("build.remove-configuration", "Release"), ("build.remove-platform", "x64")];
    let mut seen = Vec::new();

    for (command, name) in cases {
        let (files, shell) = shop_with_a_linked_project("Outside/Tools");
        let tools = path_text(&files, LINKED_TOOLS);
        let before = row(&shell, "Tools");

        // Act
        let outcome = run_as_agent(&shell, None, &[DELETE_FILES.name], command, &[("name", name), ("project", &tools)]);

        let answer = if is_refused_naming_tools_only(&outcome) { REFUSED_AS_OUTSIDE.to_owned() } else { format!("{outcome:?}") };
        seen.push((command, answer, open_question(&shell), row(&shell, "Tools") == before));
    }

    // Assert
    assert_eq!(seen, cases.map(|(command, _)| (command, REFUSED_AS_OUTSIDE.to_owned(), NO_QUESTION, true)));
}

/// Covers BUILDCONFIG-065, "a command for the whole solution", for a link: when it would also change a project behind a link that leads outside, an agent is
/// refused it as a whole. The result names that project file only, no question opens, and neither the solution nor any project changes.
///
/// The hole when this was written: the names were created in the solution and in every project, the one behind the link included, and the removal asked.
#[test]
fn create_and_remove_when_an_agent_changes_every_project_and_one_is_behind_a_link_that_leads_outside_should_be_refused_as_a_whole() {
    // Arrange
    let cases: [(&'static str, [(&str, &str); 2]); 4] = [
        ("build.create-configuration", [("name", "Staging"), ("createInProjects", "true")]),
        ("build.create-platform", [("name", "ARM64"), ("createInProjects", "true")]),
        ("build.remove-configuration", [("name", "Release"), ("removeFromProjects", "true")]),
        ("build.remove-platform", [("name", "x64"), ("removeFromProjects", "true")]),
    ];
    let mut seen = Vec::new();

    for (command, arguments) in &cases {
        let (_files, shell) = shop_with_a_linked_project("Outside/Tools");
        let read = || ["App", "Tools", "Web"].map(|name| row(&shell, name)).into_iter().chain([shell.state("build.configurations")]).collect::<Vec<_>>();
        let before = read();

        // Act
        let outcome = run_as_agent(&shell, None, &[DELETE_FILES.name, OPEN_SOLUTIONS.name], command, arguments);

        let answer = if is_refused_naming_tools_only(&outcome) { REFUSED_AS_OUTSIDE.to_owned() } else { format!("{outcome:?}") };
        seen.push((*command, answer, open_question(&shell), if read() == before { "nothing changed" } else { "something changed" }));
    }

    // Assert
    let expected: Vec<_> = cases.iter().map(|(command, _)| (*command, REFUSED_AS_OUTSIDE.to_owned(), NO_QUESTION, "nothing changed")).collect();
    assert_eq!(seen, expected);
}

/// Covers BUILDCONFIG-065, which limits agents only: a person creates, renames and removes names of a project behind a link that leads outside.
#[test]
fn create_rename_and_remove_when_a_person_names_a_project_behind_a_link_that_leads_outside_should_change_it() {
    // Arrange
    let (files, shell) = shop_with_a_linked_project("Outside/Tools");
    let tools = path_text(&files, LINKED_TOOLS);

    // Act
    let created = add_staging_as_person(&shell, &tools);
    let renamed = run_as_person(&shell, "build.rename-configuration", &[("oldName", "Staging"), ("name", "Final"), ("project", &tools)]);
    let removing = run_as_person(&shell, "build.remove-configuration", &[("name", "Release"), ("project", &tools)]);
    let number = question_number(&shell);
    let removed = run_as_person(&shell, "window.answer-question", &[("question", &number), ("answer", "remove")]);

    // Assert
    assert!(matches!(removing, CommandOutcome::Asked { .. }), "{removing:?}");
    assert_eq!([created, renamed, removed], [CommandOutcome::Completed, CommandOutcome::Completed, CommandOutcome::Completed]);
    let names = ["Debug", "Release", "Staging", "Final"].map(|name| has_configuration(&shell, "Tools", name));
    assert_eq!(names, [true, false, false, true], "{}", row(&shell, "Tools"));
}

/// Covers BUILDCONFIG-065, "a link leading outside": where a link leads decides, not that there is one, so an agent changes a project behind a link that
/// leads to another folder of the solution's folder.
#[test]
fn create_when_an_agent_names_a_project_behind_a_link_that_stays_in_the_solution_folder_should_change_it() {
    // Arrange
    let (files, shell) = shop_with_a_linked_project("Shop/Shared");
    let tools = path_text(&files, LINKED_TOOLS);
    let arguments = [("name", "Staging"), ("project", tools.as_str()), ("createInProjects", "false")];

    // Act
    let created = run_as_agent(&shell, None, &[], "build.create-configuration", &arguments);

    // Assert
    assert_eq!(created, CommandOutcome::Completed);
    assert!(has_configuration(&shell, "Tools", "Staging"), "{}", row(&shell, "Tools"));
}

/// Covers BUILDCONFIG-066: an agent that answers Remove to a person's question about a project outside its folders is refused with the sentence and the project
/// file. Nothing is removed, the question stays open as it was, under its number, and the person's Remove to that number works.
///
/// The gap when this was written: the answer closed the question, and the person was asked again under a new number.
#[test]
fn answer_question_when_an_agent_answers_remove_for_a_project_outside_its_folders_should_fail_and_leave_the_same_question_open() {
    // Arrange
    let (files, shell) = shop_with_a_project_outside();
    let tools = path_text(&files, TOOLS);
    let asked = run_as_person(&shell, "build.remove-configuration", &[("name", "Release"), ("project", &tools)]);
    let number = question_number(&shell);
    let remove = [("question", number.as_str()), ("answer", "remove")];
    let read = || (shell.state("shell.question"), row(&shell, "Tools"));
    let before = read();

    // Act
    let by_the_agent = run_as_agent(&shell, None, &[DELETE_FILES.name], "window.answer-question", &remove);

    // Assert
    let after = read();
    let by_the_person = run_as_person(&shell, "window.answer-question", &remove);
    assert!(matches!(asked, CommandOutcome::Asked { .. }), "{asked:?}");
    assert_eq!(after, before, "the question or the project changed, and the agent was told: {by_the_agent:?}");
    assert!(is_refused_naming_tools_only(&by_the_agent), "the agent's answer did not fail with the reason: {by_the_agent:?}");
    assert_eq!(by_the_person, CommandOutcome::Completed, "the person's answer to the same number");
    assert!(!has_configuration(&shell, "Tools", "Release"), "the person's answer removed nothing");
}

/// Covers BUILD-072 and BUILDBASE-053: an agent that names a project outside its folders, by its path or by its name, hears the same as for one that there is
/// not, and nothing is built.
#[test]
fn build_project_when_an_agent_names_a_project_outside_its_folders_should_not_find_it() {
    // Arrange
    let (files, shell) = shop_with_a_project_outside();
    let tools = path_text(&files, TOOLS);

    for named in ["Tools", tools.as_str()] {
        // Act
        let outcomes = [named, "Nothing"].map(|project| run_as_agent(&shell, None, &[RUN_PROGRAMS.name], "build.build-project", &[("projects", project)]));

        // Assert
        let [outside, missing] = outcomes.map(|outcome| match outcome {
            CommandOutcome::Failed { message } => message,
            other => format!("{other:?}"),
        });
        assert!(missing.contains("no project \"Nothing\""), "{missing}");
        assert_eq!(outside, missing.replace("Nothing", named), "case: {named}");
        assert_eq!(shell.state("build.status").get("current"), Some(&Value::Null), "case: {named}");
    }
}
