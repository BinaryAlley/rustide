//! Integration tests for what the workbench keeps from an agent about new projects: the file in which Rustide remembers the last places and kinds, and the
//! command of the Solution Explorer that opens the dialog for a person (specs/shell/new-project.md, NEWPROJ-002, NEWPROJ-089, NEWPROJ-098, NEWPROJ-102 and
//! NEWPROJ-113; specs/options/mcp-page.md, MCPOPTIONS-054).

use std::{collections::BTreeSet, error::Error, fs, path::PathBuf};

use gpui::App;
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome, ParameterKind};
use rustide_user_interface::{CommandDispatcher, OPEN_SOLUTIONS, SettingsRegistry, StateRegistry};
use serde_json::Value;

use crate::{
    edit_shell::{EditShell, message_of},
    workbench::git_that_reads_nothing,
};

/// The file in which Rustide remembers the last places and kinds, in the folder of the settings, which is in the solution's folder here.
const REMEMBERED: &str = "settings/new-project.json";

/// A word that is only in that file.
const SECRET: &str = "Zanzibar";

/// The command of the menus of the Solution Explorer.
const ADD_NEW_PROJECT: &str = "solution-explorer.add-new-project";

/// What an agent is told about the folder of Rustide's settings.
const SETTINGS_REFUSAL: &str = "AI agents cannot change Rustide's own settings files.";

/// Who runs a command.
const AGENT: CommandOrigin = CommandOrigin::Agent(None);

/// Returns the workbench with a solution that names the file [`REMEMBERED`], which is there, and the path of that file.
///
/// # Errors
///
/// Returns why something could not be set up.
fn shell_with_the_file() -> Result<(EditShell, PathBuf), Box<dyn Error>> {
    let solution = format!("<Solution><Folder Name=\"/Docs/\"><File Path=\"{REMEMBERED}\" /></Folder></Solution>");
    let shell = EditShell::with_solution(&solution, git_that_reads_nothing())?;
    let folder = shell.folder().join("settings");
    let file = folder.join("new-project.json");
    fs::create_dir_all(&folder)?;
    fs::write(&file, format!("{{ \"locations\": [\"{SECRET}\"] }}"))?;
    shell.context.update(|app| SettingsRegistry::start(app, Some(folder)));
    shell.settle();
    Ok((shell, file))
}

/// Runs `work` for [`AGENT`] with every permission on when `is_allowed` says so, and with none otherwise.
fn for_an_agent<T>(shell: &EditShell, is_allowed: bool, work: impl FnOnce(&mut App) -> T) -> T {
    shell.context.update(|app| {
        let all = CommandDispatcher::permissions(app).iter().map(|permission| permission.name).collect();
        CommandDispatcher::run_with_permissions(app, AGENT, if is_allowed { all } else { BTreeSet::new() }, work)
    })
}

/// Runs the command `id` with `arguments` for an agent, and lets everything end that it started.
fn run_as_an_agent(shell: &EditShell, is_allowed: bool, id: CommandId, arguments: &CommandArguments) -> CommandOutcome {
    let outcome = for_an_agent(shell, is_allowed, |app| CommandDispatcher::run(id, arguments, app));
    shell.settle();
    outcome
}

/// Returns the states that have [`SECRET`] in them for an agent with every permission.
fn told_secrets(shell: &EditShell) -> Vec<&'static str> {
    for_an_agent(shell, true, |app| {
        let ids = StateRegistry::states(app).into_iter().map(|(id, _)| id);
        ids.filter(|id| StateRegistry::read(app, id).is_some_and(|state| state.to_string().contains(SECRET))).collect()
    })
}

/// Returns the keys of the rows of the Solution Explorer, after opening all that can be opened.
fn node_keys(shell: &EditShell) -> Vec<String> {
    let keys = || {
        let rows = shell.state("solution-explorer.tree").get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
        rows.iter().filter_map(|row| row.get("key")?.as_str().map(str::to_owned)).collect::<Vec<_>>()
    };
    for key in keys() {
        shell.run("solution-explorer.expand-node", &[("node", &key)]);
    }
    keys()
}

/// Returns whether the parameter `name` of the kind `kind` can name a file, a folder or a row that stands for one.
fn names_a_place(name: &str, kind: ParameterKind) -> bool {
    let word = name.to_lowercase();
    kind == ParameterKind::Path || ["path", "file", "folder", "location", "directory", "node"].iter().any(|part| word.contains(part))
}

/// Covers NEWPROJ-113 and MCPOPTIONS-054: every command that can name a place gets the file, its folder and its row from an agent with every permission, also a
/// command that is added later. None shows what is in the file, changes it or takes it away. A person can open it.
#[test]
fn run_when_an_agent_names_the_file_of_the_last_choices_should_neither_show_nor_change_it() {
    // Arrange
    let (shell, file) = shell_with_the_file().expect("the workbench opens");
    let folder = shell.folder().join("settings");
    let text = fs::read_to_string(&file).expect("the file is there");
    let row = node_keys(&shell).into_iter().find(|key| key.ends_with("new-project.json")).expect("the solution shows the file");
    let commands = shell.context.read(|app| {
        let all = CommandDispatcher::commands(app).into_iter();
        all.filter(|command| CommandDispatcher::is_implemented(app, command.id)).collect::<Vec<_>>()
    });
    let mut refused = BTreeSet::new();
    let mut problems = Vec::new();

    for command in commands {
        for place in command.parameters.iter().filter(|parameter| names_a_place(parameter.name, parameter.kind)) {
            for named in [file.to_string_lossy().into_owned(), folder.to_string_lossy().into_owned(), row.clone()] {
                let others =
                    command.parameters.iter().filter(|other| other.name != place.name && (other.is_required || ["kind", "name"].contains(&other.name)));
                let arguments = others.fold(CommandArguments::default().with(place.name, named.as_str()), |arguments, other| {
                    let is_place = names_a_place(other.name, other.kind);
                    arguments.with(other.name, if is_place { shell.folder().join("Copy.json").to_string_lossy().into_owned() } else { "1".to_owned() })
                });

                // Act
                let outcome = run_as_an_agent(&shell, true, command.id, &arguments);
                if let CommandOutcome::Asked { question } = outcome {
                    shell.run("window.answer-question", &[("question", &question.to_string()), ("answer", "cancel")]);
                }
                if message_of(&outcome).contains(SETTINGS_REFUSAL) {
                    refused.insert(command.id.as_str());
                }

                // Assert
                let is_there = fs::read_to_string(&file).is_ok_and(|now| now == text);
                let told = told_secrets(&shell);
                if !is_there || !told.is_empty() || message_of(&outcome).contains(SECRET) {
                    problems.push(format!("{} with {} as {named}: {outcome:?}, unchanged: {is_there}, told in {told:?}", command.id, place.name));
                    fs::create_dir_all(&folder).expect("the folder can be made");
                    fs::write(&file, &text).expect("the file can be written");
                    shell.run("window.close-document", &[("path", &file.to_string_lossy())]);
                }
            }
        }
    }
    assert!(refused.contains("file.open-file") && refused.len() > 1, "commands reach the file and are refused: {refused:?}");
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    assert_eq!(shell.run("file.open-file", &[("path", &file.to_string_lossy())]), CommandOutcome::Completed, "a person can open it");
}

/// Covers NEWPROJ-002, NEWPROJ-089 and NEWPROJ-098: the command of the Solution Explorer needs Open Solutions from an agent, and with it opens no dialog but
/// says that the kind is missing, on the solution and on a solution folder.
#[test]
fn add_new_project_when_an_agent_runs_it_should_need_open_solutions_and_open_no_dialog() {
    // Arrange
    let (shell, _) = shell_with_the_file().expect("the workbench opens");
    let rows = node_keys(&shell);
    let docs = rows.iter().find(|key| key.contains("Docs") && !key.contains("json")).expect("the solution folder has a row");
    shell.run("solution-explorer.select-node", &[("node", &rows[0])]);
    let on_each =
        [CommandArguments::default(), CommandArguments::default().with("node", rows[0].as_str()), CommandArguments::default().with("node", docs.as_str())];

    for arguments in on_each {
        // Act
        let without = run_as_an_agent(&shell, false, CommandId::new(ADD_NEW_PROJECT), &arguments);
        let with = run_as_an_agent(&shell, true, CommandId::new(ADD_NEW_PROJECT), &arguments);

        // Assert
        assert!(message_of(&without).contains(OPEN_SOLUTIONS.name), "case: {arguments:?}: {}", message_of(&without));
        assert!(message_of(&with).contains("kind"), "case: {arguments:?}: {}", message_of(&with));
        assert_eq!(shell.state("new-project.dialog"), Value::Null, "case: {arguments:?}");
    }
}
