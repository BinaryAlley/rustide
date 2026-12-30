//! Behavior tests for the files whose using directives an AI agent may not organize (USINGS-001 in specs/editor/sort-usings.md, MCPOPTIONS-059, GITBASE-098 and
//! AGENTS.md rule 63): a file that is closed to it is neither changed nor described, however it is named and whether a person has it open or not.

use rustide_commands::CommandOutcome;
use rustide_language::ImportsAction;
use rustide_user_interface::StateRegistry;
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::{find_in_files_over_mcp::SharedWorkbench, peek_definition_over_mcp::serve_csharp};

/// A file whose directives are not in order.
const SECRET: &str = "using Vault.Second;\nusing Vault.First;\n\nclass Secret\n{\n}\n";

/// The tools that organize using directives.
const TOOLS: [&str; 2] = ["command_edit_sort-usings", "command_edit_remove-and-sort-usings"];

/// A file outside the folder of the solution, which its project holds.
const OUTSIDE: &str = "Outside/Vault.cs";

/// The same file through a link in the folder of the project.
const LINKED: &str = "Shop/App/linked/Vault.cs";

/// A file in Git's own folder.
const IN_GIT: &str = "Shop/.git/Vault.cs";

/// How every refusal begins, whatever its reason is.
const REFUSAL: &str = "This did not run.";

/// Returns a solution on disk whose project holds all the files.
fn files_with_closed_ones() -> SolutionOnDisk {
    let mut files = SolutionOnDisk::new();
    for name in ["Shop/App/Use.cs", OUTSIDE, IN_GIT] {
        files.write(name, SECRET);
    }
    files.link_folder("Shop/App/linked", "Outside");
    files.add_project("App", &["Shop/App/Use.cs", OUTSIDE, LINKED, IN_GIT]);
    files
}

/// Returns the state `name` as a person sees it.
fn state(shared: &SharedWorkbench, name: &str) -> Value {
    shared.update(|app| StateRegistry::read(app, name)).unwrap_or_default()
}

/// Returns whether `answer` tells anything of what is in the file.
fn is_describing(answer: &Value) -> bool {
    ["Vault.Second", "Vault.First", "class Secret", "removedCount", "leftUndone", "operation"].iter().any(|part| answer.to_string().contains(part))
}

/// Covers USINGS-001, MCPOPTIONS-059 and GITBASE-098: a person has the file open, and the agent names it, or means it as the active document. A person can do
/// what the agent cannot.
#[test]
fn serve_mcp_when_a_person_has_a_closed_file_open_should_refuse_to_organize_it() {
    for name in [OUTSIDE, LINKED, IN_GIT] {
        // Arrange
        let files = files_with_closed_ones();
        let shared = SharedWorkbench::new(&files, Vec::new()).expect("the workbench opens");
        let service = serve_csharp(&shared.context);
        service.offer_organizing_imports();
        let path = files.path(name).to_string_lossy().into_owned();
        assert_eq!(shared.person_runs("file.open-file", &[("path", &path)]), CommandOutcome::Completed, "{name}");
        let before = (state(&shared, "shell.documents"), state(&shared, "editor.formatting"));

        for tool in TOOLS {
            for arguments in [json!({ "path": path }), json!({})] {
                // Act
                let (answer, is_error) = shared.agent_call(tool, arguments.clone());

                // Assert
                let case = format!("{tool} {arguments}: {answer}");
                assert!(is_error && answer.to_string().contains(REFUSAL), "{case}");
                assert!(!is_describing(&answer), "{case}");
                assert_eq!(service.organize_calls().len(), 0, "the language was asked: {case}");
                assert_eq!((state(&shared, "shell.documents"), state(&shared, "editor.formatting")), before, "{case}");
            }
        }
    }
}

/// Covers USINGS-001 and MCPOPTIONS-059: what keeps the agent from the file outside is its folders, not the file, which a person can organize.
#[test]
fn sort_usings_when_a_person_runs_it_on_a_file_closed_to_agents_should_ask_the_language() {
    // Arrange
    let files = files_with_closed_ones();
    let shared = SharedWorkbench::new(&files, Vec::new()).expect("the workbench opens");
    let service = serve_csharp(&shared.context);
    service.offer_organizing_imports();
    let path = files.path(OUTSIDE).to_string_lossy().into_owned();
    shared.person_runs("file.open-file", &[("path", &path)]);

    // Act
    let outcome = shared.person_runs("edit.sort-usings", &[("path", &path)]);

    // Assert
    let calls: Vec<ImportsAction> = service.organize_calls().into_iter().map(|(_, action)| action).collect();
    assert_eq!(calls, [ImportsAction::Sort], "{outcome:?}");
}

/// Covers USINGS-001 and MCPOPTIONS-059: a file that nobody has open is refused in the same words whether it exists or not, and is not opened.
#[test]
fn serve_mcp_when_a_closed_file_is_not_open_should_not_tell_whether_it_exists() {
    // Arrange
    let files = files_with_closed_ones();
    let shared = SharedWorkbench::new(&files, Vec::new()).expect("the workbench opens");
    let service = serve_csharp(&shared.context);
    service.offer_organizing_imports();
    let argument = |name: &str| json!({ "path": files.path(name).to_string_lossy() });
    let documents = state(&shared, "shell.documents");

    for tool in TOOLS {
        // Act
        let existing = shared.agent_call(tool, argument(OUTSIDE));
        let missing = shared.agent_call(tool, argument("Outside/Missing.cs"));

        // Assert
        assert!(existing.1 && existing.0.to_string().contains(REFUSAL), "{tool}: {existing:?}");
        assert_eq!(existing, missing, "{tool}");
        assert_eq!((state(&shared, "shell.documents"), service.organize_calls().len()), (documents.clone(), 0), "{tool}");
    }
}
