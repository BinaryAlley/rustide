//! Integration tests for what an agent reads of the references between projects, whoever works with them (specs/solution-explorer/references.md, REFS-052 and
//! REFS-056): never the name or the path of a project outside of its folders.

use std::{
    fs,
    path::{Path, PathBuf},
};

use rustide_user_interface::StateRegistry;
use rustide_workspace::fixtures::SampleSolutionFolder;
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::reference_shell::{
    ADD_PROJECT_REFERENCE, CONFIRM_REFERENCES, ReferenceShell, SEARCH_REFERENCES, SELECT_REFERENCE, TOGGLE_REFERENCE, failed_message, outline,
};

/// The name of the project outside of the agent's folders. No sentence of Rustide has this word in it.
const SECRET: &str = "Zanzibar";

/// What an agent reads in the place of a reason that may name such a project.
const COULD_NOT: &str = "The references could not be changed.";

/// What an agent reads in the place of the name of such a project.
const SOMEWHERE: &str = "a project outside the folders AI agents may use";

/// What an agent is told about a file outside of its folders.
const OUTSIDE: &str = "This did not run. The file is outside the folders AI agents may use.";

/// The project that is changed.
const LIBRARY: &str = "Sample.Library";

/// Another project of the solution.
const STANDARD: &str = "Sample.Standard";

/// The states that tell about a change of references.
const STATES: [&str; 3] = ["shell.status-bar", "solution-explorer.file-operations", "solution-explorer.references"];

/// A solution with [`LIBRARY`], [`STANDARD`] and the project [`SECRET`] in a folder elsewhere.
struct SecretShell {
    /// The shell.
    shell: ReferenceShell,
    /// The path of the file of [`SECRET`].
    secret: PathBuf,
    /// The folder elsewhere, which goes with this value.
    _elsewhere: TempDir,
}

impl SecretShell {
    /// Sets up the shell. `references` returns what [`LIBRARY`], [`STANDARD`] and [`SECRET`] reference, for the paths of their files.
    ///
    /// # Errors
    ///
    /// Returns why the shell or the solution could not be set up.
    fn new(references: impl FnOnce(&Path, &Path, &Path) -> [Vec<PathBuf>; 3]) -> Result<Self, String> {
        let elsewhere = TempDir::new().map_err(|error| error.to_string())?;
        let secret = elsewhere.path().join(SECRET).join(format!("{SECRET}.csproj"));
        let projects = |files: &SampleSolutionFolder| {
            let (library, standard) = (files.project_path(LIBRARY), files.project_path(STANDARD));
            let [of_library, of_standard, of_secret] = references(&library, &standard, &secret);
            Ok(vec![(library, of_library), (standard, of_standard), (secret.clone(), of_secret)])
        };
        let shell = ReferenceShell::with_projects(projects)?;
        Ok(Self { shell, secret, _elsewhere: elsewhere })
    }

    /// Sets up the shell with projects that reference nothing.
    ///
    /// # Errors
    ///
    /// Returns why the shell or the solution could not be set up.
    fn without_references() -> Result<Self, String> {
        Self::new(|_, _, _| [Vec::new(), Vec::new(), Vec::new()])
    }

    /// Returns the path of the file of [`SECRET`] as an argument.
    fn secret(&self) -> String {
        self.secret.to_string_lossy().into_owned()
    }

    /// Returns what a person reads of the state `name`.
    fn state(&self, name: &str) -> Value {
        self.shell.files.shell.context.read(|app| StateRegistry::read(app, name)).unwrap_or_default()
    }
}

/// Covers REFS-056: a person looks for the project outside. The agent reads that something is searched for, and not what; a person reads it as always.
#[test]
fn search_references_when_a_person_types_in_the_dialog_should_withhold_the_text_from_an_agent() {
    // Arrange
    let secret = SecretShell::without_references().expect("the shell can be set up");
    secret.shell.open(LIBRARY);
    let mut problems = Vec::new();

    for text in [SECRET, "zanz", "Standard"] {
        // Act
        secret.shell.run(SEARCH_REFERENCES, &[("text", text)]);
        let by_a_person = secret.shell.dialog();
        let by_an_agent = secret.shell.dialog_for_an_agent();

        // Assert
        assert_eq!(by_a_person.get("searchText"), Some(&json!(text)), "case: {text}");
        let is_withheld = by_an_agent.get("searchText") == Some(&Value::Null) && by_an_agent.get("withheld").is_some_and(Value::is_string);
        // The rows that are found say "Standard" themselves.
        if !is_withheld || (text != "Standard" && by_an_agent.to_string().contains(text)) {
            problems.push(format!("case: {text}: {by_an_agent}"));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// Covers REFS-052 and REFS-056: what an agent has typed itself it reads as it is, whether a project outside has it in its name or not, and nothing else in the
/// state differs.
#[test]
fn search_references_when_an_agent_types_should_not_tell_whether_a_project_outside_is_found() {
    // Arrange
    let secret = SecretShell::without_references().expect("the shell can be set up");
    secret.shell.open(LIBRARY);
    let texts = [SECRET, "Yanzibar"];

    // Act
    let [found, not_found] = texts.map(|text| {
        secret.shell.run_as_an_agent(SEARCH_REFERENCES, &[("text", text)]);
        secret.shell.dialog_for_an_agent()
    });

    // Assert
    assert_eq!(found.get("searchText"), Some(&json!(SECRET)), "{found}");
    assert_eq!(found.to_string().replace(SECRET, ""), not_found.to_string().replace("Yanzibar", ""));
}

/// Covers REFS-052 and REFS-056: a person selects and checks the project outside. The agent reads that a project is checked, and not which one, nor that it is
/// the selected one.
#[test]
fn dialog_when_a_person_selects_and_checks_a_project_outside_should_tell_an_agent_the_check_alone() {
    // Arrange
    let secret = SecretShell::without_references().expect("the shell can be set up");
    secret.shell.open(LIBRARY);
    secret.shell.run(SELECT_REFERENCE, &[("project", &secret.secret())]);

    // Act
    secret.shell.run(TOGGLE_REFERENCE, &[]);

    // Assert
    let (by_a_person, by_an_agent) = (secret.shell.dialog(), secret.shell.dialog_for_an_agent());
    assert_eq!(by_a_person.get("selectedReference"), Some(&json!(secret.secret())), "{by_a_person}");
    assert_eq!(by_an_agent.get("selectedReference"), Some(&Value::Null), "{by_an_agent}");
    let checked: Vec<String> = outline(&by_an_agent).into_iter().filter(|row| row.starts_with('x')).collect();
    assert!(checked.len() == 1 && checked.iter().all(|row| row.ends_with('?')), "{by_an_agent}");
    assert!(!by_an_agent.to_string().contains(SECRET), "{by_an_agent}");
}

/// Covers REFS-056: a person cannot add the project outside, because its file is missing or because of a circle, in the dialog or by a command. The person
/// reads why, with its name; an agent reads in every state only that it did not work.
#[test]
fn add_project_reference_when_a_persons_change_fails_because_of_a_project_outside_should_not_name_it_to_an_agent() {
    let mut problems = Vec::new();
    // In the dialog the row of a project that closes a circle cannot be checked at all.
    for (is_missing, is_in_the_dialog) in [(true, true), (true, false), (false, false)] {
        // Arrange
        let case = format!("the file is missing: {is_missing}, in the dialog: {is_in_the_dialog}");
        let of_secret = |library: &Path| if is_missing { Vec::new() } else { vec![library.to_path_buf()] };
        let secret = SecretShell::new(|library, _, _| [Vec::new(), Vec::new(), of_secret(library)]).expect("the shell can be set up");
        if is_in_the_dialog {
            secret.shell.open(LIBRARY);
            secret.shell.run(TOGGLE_REFERENCE, &[("project", &secret.secret())]);
        }
        if is_missing {
            fs::remove_file(&secret.secret).expect("the file can be removed");
        }

        // Act
        if is_in_the_dialog {
            secret.shell.run(CONFIRM_REFERENCES, &[])
        } else {
            secret.shell.add(LIBRARY, SECRET)
        };

        // Assert
        assert_eq!(secret.shell.files.results().last().map(String::as_str), Some("failed"), "{case}: {:?}", secret.shell.files.operations());
        assert!(secret.state("shell.status-bar").to_string().contains(SECRET), "{case}: a person reads the name");
        for state in STATES {
            let told = secret.shell.state_for_an_agent(state).to_string();
            let has_the_reason = told.contains(COULD_NOT) || (state == STATES[2] && !is_in_the_dialog);
            if told.contains(SECRET) || !has_the_reason {
                problems.push(format!("{case}: {state}: {told}"));
            }
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// Covers REFS-009, REFS-052 and REFS-056: the way of a circle leads through the project outside. An agent reads that there is one on the way in the row of the
/// dialog, and gets the same words when it tries.
#[test]
fn add_project_reference_when_a_circle_leads_through_a_project_outside_should_not_name_it_to_an_agent() {
    // Arrange
    let secret =
        SecretShell::new(|_, standard, secret| [vec![secret.to_path_buf()], Vec::new(), vec![standard.to_path_buf()]]).expect("the shell can be set up");
    secret.shell.open(STANDARD);

    // Act
    let (by_a_person, by_an_agent) = (secret.shell.dialog().to_string(), secret.shell.dialog_for_an_agent().to_string());
    secret.shell.run("solution-explorer.cancel-references", &[]);
    secret.shell.run_as_an_agent(ADD_PROJECT_REFERENCE, &[("node", &secret.shell.files.key(STANDARD)), ("projects", LIBRARY)]);

    // Assert
    let expected = format!("Sample.Library cannot be added, because it depends on Sample.Standard through {SOMEWHERE}.");
    assert!(by_a_person.contains(&format!("through {SECRET}")), "{by_a_person}");
    assert!(by_an_agent.contains(SOMEWHERE) && !by_an_agent.contains(SECRET), "{by_an_agent}");
    assert_eq!(secret.shell.files.results(), ["failed"]);
    let operations = secret.shell.state_for_an_agent(STATES[1]).to_string();
    assert!(operations.contains(&expected) && !operations.contains(SECRET), "{operations}");
    assert!(!secret.shell.state_for_an_agent(STATES[0]).to_string().contains(SECRET));
}

/// Covers REFS-056: a person changes the references of the project outside. An agent reads that such an operation ran, not on what.
#[test]
fn add_project_reference_when_a_person_changes_a_project_outside_should_not_name_it_to_an_agent() {
    // Arrange
    let secret = SecretShell::without_references().expect("the shell can be set up");

    // Act
    secret.shell.run(ADD_PROJECT_REFERENCE, &[("node", &format!("project|{}", secret.secret())), ("projects", LIBRARY)]);

    // Assert
    assert_eq!(secret.shell.files.results(), ["succeeded"]);
    assert!(secret.state(STATES[1]).to_string().contains(SECRET), "a person reads the target");
    let told = secret.shell.state_for_an_agent(STATES[1]);
    let operation = told.pointer("/operations/0").cloned().unwrap_or_default();
    assert_eq!((operation.get("target"), operation.get("result")), (Some(&json!(SOMEWHERE)), Some(&json!("succeeded"))), "{told}");
    assert!(!told.to_string().contains(SECRET), "{told}");
}

/// Covers REFS-056 and REFS-057: a person opens the dialog for the project outside. An agent reads neither its name nor its path, and its OK changes nothing.
#[test]
fn dialog_when_a_person_opens_it_for_a_project_outside_should_not_name_it_to_an_agent_nor_take_its_ok() {
    // Arrange
    let secret = SecretShell::without_references().expect("the shell can be set up");
    secret.shell.run(ADD_PROJECT_REFERENCE, &[("node", &format!("project|{}", secret.secret()))]);
    secret.shell.toggle(LIBRARY);
    let before = fs::read_to_string(&secret.secret).unwrap_or_default();

    // Act
    let refused = secret.shell.run_as_an_agent(CONFIRM_REFERENCES, &[]);

    // Assert
    assert!(secret.shell.dialog().to_string().contains(SECRET), "a person reads the name");
    let told = secret.shell.dialog_for_an_agent();
    assert!(told.is_object() && !told.to_string().contains(SECRET), "{told}");
    assert_eq!(failed_message(&refused), OUTSIDE);
    assert_eq!((fs::read_to_string(&secret.secret).unwrap_or_default(), secret.shell.files.operations().len()), (before, 0));
}
