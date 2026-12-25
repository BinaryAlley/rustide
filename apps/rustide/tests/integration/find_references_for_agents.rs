//! Integration tests for the limits of AI agents in Find All References, at the one place of Rustide that answers agents (specs/editor/find-all-references.md:
//! FINDREF-025 and the edge case of an agent's search; AGENTS.md rule 63). The language host is played by the test, and finds a place in a file that the agent
//! may read and one in a file that it may not.

use std::{
    collections::BTreeMap,
    error::Error,
    fs,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use rustide_automation::{AutomationRequest, AutomationResponse, answer_request};
use rustide_csharp::register_csharp;
use rustide_host_protocol::{MessageFromHost, MessageToHost};
use rustide_testkit::link_folder;
use rustide_user_interface::{LanguageHost, fixtures::expect_other_threads};
use rustide_workspace::fixtures::{FakeHostProcess, FakeLanguageHost};
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::{edit_shell::EditShell, editor_context_menu::read_state};

/// The text of the document that is searched from: a use of `Target` at byte 12.
const USE: &str = "class Use { Target target; }\n";

/// The text of `Vault.cs` outside the solution's folder: its second line uses `Target`, and says something that nothing else in these tests says.
const VAULT: &str = "class Vault {\n    Target treasure7391;\n}\n";

/// The state of the window for results.
const WINDOW: &str = "symbol-results.window";

/// How long to wait for something the application should do. It only guards against a test hanging; no test asserts how long anything takes.
const WAIT_LIMIT: Duration = Duration::from_secs(120);

/// A way to name `Vault.cs`, which the agent may not read.
#[derive(Debug, Clone, Copy)]
enum Way {
    /// By its own path.
    OwnPath,
    /// Out of the solution's folder through the parent of that folder.
    ThroughTheParentFolder,
    /// Through a link in the solution's folder, which is made for it.
    ThroughALink,
}

/// The workbench in which a person has `Use.cs` of the solution's folder open, with the caret in a name, and `Vault.cs` in a folder outside it.
struct SearchShell {
    /// The workbench and its window.
    shell: EditShell,
    /// The language host that the test plays.
    host: FakeHostProcess,
    /// The path of `Use.cs`.
    use_path: String,
    /// The folder outside the solution's; removed when the shell is dropped.
    outside: TempDir,
}

impl SearchShell {
    /// Creates the workbench and the files.
    ///
    /// # Errors
    ///
    /// Returns why that did not work. A protocol without the request to find references is told at once, because no test needs to wait for one then.
    fn new() -> Result<Self, Box<dyn Error>> {
        let request = json!({ "type": "findReferencesRequest", "body": { "requestId": 1, "path": "a.cs", "version": 1, "position": 0 } });
        serde_json::from_value::<MessageToHost>(request)?;
        let shell = EditShell::new()?;
        expect_other_threads(&shell.context);
        let fake_host = FakeLanguageHost::default();
        shell.context.update(|app| {
            LanguageHost::set(app, fake_host.client());
            register_csharp(app)
        })?;
        let outside = tempfile::tempdir()?;
        fs::write(outside.path().join("Vault.cs"), VAULT)?;
        let use_path = shell.open("Use.cs", USE)?;
        let mut host = fake_host.next_start().ok_or("no language host was started")?;
        host.send_ready()?;
        shell.run("editor.set-selection", &[("anchor", "12"), ("head", "12")]);
        Ok(Self { shell, host, use_path, outside })
    }

    /// Returns the path that leads to `Vault.cs` on the way `way`, and makes the link that must be there for it.
    ///
    /// # Errors
    ///
    /// Returns that the folder outside has no name to go by, or why the link could not be made.
    fn vault_on(&self, way: Way) -> Result<PathBuf, Box<dyn Error>> {
        Ok(match way {
            Way::OwnPath => self.outside.path().join("Vault.cs"),
            Way::ThroughTheParentFolder => {
                let outside_name = self.outside.path().file_name().ok_or("the folder outside has no name")?;
                self.shell.folder().join("..").join(outside_name).join("Vault.cs")
            }
            Way::ThroughALink => {
                let link = self.shell.folder().join("link");
                link_folder(self.outside.path(), &link)?;
                link.join("Vault.cs")
            }
        })
    }

    /// Runs Find All References as an agent does that is connected to Rustide itself, or as a person does.
    fn search(&self, is_agent: bool) {
        if is_agent {
            let request = AutomationRequest::RunCommand { command: "edit.find-all-references".to_owned(), arguments: BTreeMap::new() };
            self.shell.context.update(|app| answer_request(request, app));
        } else {
            self.shell.run("edit.find-all-references", &[]);
        }
        self.shell.settle();
    }

    /// Answers the search under way: the language host finds the use in `Use.cs`, and that in `Vault.cs`, whose path is `vault`.
    ///
    /// # Errors
    ///
    /// Returns that no request came, or why the application did not read the answer.
    fn find(&mut self, vault: &Path) -> Result<(), Box<dyn Error>> {
        let is_request = |message: &MessageToHost| serde_json::to_value(message).is_ok_and(|sent| sent.get("type") == Some(&json!("findReferencesRequest")));
        let asked = self.host.receive_until(is_request).ok_or("no request to find references came")?;
        let request_id = serde_json::to_value(&asked)?.pointer("/body/requestId").cloned();
        let definition = json!({
            "number": 0,
            "code": [{ "text": "class Target", "classification": null }],
            "icon": "class",
            "path": null,
            "line": null,
            "column": null,
        });
        let place = |path: &Path, line: u32, column: u32, code: &str, code_start: u32| {
            json!({
                "definition": 0,
                "project": "Sample",
                "path": path,
                "startLine": line,
                "startColumn": column,
                "endLine": line,
                "endColumn": column + 6,
                "kind": "other",
                "code": [{ "text": code, "classification": null }],
                "codeStart": code_start,
                "codeEnd": code_start + 6,
            })
        };
        let places = [place(vault, 2, 5, "Target treasure7391;", 0), place(Path::new(&self.use_path), 1, 13, "class Use { Target target; }", 12)];
        let found = json!({ "type": "referencesFoundNotification", "body": { "requestId": request_id, "definitions": [definition], "places": places } });
        let outcome = json!({ "kind": "completed", "symbol": "Target", "hasMore": false });
        let response = json!({ "type": "findReferencesResponse", "body": { "requestId": request_id, "outcome": outcome } });
        for message in [found, response] {
            self.host.send(&serde_json::from_value::<MessageFromHost>(message)?)?;
        }
        Ok(())
    }

    /// Lets the application work until the window has the name of the symbol and lists a place, and everything that comes of the answer has happened.
    /// Returns whether that happened.
    fn wait_for_the_results(&self) -> bool {
        let deadline = Instant::now() + WAIT_LIMIT;
        while Instant::now() < deadline {
            self.shell.settle();
            let state = self.shell.state(WINDOW);
            if state.get("tabTitle") == Some(&json!("'Target' references")) && state.get("locationCount") != Some(&json!(0)) {
                self.shell.settle();
                return true;
            }
            thread::park_timeout(Duration::from_millis(5));
        }
        false
    }

    /// Returns every state that automation lists, as an agent reads them.
    fn read_by_the_agent(&self) -> String {
        let listed = self.shell.context.update(|app| answer_request(AutomationRequest::ListStates, app));
        let AutomationResponse::States { states } = listed else { return String::new() };
        states.iter().map(|state| read_state(&self.shell, &state.id).to_string()).collect::<Vec<_>>().join("\n")
    }
}

/// Covers the edge case of an agent's search and AGENTS.md rule 63: a place in a file outside the folders that the agent may read is not listed, however the
/// language host names the file, and no state shows its code. The other places are listed as usual.
#[test]
fn answer_request_when_an_agent_finds_references_should_list_only_places_that_it_may_read() {
    let ways = [
        ("by its own path", Way::OwnPath),
        ("through the parent of the solution's folder", Way::ThroughTheParentFolder),
        ("through a link in the solution's folder", Way::ThroughALink),
    ];
    for (case, way) in ways {
        // Arrange
        let mut shell = SearchShell::new().unwrap_or_else(|reason| panic!("{case}: {reason}"));
        let vault = shell.vault_on(way).expect("the file can be named");

        // Act
        shell.search(true);
        shell.find(&vault).unwrap_or_else(|reason| panic!("{case}: {reason}"));

        // Assert
        assert!(shell.wait_for_the_results(), "{case}: {}", shell.shell.state(WINDOW));
        let (state, read) = (read_state(&shell.shell, WINDOW), shell.read_by_the_agent());
        let paths: Vec<Value> = state["locations"].as_array().into_iter().flatten().map(|location| location["path"].clone()).collect();
        assert_eq!((paths, &state["locationCount"]), (vec![json!(shell.use_path)], &json!(1)), "{case}: {state}");
        assert!(read.contains(USE.trim_end()), "{case}: the agent reads the states, with the text of the document");
        assert!(!read.contains("treasure7391"), "{case}: a state shows the line of the file outside");
        assert!(!read.contains("Vault.cs"), "{case}: a state names the file outside");
    }
}

/// Covers FINDREF-002 and FINDREF-025: a person who searches gets the place in the file outside the solution's folder too, so it is the agent's limit alone
/// that leaves it out.
#[test]
fn find_all_references_when_a_person_searches_should_list_places_outside_the_solution_folder_too() {
    // Arrange
    let mut shell = SearchShell::new().expect("the workbench opens");
    let vault = shell.vault_on(Way::OwnPath).expect("the file can be named");

    // Act
    shell.search(false);
    shell.find(&vault).expect("the language host is asked");

    // Assert
    assert!(shell.wait_for_the_results(), "{}", shell.shell.state(WINDOW));
    assert_eq!(shell.shell.state(WINDOW)["locationCount"], 2, "{}", shell.shell.state(WINDOW));
}
