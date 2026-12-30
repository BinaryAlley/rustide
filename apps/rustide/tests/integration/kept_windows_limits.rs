//! Hostile-input tests for what comes back in the windows with a solution in the real program (specs/shell/solution-folder-state.md, SOLSTATE-016, SOLSTATE-019
//! and SOLSTATE-040 to SOLSTATE-046): files that somebody has filled with nonsense or with the names of other places, and agents that open and close the
//! solution.

use std::{error::Error, fs, path::Path};

use rustide_automation::{AutomationRequest, AutomationResponse, RunOutcome};
use rustide_commands::CommandOutcome;
use rustide_user_interface::exit_rustide;
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::{
    mcp_shell::{Agent, McpShell, settings_with, text},
    workbench::{open_solution_as_a_person, tree_row_key, wait_until_loaded},
};

/// The windows that take part, as their files are called.
const WINDOWS: [&str; 5] = ["solution-explorer", "git-changes", "test-explorer", "bookmarks", "breakpoints"];

/// The states that say what these windows show, and which documents are open.
const STATES: [&str; 6] = ["solution-explorer.tree", "git.changes", "test-explorer.window", "bookmarks.window", "breakpoints.window", "shell.documents"];

/// The tree.
const TREE: &str = "solution-explorer.tree";

/// The command that expands a node.
const EXPAND_NODE: &str = "solution-explorer.expand-node";

/// The command that selects a node.
const SELECT_NODE: &str = "solution-explorer.select-node";

/// The folder of the windows' files, for [`SolutionOnDisk`].
const FOLDER: &str = "Shop/.rt/Shop.slnx/windows";

/// The file with the regions, for [`SolutionOnDisk`].
const REGIONS: &str = "Shop/.rt/Shop.slnx/regions.json";

/// A word in every name that the tests put into the files, which is in no sentence of Rustide.
const TELLING: &str = "Zebra";

/// Writes the solution `Shop` with a solution folder that holds one file, and a place outside of it with a file.
fn solution() -> SolutionOnDisk {
    let mut files = SolutionOnDisk::new();
    files.add_solution_item("Shop/readme.md");
    files.write("Shop/readme.md", "read me\n");
    files.write("Quarry/Zebra/Zebra.cs", "#region Zebra\nclass Zebra;\n#endregion\n");
    files.write("Quarry/Zebra/Zebra.csproj", "<Project />");
    files.link_folder("Shop/leads-out", "Quarry/Zebra");
    drop(files.load());
    files
}

/// Starts the app, which remembers things with the key of `files` and lets agents open solutions.
///
/// # Errors
///
/// Returns why the app could not be started.
fn start(files: &SolutionOnDisk) -> Result<McpShell, String> {
    McpShell::remembering(&settings_with(&["Open Solutions"]), files.key_folder())
}

/// Opens the solution `files` in `shell` as a person and lets it load.
fn open_as_a_person(shell: &McpShell, files: &SolutionOnDisk) {
    assert_eq!(open_solution_as_a_person(&shell.context, &files.solution_path()), CommandOutcome::Completed);
    wait_until_loaded(&shell.context, &shell.workbench);
    shell.settle();
}

/// Attaches an agent to `shell` and opens the solution `files` as this agent.
///
/// # Errors
///
/// Returns why the agent could not be attached or the solution not be opened.
fn open_as_an_agent(shell: &McpShell, files: &SolutionOnDisk) -> Result<Agent, Box<dyn Error>> {
    let agent = shell.attach_with(vec![files.solution_folder()])?;
    let outcome = shell.run_as(&agent, "file.open-project-solution", &[("path", &files.solution_path().to_string_lossy())]);
    if !matches!(outcome, Some(RunOutcome::Completed { .. })) {
        return Err(format!("the solution did not open: {outcome:?}").into());
    }
    wait_until_loaded(&shell.context, &shell.workbench);
    shell.settle();
    Ok(agent)
}

/// Returns what the windows of `shell` show, as a person sees it.
fn shown(shell: &McpShell) -> Vec<(&'static str, Value)> {
    let of_tree = |tree: &Value| ["rows", "topRow"].map(|field| tree.get(field).cloned().unwrap_or_default());
    let read = |state| if state == TREE { json!(of_tree(&shell.state(state))) } else { shell.state(state) };
    STATES.map(|state| (state, read(state))).to_vec()
}

/// Returns how the row `row` of the tree is expanded and whether it is selected.
fn row_of(shell: &McpShell, row: &str) -> (Value, Value) {
    let tree = shell.state(TREE);
    let rows = tree.get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
    let found = rows.into_iter().find(|one| text(one, "text") == row).unwrap_or_default();
    let field = |name: &str| found.get(name).cloned().unwrap_or_default();
    (field("expansion"), field("isSelected"))
}

/// Remembers `value` for every window of `files`, and regions of the files outside.
fn remember_in_all(files: &SolutionOnDisk, value: &Value) {
    let content = json!({ "kind": "window", "format": 1, "place": value }).to_string();
    for window in WINDOWS {
        files.remember(&format!("windows/{window}.json"), content.as_bytes());
    }
    let of_file = |path: String| json!({ "path": path, "expanded": [[["Zebra", 1]]] });
    let regions: Vec<Value> = names_outside(files).into_iter().map(of_file).chain([value.clone()]).collect();
    files.remember("regions.json", json!({ "kind": "regions", "format": 1, "files": regions }).to_string().as_bytes());
}

/// Returns every file in which Rustide remembers what windows showed and which regions are expanded, with its content.
fn remembered(files: &SolutionOnDisk) -> Vec<(String, Option<Vec<u8>>)> {
    files.everything_below(FOLDER).into_iter().chain([(REGIONS.to_owned(), fs::read(files.path(REGIONS)).ok())]).collect()
}

/// Returns names of places outside of the solution, and of nodes there, as somebody could write them into a file.
fn names_outside(files: &SolutionOnDisk) -> Vec<String> {
    let project = files.path("Quarry/Zebra/Zebra.csproj").to_string_lossy().into_owned();
    let file = files.path("Quarry/Zebra/Zebra.cs").to_string_lossy().into_owned();
    let solution = files.solution_path().to_string_lossy().into_owned();
    let plain = [
        project.clone(),
        file.clone(),
        format!("project|{project}"),
        format!("project|{project}/Zebra.cs"),
        format!("{solution}/|folder|Zebra"),
        format!("{solution}/|folder|items0/../../Quarry/Zebra"),
        "../Quarry/Zebra/Zebra.cs".to_owned(),
        "leads-out/Zebra.cs".to_owned(),
        "//zebra.invalid/Zebra/Zebra.cs".to_owned(),
        "file:///Zebra".to_owned(),
        "Zebra\u{0}".to_owned(),
        "Zebra".repeat(10_000),
    ];
    // Each name is there as it is, and behind each letter that could say what kind of name follows.
    plain.iter().flat_map(|name| ["", "k", "s", "p", "r"].map(|letter| format!("{letter}{name}"))).collect()
}

/// Reads every state there is as `agent`, and returns the names of those that have [`TELLING`] in them.
///
/// # Errors
///
/// Returns that the agent is not answered.
fn telling_states(shell: &McpShell, agent: &Agent) -> Result<Vec<String>, Box<dyn Error>> {
    let listed = shell.ask(agent, AutomationRequest::ListStates)?;
    let AutomationResponse::States { states } = listed else { return Err(format!("unexpected answer: {listed:?}").into()) };
    let is_telling = |state: &str| {
        let answer = shell.ask(agent, AutomationRequest::ReadState { state: state.to_owned(), start: None, count: None });
        format!("{answer:?}").contains(TELLING)
    };
    Ok(states.into_iter().map(|state| state.id).filter(|state| is_telling(state)).collect())
}

/// Covers SOLSTATE-016, SOLSTATE-040 to SOLSTATE-043 and SOLSTATE-046: whatever stands in the files, the windows show what they show at first, and nothing is
/// opened or listed because its name is there.
#[test]
fn open_project_solution_when_the_files_of_the_windows_are_hostile_should_show_what_they_show_at_first() {
    // Arrange
    let files = solution();
    let first = start(&files).expect("the app starts");
    open_as_a_person(&first, &files);
    let at_first = shown(&first);
    first.context.update(exit_rustide);
    first.settle();
    let names = names_outside(&files);
    let fields =
        ["expanded", "selected", "top", "repository", "sections", "staged", "changes", "stashes", "collapsed", "folders", "groups", "closed", "scroll"];
    let in_every_field: Value = fields.iter().map(|field| ((*field).to_owned(), json!(names))).collect();
    let numbers_in_every_field: Value = fields.iter().map(|field| ((*field).to_owned(), json!([-1, 1e300, u64::MAX, null, {}]))).collect();
    let values = [json!(3), json!("Zebra"), json!([null, 5, [], {}]), json!({ "Zebra": 1 }), json!(names), in_every_field, numbers_in_every_field];

    for value in values {
        remember_in_all(&files, &value);
        let shell = start(&files).expect("the app starts");

        // Act
        open_as_a_person(&shell, &files);

        // Assert
        for ((state, now), (_, before)) in shown(&shell).iter().zip(&at_first) {
            assert_eq!(now, before, "state: {state}, value: {:.100}", value.to_string());
        }
        shell.context.update(exit_rustide);
        shell.settle();
    }
}

/// Covers SOLSTATE-016: a file of one window in the place of another's costs nothing but that window, although its mark is right.
#[test]
fn open_project_solution_when_the_file_of_one_window_is_that_of_another_should_bring_the_others_back() {
    // Arrange
    let files = solution();
    let first = start(&files).expect("the app starts");
    open_as_a_person(&first, &files);
    first.run(EXPAND_NODE, &[("node", &tree_row_key(&first.state(TREE), "items0"))]);
    let before = first.state(TREE);
    first.context.update(exit_rustide);
    first.settle();
    let of_tree = fs::read(files.path(&format!("{FOLDER}/solution-explorer.json"))).expect("the tree was remembered");
    for window in WINDOWS {
        files.write(&format!("{FOLDER}/{window}.json"), &of_tree);
    }
    let shell = start(&files).expect("the app starts");

    // Act
    open_as_a_person(&shell, &files);

    // Assert
    assert_eq!(shell.state(TREE).get("rows"), before.get("rows"));
    assert!(row_of(&shell, "readme.md").1.is_boolean(), "the solution folder is expanded");
}

/// Covers SOLSTATE-045 with SOLSTATE-031: when an agent opened the solution nothing comes back, the agent learns nothing of what is remembered, and the files
/// stay as they were, to the byte, whatever the agent does in the windows and however the solution is closed.
#[test]
fn open_project_solution_when_an_agent_opens_it_should_leave_the_files_of_the_windows_and_tell_nothing_of_them() {
    for is_exiting in [false, true] {
        // Arrange
        let files = solution();
        let names = names_outside(&files);
        remember_in_all(&files, &json!({ "expanded": names, "selected": names, "top": names.first() }));
        let block = json!([[["Zebra", 1]]]);
        let regions = json!({ "kind": "regions", "format": 1, "files": [{ "path": "leads-out/Zebra.cs", "expanded": block }, { "path": "Zebra.cs", "expanded": block }] });
        files.remember("regions.json", regions.to_string().as_bytes());
        let before = remembered(&files);
        let shell = start(&files).expect("the app starts");

        // Act
        let agent = open_as_an_agent(&shell, &files).expect("the agent opens the solution");
        let at_first = row_of(&shell, "items0");
        let telling = telling_states(&shell, &agent).expect("the agent is answered");
        let node = tree_row_key(&shell.state(TREE), "items0");
        let outcomes = [EXPAND_NODE, SELECT_NODE].map(|command| shell.run_as(&agent, command, &[("node", &node)]));
        shell.settle();
        let while_open = remembered(&files);
        if is_exiting {
            shell.context.update(exit_rustide);
        } else {
            let closed = shell.run_as(&agent, "file.close-solution", &[]);
            assert!(matches!(closed, Some(RunOutcome::Completed { .. })), "the agent closes the solution: {closed:?}");
        }
        shell.settle();

        // Assert
        assert!(outcomes.iter().all(|outcome| matches!(outcome, Some(RunOutcome::Completed { .. }))), "{outcomes:?}");
        assert_eq!(at_first.1, json!(false), "nothing is selected");
        assert_eq!(telling, Vec::<String>::new(), "exiting: {is_exiting}");
        assert!(while_open == before, "while the solution is open, exiting: {is_exiting}");
        assert!(remembered(&files) == before, "afterwards, exiting: {is_exiting}");
    }
}

/// Covers SOLSTATE-045: what a person had expanded and selected comes back for a person after an agent had the solution open, and also when it is an agent that
/// closes the solution of a person.
#[test]
fn open_project_solution_when_an_agent_had_it_open_should_bring_back_what_the_person_had() {
    // Arrange
    let files = solution();
    let shell = start(&files).expect("the app starts");
    open_as_a_person(&shell, &files);
    shell.run(EXPAND_NODE, &[("node", &tree_row_key(&shell.state(TREE), "items0"))]);
    shell.run(SELECT_NODE, &[("node", &tree_row_key(&shell.state(TREE), "readme.md"))]);
    let before = shell.state(TREE).get("rows").cloned();
    let closing = shell.attach_with(vec![files.solution_folder()]).expect("an agent can be attached");
    shell.run_as(&closing, "file.close-solution", &[]);
    shell.settle();
    let agent = open_as_an_agent(&shell, &files).expect("the agent opens the solution");
    let for_the_agent = shell.state(TREE).get("rows").cloned();
    shell.run_as(&agent, "file.close-solution", &[]);
    shell.settle();

    // Act
    open_as_a_person(&shell, &files);

    // Assert
    assert_ne!(for_the_agent, before, "the agent begins afresh");
    assert_eq!(shell.state(TREE).get("rows").cloned(), before);
}

/// Covers SOLSTATE-006 for SOLSTATE-016 and SOLSTATE-019: no agent reads or changes the files, also in a solution that a person has opened.
#[test]
fn open_file_when_an_agent_names_a_file_of_the_windows_should_be_refused() {
    // Arrange
    let files = solution();
    remember_in_all(&files, &json!({ "expanded": ["kZebra"] }));
    files.remember("regions.json", br#"{"kind":"regions","format":1,"files":[{"path":"Zebra.cs","expanded":[[["Zebra",1]]]}]}"#);
    let shell = start(&files).expect("the app starts");
    let agent = open_as_an_agent(&shell, &files).expect("the agent opens the solution");
    let before = remembered(&files);

    for (name, _) in &before {
        let path = files.path(name).to_string_lossy().into_owned();
        if !Path::new(&path).is_file() {
            continue;
        }

        // Act
        let outcome = shell.run_as(&agent, "file.open-file", &[("path", &path)]);
        shell.settle();

        // Assert
        assert!(matches!(outcome, Some(RunOutcome::Failed { .. })), "file: {name}, {outcome:?}");
        assert!(!shell.state("shell.documents").to_string().contains(".rt"), "file: {name}: it was opened");
    }
    assert!(before.len() > WINDOWS.len(), "the files are there: {}", before.len());
    assert!(remembered(&files) == before, "a file was changed");
}
