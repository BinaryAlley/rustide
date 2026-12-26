//! Hostile-input tests for selecting a file of the Solution Explorer that is closed to an AI agent, while selected files are shown in the preview tab
//! (specs/solution-explorer/toolbar.md: SETOOL-014; specs/shell/document-well.md: DOCWELL-055; specs/options/mcp-page.md: MCPOPTIONS-054 and MCPOPTIONS-059).
//! The agents may use the solution's folder only.

use std::{error::Error, fs, path::PathBuf};

use rustide_automation::{AutomationRequest, AutomationResponse, answer_request};
use rustide_testkit::link_folder;
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::{edit_shell::EditShell, editor_context_menu::read_state, workbench::git_that_reads_nothing};

/// The text of every file that is closed to the agent. Nothing else says it.
const CLOSED_TEXT: &str = "// treasure-8128 map\n";

/// The words of [`CLOSED_TEXT`].
const CLOSED_WORDS: &str = "treasure-8128";

/// The text of the file that the agent may use.
const OPEN_TEXT: &str = "// harbor-2350 map\n";

/// The words of [`OPEN_TEXT`].
const OPEN_WORDS: &str = "harbor-2350";

/// The file that the agent may use.
const OPEN_FILE: &str = "Harbor.txt";

/// The files that are closed to the agent, as [`PreviewShell`] has them, each with whether a document of it that a person has open is closed to agents as well
/// (MCPOPTIONS-054). One outside the agent's folders is not (MCPOPTIONS-059).
const CLOSED_FILES: [(&str, bool); 4] = [("Outside.txt", false), ("Linked.txt", false), ("Hook.txt", true), ("Key.txt", true)];

/// The file of [`CLOSED_FILES`] of which only the disk can tell that it lies outside. A tab may open for it that says why it shows nothing.
const LINKED: &str = "Linked.txt";

/// Files outside that a solution names, each with one beside it that is not there: by their own path, and through the link.
const THERE_AND_GONE: [[&str; 2]; 2] = [["Outside.txt", "OutsideGone.txt"], [LINKED, "LinkedGone.txt"]];

/// The command that selects a node.
const SELECT_NODE: &str = "solution-explorer.select-node";

/// The command that switches showing the selected file on and off.
const PREVIEW: &str = "solution-explorer.preview-selected-items";

/// The workbench with a solution that names [`OPEN_FILE`] and [`CLOSED_FILES`]: one in a folder outside, one there through a link in the solution's folder, one
/// in Git's own folder and one in the folder of Rustide's key.
struct PreviewShell {
    /// The workbench and its window.
    shell: EditShell,
    /// The folder outside; removed when the shell is dropped.
    _outside: TempDir,
}

impl PreviewShell {
    /// Creates the workbench and the files.
    ///
    /// # Errors
    ///
    /// Returns why something could not be set up.
    fn new() -> Result<Self, Box<dyn Error>> {
        let outside = tempfile::tempdir()?;
        let own_path = outside.path().join("Outside.txt").to_string_lossy().into_owned();
        let gone = outside.path().join("OutsideGone.txt").to_string_lossy().into_owned();
        let files = [OPEN_FILE, &own_path, &gone, "link/Linked.txt", "link/LinkedGone.txt", ".git/Hook.txt", "computer/Key.txt"]
            .map(|path| format!("<File Path=\"{path}\" />"))
            .concat();
        let solution = format!("<Solution><Folder Name=\"/Docs/\">{files}</Folder></Solution>");
        let shell = EditShell::with_solution(&solution, git_that_reads_nothing())?;
        for folder in [".git", "computer"] {
            fs::create_dir_all(shell.folder().join(folder))?;
        }
        fs::write(shell.folder().join(".git").join("HEAD"), "ref: refs/heads/main\n")?;
        link_folder(outside.path(), &shell.folder().join("link"))?;
        fs::write(shell.folder().join(OPEN_FILE), OPEN_TEXT)?;
        let closed: [PathBuf; 4] = [
            outside.path().join("Outside.txt"),
            outside.path().join("Linked.txt"),
            shell.folder().join(".git").join("Hook.txt"),
            shell.folder().join("computer").join("Key.txt"),
        ];
        for path in closed {
            fs::write(path, CLOSED_TEXT)?;
        }
        Ok(Self { shell, _outside: outside })
    }

    /// Returns the key of the row of the Solution Explorer that ends with `name`, after opening all that can be opened.
    fn node(&self, name: &str) -> Option<String> {
        let keys = || {
            let rows = self.shell.state("solution-explorer.tree").get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
            rows.iter().filter_map(|row| row.get("key")?.as_str().map(str::to_owned)).collect::<Vec<_>>()
        };
        for key in keys() {
            self.shell.run("solution-explorer.expand-node", &[("node", &key)]);
        }
        keys().into_iter().find(|key| key.ends_with(name))
    }

    /// Selects the row of the file `name` as a person.
    ///
    /// # Errors
    ///
    /// Returns that there is no such row.
    fn select_as_a_person(&self, name: &str) -> Result<(), &'static str> {
        let node = self.node(name).ok_or("the file is not in the solution")?;
        self.shell.run(SELECT_NODE, &[("node", &node)]);
        self.shell.settle();
        Ok(())
    }

    /// Runs the command `id` with the arguments `pairs` as an agent without any permission, and lets what it started come to its end.
    fn run_as_an_agent(&self, id: &str, pairs: &[(&str, &str)]) -> AutomationResponse {
        let arguments = pairs.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect();
        let response = self.shell.context.update(|app| answer_request(AutomationRequest::RunCommand { command: id.to_owned(), arguments }, app));
        self.shell.settle();
        response
    }

    /// Returns the open documents, as a person sees them.
    fn documents(&self) -> Vec<Value> {
        self.shell.state("shell.documents").get("documents").and_then(Value::as_array).cloned().unwrap_or_default()
    }

    /// Returns the open documents that show a file: a tab that only says why its file was not read shows none.
    fn shown_files(&self) -> Vec<Value> {
        self.documents().into_iter().filter(|document| document.pointer("/state/status") != Some(&json!("failed"))).collect()
    }

    /// Returns the names of the states in which an agent reads `words`.
    fn states_telling(&self, words: &str) -> Vec<String> {
        let listed = self.shell.context.update(|app| answer_request(AutomationRequest::ListStates, app));
        let AutomationResponse::States { states } = listed else { return Vec::new() };
        states.into_iter().map(|state| state.id).filter(|id| read_state(&self.shell, id).to_string().contains(words)).collect()
    }
}

/// Covers SETOOL-014 and DOCWELL-055: selecting a file in its folders shows an agent the file in the preview tab, as a click does, without anything being
/// switched on before.
#[test]
fn answer_request_when_an_agent_selects_a_file_in_its_folders_should_show_it_as_a_preview() {
    // Arrange
    let previews = PreviewShell::new().expect("the workbench opens");
    let node = previews.node(OPEN_FILE).expect("the file is in the solution");

    // Act
    let answer = previews.run_as_an_agent(SELECT_NODE, &[("node", &node)]);

    // Assert
    let documents = read_state(&previews.shell, "shell.documents");
    assert_eq!(documents.pointer("/documents/0/isPreview"), Some(&json!(true)), "{answer:?}, {documents}");
    assert!(previews.states_telling(OPEN_WORDS).contains(&"shell.documents".to_owned()), "the agent reads the text: {documents}");
}

/// Covers SETOOL-014, DOCWELL-055, MCPOPTIONS-054 and MCPOPTIONS-059: selecting a file that is closed to it shows an agent nothing of the file. No document
/// opens, or, for a link that only the disk can follow, one that shows no file.
#[test]
fn answer_request_when_an_agent_selects_a_closed_file_should_show_nothing_of_it() {
    for (name, _) in CLOSED_FILES {
        // Arrange
        let previews = PreviewShell::new().expect("the workbench opens");
        let node = previews.node(name).expect("the file is in the solution");

        // Act
        let answer = previews.run_as_an_agent(SELECT_NODE, &[("node", &node)]);

        // Assert
        assert_eq!(previews.shown_files(), Vec::<Value>::new(), "case: {name}, {answer:?}");
        assert!(name == LINKED || previews.documents().is_empty(), "case: {name}, {answer:?}");
        assert!(!format!("{answer:?}").contains(CLOSED_WORDS), "case: {name}, {answer:?}");
        assert_eq!(previews.states_telling(CLOSED_WORDS), Vec::<String>::new(), "case: {name}, {answer:?}");
        previews.select_as_a_person(OPEN_FILE).expect("the file is in the solution");
        previews.select_as_a_person(name).expect("the file is in the solution");
        assert!(previews.documents().iter().any(|document| document.to_string().contains(CLOSED_WORDS)), "case: {name}, a person is shown the file");
    }
}

/// Covers SETOOL-014 and MCPOPTIONS-059: a file that an agent was shown stays in the preview tab when the agent then selects a closed one that its
/// name tells to be closed.
#[test]
fn answer_request_when_an_agent_selects_a_closed_file_after_another_should_keep_the_preview() {
    for (name, _) in CLOSED_FILES.into_iter().filter(|(name, _)| *name != LINKED) {
        // Arrange
        let previews = PreviewShell::new().expect("the workbench opens");
        let nodes = [OPEN_FILE, name].map(|file| previews.node(file).expect("the file is in the solution"));
        previews.run_as_an_agent(SELECT_NODE, &[("node", &nodes[0])]);
        let before = previews.documents();

        // Act
        let answer = previews.run_as_an_agent(SELECT_NODE, &[("node", &nodes[1])]);

        // Assert
        let paths = |documents: &[Value]| documents.iter().filter_map(|document| document.get("path").cloned()).collect::<Vec<_>>();
        assert_eq!(before.len(), 1, "case: {name}, the first file is shown");
        assert_eq!(paths(&previews.documents()), paths(&before), "case: {name}, {answer:?}");
        assert_eq!(previews.states_telling(CLOSED_WORDS), Vec::<String>::new(), "case: {name}, {answer:?}");
    }
}

/// Covers SETOOL-014: switching the previews on shows the file that is selected. When an agent does it while a person has a closed file selected, nothing of
/// that file is shown.
#[test]
fn answer_request_when_an_agent_switches_previews_on_should_not_show_a_closed_file_that_is_selected() {
    for (name, _) in CLOSED_FILES {
        // Arrange
        let previews = PreviewShell::new().expect("the workbench opens");
        previews.shell.run(PREVIEW, &[]);
        previews.select_as_a_person(name).expect("the file is in the solution");
        let before = previews.documents();

        // Act
        let answer = previews.run_as_an_agent(PREVIEW, &[]);

        // Assert
        assert_eq!(before, Vec::<Value>::new(), "case: {name}, nothing is shown while previews are off");
        assert_eq!(previews.shown_files(), Vec::<Value>::new(), "case: {name}, {answer:?}");
        assert_eq!(previews.states_telling(CLOSED_WORDS), Vec::<String>::new(), "case: {name}, {answer:?}");
    }
}

/// Covers SETOOL-014 and MCPOPTIONS-062: whether a file outside its folders is there, an agent does not learn by selecting it, also not through a link.
#[test]
fn answer_request_when_an_agent_selects_a_file_outside_should_not_tell_whether_it_exists() {
    for names in THERE_AND_GONE {
        // Arrange
        let told = names.map(|name| {
            let previews = PreviewShell::new().expect("the workbench opens");
            let node = previews.node(name).expect("the file is in the solution");

            // Act
            let answer = previews.run_as_an_agent(SELECT_NODE, &[("node", &node)]);

            let states = previews.documents().iter().map(|document| ["/state/status", "/state/error"].map(|field| document.pointer(field).cloned())).collect();
            let documents: Vec<[Option<Value>; 2]> = states;
            (format!("{answer:?}"), documents, read_state(&previews.shell, "shell.status-bar"))
        });

        // Assert
        assert_eq!(told[0], told[1], "case: {names:?}");
    }
}

/// Covers DOCWELL-055 and MCPOPTIONS-054: of a closed file that a person has selected, an agent reads that its document is open as a preview. The text of one
/// in a closed folder is withheld from it in every state.
#[test]
fn answer_request_when_a_person_selected_a_closed_file_should_tell_an_agent_of_the_preview_without_its_text() {
    for (name, is_closed_when_open) in CLOSED_FILES {
        // Arrange
        let previews = PreviewShell::new().expect("the workbench opens");

        // Act
        previews.select_as_a_person(name).expect("the file is in the solution");

        // Assert
        let documents = read_state(&previews.shell, "shell.documents");
        assert_eq!(documents.pointer("/documents/0/isPreview"), Some(&json!(true)), "case: {name}, {documents}");
        if is_closed_when_open {
            assert_eq!(previews.states_telling(CLOSED_WORDS), Vec::<String>::new(), "case: {name}");
        }
    }
}
