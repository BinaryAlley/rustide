//! Behavior tests for what the build configurations do for an agent, a project outside the folders that the agent may use and the rest of the solution
//! (specs/build/configurations.md, BUILDCONFIG-054, BUILDCONFIG-065 and BUILDCONFIG-066; specs/build/building.md, BUILD-024).

use std::{collections::BTreeSet, fs, path::Path};

use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_user_interface::{
    CommandDispatcher, DELETE_FILES, OPEN_SOLUTIONS, RUN_PROGRAMS, StatusMessage,
    fixtures::{switch_agent_permissions_on, switch_mcp},
};
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::config_shell::{ConfigShell, PROJECT};

/// What an agent is told about a file in none of the folders it may use (MCPOPTIONS-059).
const OUTSIDE_REFUSAL: &str = "This did not run. The file is outside the folders AI agents may use.";

/// An agent with no folders but those of the open solution.
const AGENT: CommandOrigin = CommandOrigin::Agent(None);

/// A person.
const PERSON: CommandOrigin = CommandOrigin::User;

/// The project App, in the solution's folder, as [`SolutionOnDisk::path`] takes it.
const APP: &str = "Shop/App/App.csproj";

/// The project Tools, in a folder beside the solution's, as [`SolutionOnDisk::path`] takes it.
const TOOLS: &str = "Outside/Tools/Tools.csproj";

/// The solution with App in its folder and Tools in a folder beside the solution's.
const SOLUTION_WITH_A_PROJECT_OUTSIDE: &str = "<Solution>\n  <Configurations>\n    <BuildType Name=\"Debug\" />\n    <BuildType Name=\"Release\" />\n    \
    <Platform Name=\"Any CPU\" />\n    <Platform Name=\"x64\" />\n  </Configurations>\n  <Project Path=\"App/App.csproj\" />\n  \
    <Project Path=\"../Outside/Tools/Tools.csproj\" />\n</Solution>\n";

/// A command on the way to a button of a dialog, with its name-and-value pairs.
type Step = (&'static str, &'static [(&'static str, &'static str)]);

/// Opens the solution `Shop` with the project App in its folder and the project Tools in the folder `Outside` beside it. The files are removed with the
/// first value.
fn shop_with_a_project_outside() -> (SolutionOnDisk, ConfigShell) {
    let files = SolutionOnDisk::new();
    let tools = files.path(TOOLS).to_string_lossy().into_owned();
    let projects = [("App/App.csproj", PROJECT), (tools.as_str(), PROJECT)];
    let shell = ConfigShell::with_folder(&files.solution_folder(), SOLUTION_WITH_A_PROJECT_OUTSIDE, &projects, None);
    (files, shell)
}

/// Opens the solution `Shop` with the project App in its folder and the project Tools in the folder `Linked` of it, which is a link to a folder outside. The
/// files are removed with the first value.
fn shop_with_a_project_behind_a_link() -> (SolutionOnDisk, ConfigShell) {
    let files = SolutionOnDisk::new();
    files.write(TOOLS, PROJECT);
    files.link_folder("Shop/Linked", "Outside/Tools");
    let solution = SOLUTION_WITH_A_PROJECT_OUTSIDE.replace("../Outside/Tools/Tools.csproj", "Linked/Tools.csproj");
    let shell = ConfigShell::with_folder(&files.solution_folder(), &solution, &[("App/App.csproj", PROJECT), ("Linked/Tools.csproj", PROJECT)], None);
    (files, shell)
}

/// Runs the command `id` with the name-and-value pairs `pairs` for `origin`, an agent for whom exactly the permissions called `names_on` are on or a person,
/// and lets what it started settle.
fn run_for(shell: &ConfigShell, origin: CommandOrigin, names_on: &[&'static str], id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
    let arguments = pairs.iter().fold(CommandArguments::default(), |given, (name, value)| given.with(*name, *value));
    let names_on: BTreeSet<&'static str> = names_on.iter().copied().collect();
    let outcome = shell.context.update(|app| {
        CommandDispatcher::run_with_permissions(app, origin, names_on, |origin_app| CommandDispatcher::run(CommandId::new(id), &arguments, origin_app))
    });
    shell.context.run_until_parked();
    outcome
}

/// Gives `answer` to the open question for `origin`, an agent with Delete Files on or a person.
fn answer_for(shell: &ConfigShell, origin: CommandOrigin, answer: &str) -> CommandOutcome {
    let number = question_number(shell).map_or_default(|number| number.to_string());
    run_for(shell, origin, &[DELETE_FILES.name], "window.answer-question", &[("question", &number), ("answer", answer)])
}

/// Adds the configuration Staging to the project at `project`, and to nothing else, as a person does.
fn add_staging_as_a_person(shell: &ConfigShell, project: &Path) -> CommandOutcome {
    let arguments = [("name", "Staging"), ("project", &*project.to_string_lossy()), ("createInProjects", "false")];
    run_for(shell, PERSON, &[], "build.create-configuration", &arguments)
}

/// Returns the text of the file at `path`, or an empty one when it cannot be read.
fn text_of(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_default()
}

/// Returns whether `outcome` tells an agent that the file called `file_name` is in none of its folders.
fn is_refused_naming(outcome: &CommandOutcome, file_name: &str) -> bool {
    matches!(outcome, CommandOutcome::Failed { message } if message.contains(OUTSIDE_REFUSAL) && message.contains(file_name))
}

/// Returns the rows of the projects in the state `build.configuration-manager`.
fn rows(shell: &ConfigShell) -> Value {
    shell.state("build.configuration-manager").get("rows").cloned().unwrap_or_default()
}

/// Returns the configurations of the project `name`, as the state `build.configuration-manager` tells them.
fn configurations_of(shell: &ConfigShell, name: &str) -> Vec<String> {
    let all = rows(shell);
    let row = all.as_array().and_then(|rows| rows.iter().find(|row| row.get("name") == Some(&json!(name))));
    let names = row.and_then(|row| row.get("configurations")).and_then(Value::as_array);
    names.into_iter().flatten().filter_map(|configuration| configuration.as_str().map(str::to_owned)).collect()
}

/// Returns the number of the open question, or `None` when none is open.
fn question_number(shell: &ConfigShell) -> Option<u64> {
    shell.state("shell.question").get("id")?.as_u64()
}

/// Returns the text of the status bar.
fn status(shell: &ConfigShell) -> String {
    shell.context.read(|app| StatusMessage::text(app).to_string())
}

/// Covers BUILDCONFIG-065: a command for the whole solution that would also change a project outside the agent's folders is refused as a whole. It names the
/// file of that project and no other, and neither the solution nor the project in the agent's folders changes.
#[test]
fn create_when_an_agent_creates_a_name_in_every_project_and_one_lies_outside_its_folders_should_be_refused_as_a_whole() {
    // Arrange
    let (_files, shell) = shop_with_a_project_outside();
    let read = |read_shell: &ConfigShell| (rows(read_shell), read_shell.state("build.configurations"));
    let before = read(&shell);
    let cases = [("build.create-configuration", "Staging"), ("build.create-platform", "ARM64")];

    // Act
    let outcomes = cases.map(|(command, name)| run_for(&shell, AGENT, &[OPEN_SOLUTIONS.name], command, &[("name", name), ("createInProjects", "true")]));

    // Assert
    assert!(outcomes.iter().all(|outcome| is_refused_naming(outcome, "Tools.csproj")), "{outcomes:?}");
    assert!(!outcomes.iter().any(|outcome| is_refused_naming(outcome, "App.csproj")), "a file in the agent's folders is named: {outcomes:?}");
    assert_eq!(read(&shell), before);
}

/// Covers BUILDCONFIG-065: taking a removed name of the solution out of the projects too would change the project outside, so an agent is refused that and
/// gets no question. Without that option only the solution file changes, and the agent is asked as for any removal.
#[test]
fn remove_when_an_agent_removes_a_name_of_the_solution_should_be_refused_only_where_a_project_outside_its_folders_would_change() {
    // Arrange
    let (_files, shell) = shop_with_a_project_outside();
    let before = rows(&shell);
    let remove = |from_projects: &str| {
        let arguments = [("name", "Release"), ("removeFromProjects", from_projects)];
        run_for(&shell, AGENT, &[DELETE_FILES.name], "build.remove-configuration", &arguments)
    };

    // Act
    let from_projects = remove("true");
    let question_after_the_refusal = question_number(&shell);
    let from_the_solution = remove("false");

    // Assert
    assert!(is_refused_naming(&from_projects, "Tools.csproj"), "{from_projects:?}");
    assert_eq!(question_after_the_refusal, None, "a refused command asks nothing");
    assert!(matches!(from_the_solution, CommandOutcome::Asked { .. }), "{from_the_solution:?}");
    assert_eq!(rows(&shell), before, "nothing is removed before the answer");
}

/// Covers BUILDCONFIG-065: what a project is built as in a solution pair is written to the solution file only, so an agent sets it for the project outside
/// its folders too and saves it, and the project file is not written.
#[test]
fn set_project_context_when_an_agent_names_a_project_outside_its_folders_should_change_and_save_the_solution_file_only() {
    // Arrange
    let (files, shell) = shop_with_a_project_outside();
    let (solution, tools) = (shell.path_of("Shop.slnx"), files.path(TOOLS));
    let (solution_before, tools_before) = (text_of(&solution), text_of(&tools));
    let arguments = [("project", &*tools.to_string_lossy()), ("configuration", "Release"), ("platform", "x64"), ("build", "false")];

    // Act
    let set = run_for(&shell, AGENT, &[], "build.set-project-context", &arguments);
    let saved = run_for(&shell, AGENT, &[], "file.save-all", &[]);

    // Assert
    let has_unsaved_changes = |waiting: &ConfigShell| waiting.state("build.configurations").get("hasUnsavedChanges").cloned();
    let is_saved = shell.wait_until(|waiting| text_of(&solution) != solution_before && has_unsaved_changes(waiting) == Some(json!(false)));
    assert_eq!(set, CommandOutcome::Completed);
    assert!(matches!(saved, CommandOutcome::Started { .. }), "{saved:?}");
    assert!(is_saved, "the solution file was not written: {}", text_of(&solution));
    assert_eq!(text_of(&tools), tools_before, "the project file outside the agent's folders was written");
}

/// Covers BUILDCONFIG-065, "also in a dialog that a person opened, which then stays open as it was": an agent that presses OK in the dialog which a person
/// filled in for the project outside is refused, and the person's OK still works afterwards.
#[test]
fn new_configuration_confirm_when_an_agent_confirms_the_dialog_of_a_person_for_a_project_outside_its_folders_should_leave_the_dialog_open() {
    // Arrange
    let (files, shell) = shop_with_a_project_outside();
    let tools = files.path(TOOLS).to_string_lossy().into_owned();
    let steps: [(&'static str, Vec<(&str, &str)>); 3] = [
        ("build.configuration-manager", Vec::new()),
        ("build.manager-choose-project-configuration", vec![("project", &tools), ("name", "<New...>")]),
        ("build.new-configuration-set-name", vec![("value", "Staging")]),
    ];
    let opened: Vec<CommandOutcome> = steps.iter().map(|(command, arguments)| run_for(&shell, PERSON, &[], command, arguments)).collect();
    let dialog = |read_shell: &ConfigShell| read_shell.state("build.configuration-manager").get("newConfiguration").cloned().unwrap_or_default();
    let dialog_before = dialog(&shell);

    // Act
    let by_the_agent = run_for(&shell, AGENT, &[OPEN_SOLUTIONS.name], "build.new-configuration-confirm", &[]);

    // Assert
    let (dialog_after_the_agent, names_after_the_agent) = (dialog(&shell), configurations_of(&shell, "Tools"));
    let by_the_person = run_for(&shell, PERSON, &[], "build.new-configuration-confirm", &[]);
    assert_eq!(opened, [CommandOutcome::Completed, CommandOutcome::Completed, CommandOutcome::Completed]);
    assert!(is_refused_naming(&by_the_agent, "Tools.csproj"), "{by_the_agent:?}");
    assert_eq!((dialog_after_the_agent.is_object(), &dialog_after_the_agent), (true, &dialog_before), "the dialog of the person changed");
    assert_eq!(names_after_the_agent, ["Debug", "Release"]);
    assert_eq!(by_the_person, CommandOutcome::Completed);
    assert_eq!(configurations_of(&shell, "Tools"), ["Debug", "Release", "Staging"], "the person is not limited");
}

/// Covers BUILDCONFIG-065 for Remove in the Edit dialog: an agent with Delete Files that presses it in the dialog of the project outside its folders is
/// refused and gets no question.
#[test]
fn edit_remove_when_an_agent_removes_in_the_dialog_of_a_project_outside_its_folders_should_be_refused_and_ask_nothing() {
    // Arrange
    let (files, shell) = shop_with_a_project_outside();
    let tools = files.path(TOOLS).to_string_lossy().into_owned();
    let steps: [(&'static str, Vec<(&str, &str)>); 3] = [
        ("build.configuration-manager", Vec::new()),
        ("build.manager-choose-project-configuration", vec![("project", &tools), ("name", "<Edit...>")]),
        ("build.edit-select", vec![("name", "Release")]),
    ];
    let opened: Vec<CommandOutcome> = steps.iter().map(|(command, arguments)| run_for(&shell, PERSON, &[], command, arguments)).collect();

    // Act
    let removed = run_for(&shell, AGENT, &[DELETE_FILES.name], "build.edit-remove", &[]);

    // Assert
    assert_eq!(opened, [CommandOutcome::Completed, CommandOutcome::Completed, CommandOutcome::Completed]);
    assert!(is_refused_naming(&removed, "Tools.csproj"), "{removed:?}");
    assert_eq!(question_number(&shell), None, "a refused command asks nothing");
    assert_eq!(configurations_of(&shell, "Tools"), ["Debug", "Release"]);
}

/// Covers BUILDCONFIG-065 for the dialogs and a link: OK in the New dialogs, and Rename and Remove in the Edit dialogs, are refused to an agent for a project
/// behind a link that leads outside. No question opens, the project keeps its names, and the dialog that a person filled in stays open as it was, so that the
/// person can still press the button.
#[test]
fn confirm_rename_and_remove_when_an_agent_uses_the_dialogs_of_a_project_behind_a_link_should_be_refused_and_leave_them_as_they_were() {
    // Arrange
    let configurations = "build.manager-choose-project-configuration";
    let platforms = "build.manager-choose-project-platform";
    let set_new_configuration: [Step; 1] = [("build.new-configuration-set-name", &[("value", "Final")])];
    let set_new_platform: [Step; 1] = [("build.new-platform-set-name", &[("value", "Final")])];
    let select_release: [Step; 1] = [("build.edit-select", &[("name", "Release")])];
    let select_x64: [Step; 1] = [("build.edit-select", &[("name", "x64")])];
    let [start_rename, set_name]: [Step; 2] = [("build.edit-start-rename", &[]), ("build.edit-set-name", &[("value", "Final")])];
    let rename_release = [select_release[0], start_rename, set_name];
    let rename_x64 = [select_x64[0], start_rename, set_name];
    let cases: [(&'static str, &str, &[Step], &'static str); 6] = [
        (configurations, "<New...>", &set_new_configuration, "build.new-configuration-confirm"),
        (platforms, "<New...>", &set_new_platform, "build.new-platform-confirm"),
        (configurations, "<Edit...>", &rename_release, "build.edit-apply-rename"),
        (platforms, "<Edit...>", &rename_x64, "build.edit-apply-rename"),
        (configurations, "<Edit...>", &select_release, "build.edit-remove"),
        (platforms, "<Edit...>", &select_x64, "build.edit-remove"),
    ];

    for (choose, row, steps, press) in cases {
        let (_files, shell) = shop_with_a_project_behind_a_link();
        let tools = shell.path_of("Linked/Tools.csproj").to_string_lossy().into_owned();
        let mut opened =
            vec![run_for(&shell, PERSON, &[], "build.configuration-manager", &[]), run_for(&shell, PERSON, &[], choose, &[("project", &tools), ("name", row)])];
        opened.extend(steps.iter().map(|(command, pairs)| run_for(&shell, PERSON, &[], command, pairs)));
        let before = shell.state("build.configuration-manager");

        // Act
        let by_the_agent = run_for(&shell, AGENT, &[DELETE_FILES.name, OPEN_SOLUTIONS.name], press, &[]);

        // Assert
        let after = (question_number(&shell), shell.state("build.configuration-manager"));
        let by_the_person = run_for(&shell, PERSON, &[], press, &[]);
        assert!(opened.iter().all(|outcome| *outcome == CommandOutcome::Completed), "{choose}, {press}: {opened:?}");
        assert!(is_refused_naming(&by_the_agent, "Tools.csproj"), "{choose}, {press}: {by_the_agent:?}");
        assert_eq!(after, (None, before), "{choose}, {press}: a question opened, or the dialog or the project changed");
        assert!(matches!(by_the_person, CommandOutcome::Completed | CommandOutcome::Asked { .. }), "{choose}, {press}: {by_the_person:?}");
    }
}

/// Covers BUILDCONFIG-066 and QUESTION-022: the check of an agent's answer is about its folders only. When the name in the question is gone meanwhile, no
/// answer is right any more: the question closes, nothing is removed, and the status bar says why.
#[test]
fn answer_question_when_the_name_is_gone_meanwhile_should_close_the_question_and_say_why_nothing_was_removed() {
    // Arrange
    let (files, shell) = shop_with_a_project_outside();
    let tools = files.path(TOOLS).to_string_lossy().into_owned();
    let asked = run_for(&shell, PERSON, &[], "build.remove-configuration", &[("name", "Release"), ("project", &tools)]);
    let renamed = run_for(&shell, PERSON, &[], "build.rename-configuration", &[("oldName", "Release"), ("name", "Final"), ("project", &tools)]);

    // Act
    let answered = answer_for(&shell, AGENT, "remove");

    // Assert
    assert!(matches!(asked, CommandOutcome::Asked { .. }), "{asked:?}");
    assert_eq!((renamed, answered), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert_eq!(question_number(&shell), None, "the question that is no longer true stayed open");
    assert_eq!(configurations_of(&shell, "Tools"), ["Debug", "Final"]);
    assert!(status(&shell).contains("Release"), "{}", status(&shell));
}

/// Covers BUILDCONFIG-054: a file that the save of an agent wrote no longer counts as changed although another one was left out. So the question before the
/// solution closes names only the file that was left out, and the answer Save of a person writes it.
#[test]
fn save_all_when_an_agent_left_out_a_file_outside_its_folders_should_keep_only_that_file_changed() {
    // Arrange
    let (files, shell) = shop_with_a_project_outside();
    let [app, tools] = [APP, TOOLS].map(|project| files.path(project));
    let created = [&app, &tools].map(|project| add_staging_as_a_person(&shell, project));

    // Act
    let saved = run_for(&shell, AGENT, &[], "file.save-all", &[]);

    // Assert
    let has_ended = shell.wait_until(|waiting| text_of(&app).contains("Staging") && status(waiting).contains("could not be saved"));
    let closing = run_for(&shell, PERSON, &[], "file.close-solution", &[]);
    let question = shell.state("shell.question");
    let items: Vec<&str> = question.get("items").and_then(Value::as_array).into_iter().flatten().filter_map(|item| item.get("text")?.as_str()).collect();
    let by_the_person = answer_for(&shell, PERSON, "save");
    let is_written = shell.wait_until(|waiting| text_of(&tools).contains("Staging") && waiting.state("workspace.solution").is_null());
    assert_eq!(created, [CommandOutcome::Completed, CommandOutcome::Completed]);
    assert!(is_refused_naming(&saved, "Tools.csproj") && has_ended, "{saved:?}, status: {}", status(&shell));
    assert!(matches!(closing, CommandOutcome::Asked { .. }), "{closing:?}");
    assert_eq!(items, ["Tools.csproj"], "the files that the agent saved still count as changed");
    assert_eq!(by_the_person, CommandOutcome::Completed);
    assert!(is_written, "the answer of the person did not save the file and close the solution: {}", text_of(&tools));
}

/// Covers BUILDCONFIG-054 for the answer Save before the solution closes: an agent that gives it to the question of a person saves as itself, so the project
/// file outside its folders is not written, the status bar names it, and the solution stays open with the change. The agent has Open Solutions, which that
/// answer needs (RECENTSLN-012).
#[test]
fn answer_question_when_an_agent_answers_save_before_the_solution_closes_should_not_write_a_file_outside_its_folders() {
    // Arrange
    let (files, shell) = shop_with_a_project_outside();
    let tools = files.path(TOOLS);
    let tools_before = text_of(&tools);
    let created = add_staging_as_a_person(&shell, &tools);
    let closing = run_for(&shell, PERSON, &[], "file.close-solution", &[]);
    shell.context.update(|app| {
        switch_mcp(app, true);
        switch_agent_permissions_on(app, &[OPEN_SOLUTIONS.name]);
    });
    let number = question_number(&shell).map_or_default(|number| number.to_string());

    // Act
    let by_the_agent = run_for(&shell, AGENT, &[OPEN_SOLUTIONS.name], "window.answer-question", &[("question", &number), ("answer", "save")]);

    // Assert
    let has_ended = shell.wait_until(|waiting| status(waiting).contains(OUTSIDE_REFUSAL) || text_of(&tools) != tools_before);
    assert_eq!(created, CommandOutcome::Completed);
    assert!(matches!(closing, CommandOutcome::Asked { .. }), "{closing:?}");
    assert!(has_ended, "the save neither ended nor wrote the file: {by_the_agent:?}, status: {}", status(&shell));
    assert_eq!(text_of(&tools), tools_before, "the project file outside the agent's folders was written");
    assert!(status(&shell).contains("Tools.csproj") && status(&shell).contains(OUTSIDE_REFUSAL), "{}", status(&shell));
    assert!(!shell.state("workspace.solution").is_null(), "the solution was closed with a file that was not saved");
    assert_eq!(configurations_of(&shell, "Tools"), ["Debug", "Release", "Staging"], "the change of the person was lost");
}

/// Covers BUILD-024: before the build of an agent the changed files in its folders are saved all the same and the one outside is not, and the reason why the
/// build did not start names that file.
#[test]
fn build_solution_when_an_agent_builds_with_unsaved_changes_inside_and_outside_its_folders_should_save_those_inside_and_name_the_other() {
    // Arrange
    let (files, shell) = shop_with_a_project_outside();
    let [app, tools] = [APP, TOOLS].map(|project| files.path(project));
    let tools_before = text_of(&tools);
    let created = [&app, &tools].map(|project| add_staging_as_a_person(&shell, project));

    // Act
    let outcome = run_for(&shell, AGENT, &[RUN_PROGRAMS.name], "build.build-solution", &[]);

    // Assert
    let current = |waiting: &ConfigShell| waiting.state("build.status").get("current").cloned().unwrap_or_default();
    let has_ended = shell.wait_until(|waiting| current(waiting).get("state") == Some(&json!("notStarted")) || text_of(&tools) != tools_before);
    let reason = current(&shell).get("reason").and_then(Value::as_str).unwrap_or_default().to_owned();
    assert_eq!(created, [CommandOutcome::Completed, CommandOutcome::Completed]);
    assert!(has_ended, "the build did not end as not started: {outcome:?}, {}", current(&shell));
    assert!(reason.contains("Tools.csproj") && reason.contains(OUTSIDE_REFUSAL), "the reason does not name the file: {reason}");
    assert!(text_of(&app).contains("Staging"), "the project file in the agent's folders was not saved");
    assert_eq!(text_of(&tools), tools_before, "the project file outside the agent's folders was written");
    assert_eq!(shell.state("build.status").get("isRunning"), Some(&json!(false)), "a build runs: {outcome:?}");
}
