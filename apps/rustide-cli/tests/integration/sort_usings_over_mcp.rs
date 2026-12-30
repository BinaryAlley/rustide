//! Behavior tests of AGENTS.md rules 61 to 63 for sorting using directives (specs/editor/sort-usings.md): an agent runs the command, reads what came of it, and
//! takes it back, through MCP alone.

use std::{fs, path::Path};

use rustide_host_protocol::{EvaluatedProject, ProjectEvaluationOutcome, ProjectItem};
use rustide_language::{FormattedCode, ImportsAction, ImportsLeftUndone, ImportsReport, OrganizedImports};
use rustide_text::{ByteOffset, TextEdit};
use rustide_user_interface::SolutionService;
use rustide_workspace::{SolutionFile, SolutionLoad, SolutionLoadEvent};
use serde_json::{Value, json};

use crate::{peek_definition_over_mcp::serve_csharp, undo_redo_over_mcp::Agent};

/// A file with a directive that nothing needs.
const USE: &str = "using System;\nusing System.Text;\n\nclass Use;\n";

/// The directive that nothing needs, with its line break.
const UNNEEDED: &str = "using System;\n";

/// The tool that removes and sorts.
const REMOVE_AND_SORT: &str = "command_edit_remove-and-sort-usings";

/// The tool that reads what came of it.
const FORMATTING: &str = "state_editor_formatting";

/// Opens a solution whose only project has the file at `path`.
///
/// # Errors
///
/// Returns why that did not work.
fn load_project_of(agent: &Agent, path: &str) -> Result<(), String> {
    let project = Path::new(path).with_file_name("Shop.csproj");
    let text = r#"<Solution><Project Path="Shop.csproj" /></Solution>"#;
    let solution_file = SolutionFile::parse(&project.with_file_name("Shop.slnx"), text).map_err(|error| error.to_string())?;
    let evaluated = EvaluatedProject {
        is_web_project: false,
        is_test_project: false,
        is_sdk_style: true,
        properties_folder: None,
        target_frameworks: Vec::new(),
        root_namespace: None,
        language_version: None,
        items: vec![ProjectItem { item_type: "Compile".to_owned(), path: path.to_owned(), link: None, dependent_upon: None }],
        item_patterns: Vec::new(),
        package_references: Vec::new(),
        project_references: Vec::new(),
        framework_references: Vec::new(),
        analyzers: Vec::new(),
        start_target: None,
        restore: None,
        input_files: None,
        assembly_name: None,
    };
    let solution = agent.context.read(SolutionService::main).ok_or("the workbench has no solution")?;
    let (sender, events) = async_channel::unbounded();
    agent.context.update(|app| solution.update(app, |service, context| service.open_load(SolutionLoad::with_events(events), context)));
    let outcome = ProjectEvaluationOutcome::Evaluated { project: Box::new(evaluated) };
    for event in
        [SolutionLoadEvent::SolutionRead(solution_file), SolutionLoadEvent::ProjectEvaluated { project_path: project, outcome }, SolutionLoadEvent::Finished]
    {
        sender.try_send(event).map_err(|error| error.to_string())?;
    }
    agent.context.run_until_parked();
    Ok(())
}

/// Returns the text of the open document at `path`, as the agent reads it.
fn text_of(agent: &Agent, path: &str) -> Value {
    let documents = agent.read("state_shell_documents");
    let all = documents.get("documents").and_then(Value::as_array).cloned().unwrap_or_default();
    all.iter().find(|document| document.get("path") == Some(&json!(path))).and_then(|document| document.pointer("/state/text")).cloned().unwrap_or_default()
}

/// Covers USINGS-001, USINGS-031 and USINGS-034: an agent needs no permission, reads what was removed and what was left undone, and one Undo takes all of it
/// back.
#[test]
fn serve_mcp_when_an_agent_removes_usings_should_tell_what_came_of_it_and_let_it_undo() {
    // Arrange
    let agent = Agent::new().expect("the workbench is created");
    let service = serve_csharp(&agent.context);
    service.offer_organizing_imports();
    let path = agent.open("Use.cs", USE).expect("the file can be written");
    load_project_of(&agent, &path).expect("the solution opens");

    // Act
    let (answer, is_error) = agent.call(REMOVE_AND_SORT, &json!({ "path": path }));
    let (asked, action) = service.organize_calls().pop().expect("the language was asked");
    let edits = vec![TextEdit::new(ByteOffset::new(0)..ByteOffset::new(UNNEEDED.len()), "")];
    let report = ImportsReport { removed_count: 1, left_undone: vec![ImportsLeftUndone::PreprocessorDirectives] };
    service.answer_organize_with(0, Ok(OrganizedImports { code: FormattedCode { version: asked.version(), edits }, report }));
    agent.context.run_until_parked();
    let organized = text_of(&agent, &path);
    let state = agent.read(FORMATTING);
    let undone = agent.call("command_edit_undo", &json!({}));

    // Assert
    assert!(!is_error && !undone.1, "{answer} {undone:?}");
    assert_eq!((action, organized), (ImportsAction::RemoveAndSort, json!(USE.replace(UNNEEDED, ""))));
    let expected = json!([{
        "operation": answer.get("operation"),
        "status": "finished",
        "changedLineCount": 1,
        "message": null,
        "removedCount": 1,
        "leftUndone": ["preprocessorDirectives"],
    }]);
    assert_eq!(state.get("operations"), Some(&expected));
    assert_eq!(text_of(&agent, &path), json!(USE));
}

/// Covers USINGS-001 and AGENTS.md rule 63: a file outside the folders of the agent is not changed, and its language is not asked.
#[test]
fn serve_mcp_when_the_file_is_outside_the_folders_of_the_agent_should_refuse_to_sort() {
    // Arrange
    let agent = Agent::new().expect("the workbench is created");
    let service = serve_csharp(&agent.context);
    service.offer_organizing_imports();
    agent.open("Use.cs", USE).expect("the file can be written");
    let outside = tempfile::tempdir().expect("a temporary folder can be made");
    let vault = outside.path().join("Vault.cs");
    fs::write(&vault, USE).expect("the file can be written");

    // Act
    let (answer, is_error) = agent.call(REMOVE_AND_SORT, &json!({ "path": vault.to_string_lossy() }));

    // Assert
    assert!(is_error, "{answer}");
    assert_eq!(service.organize_calls().len(), 0);
}
