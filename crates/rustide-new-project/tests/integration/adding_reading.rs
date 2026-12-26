//! Integration tests for what an agent reads of the projects that a person adds (specs/shell/new-project.md, NEWPROJ-073): never the name or the path of one
//! outside of its folders.

use rustide_user_interface::{AgentFolders, FolderPlace};
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::new_project_shell::{ADD_EXISTING, CONNECTION, NewProjectShell, SOLUTION, succeeded};

/// The name of the project outside of the agent's folders. No sentence of Rustide has this word in it.
const SECRET: &str = "Zanzibar";

/// The file of that project.
const SECRET_FILE: &str = "Outside/Zanzibar/Zanzibar.csproj";

/// What an agent reads in the place of such a project.
const SOMEWHERE: &str = "a project outside the folders AI agents may use";

/// What an agent reads in the place of the reason why such a project was not added.
const NOT_ADDED: &str = "The project could not be added.";

/// What an agent reads when such a project was added.
const ADDED: &str = "A project outside the folders AI agents may use was added to the solution.";

/// The state with the last additions.
const ADDITIONS: &str = "new-project.additions";

/// The states that tell of an addition.
const STATES: [&str; 3] = [ADDITIONS, "shell.status-bar", "shell.question"];

/// Returns the full path of [`SECRET_FILE`], as text.
fn secret_path(shell: &NewProjectShell) -> String {
    shell.files.path(SECRET_FILE).to_string_lossy().into_owned()
}

/// Returns the last addition in `state`, as [`ADDITIONS`] has them.
fn last_of(state: &Value) -> Value {
    state.get("additions").and_then(Value::as_array).and_then(|all| all.last().cloned()).unwrap_or_default()
}

/// Covers NEWPROJ-073: a person adds the project outside, by its path or in the picker. It works, the file is missing, or it is there already. The person reads
/// its name; an agent reads that there was an addition, its number and how it ended.
#[test]
fn add_existing_project_when_a_person_adds_one_outside_should_not_name_it_to_an_agent() {
    let mut problems = Vec::new();
    for is_chosen in [false, true] {
        for (case, result) in [("it works", "succeeded"), ("the file is missing", "failed"), ("it is there already", "failed")] {
            // Arrange
            let shell = NewProjectShell::new().expect("the shell can be set up");
            if case != "the file is missing" {
                shell.files.write(SECRET_FILE, "<Project />");
            }
            if case == "it is there already" {
                shell.run(ADD_EXISTING, &[("path", &secret_path(&shell))]);
            }

            // Act
            if is_chosen {
                shell.run(ADD_EXISTING, &[]);
                // What the picker is told is told to the person alone.
                drop(shell.choose(SECRET_FILE));
            } else {
                shell.run(ADD_EXISTING, &[("path", &secret_path(&shell))]);
            }

            // Assert
            let by_a_person = last_of(&shell.state(ADDITIONS));
            assert_eq!(by_a_person.get("result"), Some(&json!(result)), "case: {case}, chosen: {is_chosen}: {by_a_person}");
            assert_eq!(by_a_person.get("project"), Some(&json!(secret_path(&shell))), "case: {case}, chosen: {is_chosen}: a person reads the path");
            assert!(shell.status().contains(SECRET), "case: {case}, chosen: {is_chosen}: a person reads the name: {}", shell.status());
            let told = last_of(&shell.state_for_an_agent(ADDITIONS));
            let sentence = if result == "failed" { NOT_ADDED } else { ADDED };
            let expected = (by_a_person.get("number"), Some(&json!(SOMEWHERE)), Some(&json!(result)), Some(&json!(sentence)));
            if (told.get("number"), told.get("project"), told.get("result"), told.get("message")) != expected {
                problems.push(format!("case: {case}, chosen: {is_chosen}: {told}"));
            }
            for state in STATES {
                let text = shell.state_for_an_agent(state).to_string();
                if text.contains(SECRET) || (state == STATES[1] && !text.contains(sentence)) {
                    problems.push(format!("case: {case}, chosen: {is_chosen}: {state}: {text}"));
                }
            }
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// Covers NEWPROJ-073 while the addition goes on, asks, and is cancelled: nothing names the project to an agent at any time.
#[test]
fn add_existing_project_when_a_persons_addition_goes_on_or_is_cancelled_should_not_name_it_to_an_agent() {
    // Arrange
    let shell = NewProjectShell::new().expect("the shell can be set up");
    shell.files.write(SECRET_FILE, "<Project />");
    shell.change_solution_file(Ok(SOLUTION));
    let mut told = Vec::new();
    let tell = |moment: &str| STATES.map(|state| format!("{moment}: {state}: {}", shell.state_for_an_agent(state)));

    // Act
    shell.start(ADD_EXISTING, &[("path", &secret_path(&shell))]);
    told.extend(tell("begun"));
    while shell.take_steps(1) {
        told.extend(tell("going on"));
    }
    let is_asked = shell.question().is_some();
    told.extend(tell("asking"));
    shell.give_answer(false, "cancel");
    told.extend(tell("cancelled"));

    // Assert
    assert!(is_asked, "{}", shell.status());
    assert_eq!(shell.last_addition("result"), json!("cancelled"));
    assert!(shell.state(ADDITIONS).to_string().contains(SECRET), "a person reads the name");
    let problems: Vec<String> = told.into_iter().filter(|text| text.contains(SECRET)).collect();
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// Covers NEWPROJ-073: the folders are those that the agent has when it reads. It reads all of what lies in the solution's folder, and of the project outside
/// once it was given that folder.
#[test]
fn additions_when_the_agent_may_use_the_folder_should_be_told_in_full() {
    for (file, is_given) in [("Shop/Library/Library.csproj", false), (SECRET_FILE, true)] {
        // Arrange
        let shell = NewProjectShell::new().expect("the shell can be set up");
        shell.files.write(SECRET_FILE, "<Project />");
        if is_given {
            let folder = FolderPlace::new(shell.files.path("Outside"));
            shell.context.update(|app| AgentFolders::give(app, CONNECTION, vec![folder]));
        }

        // Act
        shell.run(ADD_EXISTING, &[("path", &shell.files.path(file).to_string_lossy())]);

        // Assert
        assert_eq!(shell.last_addition("result"), succeeded(), "case: {file}, {}", shell.status());
        assert_eq!(shell.state_for_an_agent(ADDITIONS), shell.state(ADDITIONS), "case: {file}");
        assert_eq!(shell.state_for_an_agent(STATES[1]), shell.state(STATES[1]), "case: {file}");
    }
}

/// Covers NEWPROJ-073 and MCPOPTIONS-059: a person has worked on another solution before. Its folder is not the agent's any more, so the agent does not read
/// what was added to it.
#[test]
fn additions_when_another_solution_is_open_should_not_name_what_was_added_to_the_one_before() {
    // Arrange
    let shell = NewProjectShell::new().expect("the shell can be set up");
    shell.files.write("Shop/Zanzibar/Zanzibar.csproj", "<Project />");
    shell.run(ADD_EXISTING, &[("path", "Zanzibar/Zanzibar.csproj")]);
    let before = shell.state_for_an_agent(ADDITIONS).to_string();
    let mut other = SolutionOnDisk::new();
    other.add_project("Other", &[]);
    let load = other.load();

    // Act
    shell.context.update(|app| shell.solution.update(app, |service, context| service.open_load(load, context)));
    shell.context.run_until_parked();

    // Assert
    assert_eq!(shell.projects(), ["Other"]);
    assert!(before.contains(SECRET), "while the solution is open the agent reads it: {before}");
    let told: Vec<String> =
        STATES.map(|state| format!("{state}: {}", shell.state_for_an_agent(state))).into_iter().filter(|text| text.contains(SECRET)).collect();
    assert!(told.is_empty(), "{}", told.join("\n"));
}
