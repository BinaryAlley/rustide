//! Integration tests for adding references between projects by command and for removing them in the tree (specs/solution-explorer/references.md).

use std::fs;

use rustide_commands::{CommandId, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, DELETE_FILES, QuestionService, SolutionState, StateRegistry, register_shell_states};
use rustide_workspace::{EvaluationCause, EvaluationGate, EvaluationWork};
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::{
    file_shell::ADD_NEW_FOLDER,
    reference_shell::{ADD_PROJECT_REFERENCE, REMOVE, ReferenceShell, SELECT_NODE, failed_message, write_project},
};

/// What an agent is told about a file outside of its folders.
const OUTSIDE: &str = "This did not run. The file is outside the folders AI agents may use.";

/// The command that answers a question.
const ANSWER_QUESTION: &str = "window.answer-question";

/// Covers REFS-006, REFS-007, REFS-013 and REFS-051: with projects no dialog opens; they are named by name in any letter case or by path.
#[test]
fn add_project_reference_when_projects_are_named_should_write_them_and_show_them_at_once() {
    // Arrange
    let shell = ReferenceShell::new(1, &[]).expect("the shell can be set up");
    let by_path = format!("sample.standard; {}", shell.path("Further0000"));

    // Act
    let outcome = shell.add("Sample.Library", &by_path);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    let text = shell.text("Sample.Library");
    assert!(text.contains(r#"<ProjectReference Include="..\Further0000\Further0000.csproj" />"#), "{text}");
    assert!(text.contains(r#"<ProjectReference Include="..\Sample.Standard\Sample.Standard.csproj" />"#), "{text}");
    assert_eq!(shell.referenced("Sample.Library"), ["Further0000", "Sample.Standard"]);
    assert_eq!(shell.dialog(), Value::Null);
    let operations = shell.files.operations();
    let operation = operations.last().cloned().unwrap_or_default();
    assert_eq!(operation.get("kind"), Some(&json!("change-project-references")), "{operation}");
    assert_eq!((operation.get("target"), operation.get("result")), (Some(&json!("Sample.Library.csproj")), Some(&json!("succeeded"))), "{operation}");
}

/// Covers REFS-001 and REFS-051: a node inside a project counts for its project.
#[test]
fn add_project_reference_when_the_node_is_inside_a_project_should_change_that_project() {
    for below in ["/|dependencies", "/|dependencies/Projects", "/Models"] {
        // Arrange
        let shell = ReferenceShell::new(1, &[("Sample.Library", &["Further0000"])]).expect("the shell can be set up");
        let node = format!("{}{below}", shell.files.key("Sample.Library"));
        shell.run(SELECT_NODE, &[("node", &node)]);

        // Act
        let outcome = shell.run(ADD_PROJECT_REFERENCE, &[("projects", "Sample.Standard")]);

        // Assert
        assert!(matches!(outcome, CommandOutcome::Started { .. }), "case: {below}: {outcome:?}");
        assert_eq!(shell.referenced("Sample.Library"), ["Further0000", "Sample.Standard"], "case: {below}");
    }
}

/// Covers REFS-051: what is referenced already changes nothing, also not beside something new.
#[test]
fn add_project_reference_when_it_is_there_already_should_change_nothing() {
    // Arrange
    let shell = ReferenceShell::new(0, &[("Sample.Library", &["Sample.Standard"])]).expect("the shell can be set up");
    let before = shell.text("Sample.Library");

    // Act
    let outcome = shell.add("Sample.Library", "Sample.Standard");

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!((shell.text("Sample.Library"), shell.files.operations().len()), (before, 0));
}

/// Covers REFS-051 and the edge cases: each refusal says why, and nothing is written.
#[test]
fn add_project_reference_when_it_cannot_be_added_should_refuse_and_change_nothing() {
    // Arrange
    let shell = ReferenceShell::with_solution(
        r#"<Folder Name="/docs/" /><Project Path="Sample.Library/Sample.Library.csproj" /><Project Path="Sample.Standard/Sample.Standard.csproj" />
        <Project Path="Other/Sample.Standard.csproj" />"#,
    )
    .expect("the shell can be set up");
    let library = shell.files.key("Sample.Library");
    let folder = shell.files.shell.key("docs");
    let loading = format!("project|{}", shell.files.files.path("Other/Sample.Standard.csproj").to_string_lossy());
    let before = shell.files.everything_on_disk();
    let cases = [
        (library.as_str(), "Sample.Nothing", "Sample.Nothing is not a project of this solution."),
        (&library, "Sample.Library", "Sample.Library cannot reference itself."),
        (&library, " ; ", "Name at least one project."),
        (&library, "Sample.Standard", "Several projects are called Sample.Standard. Name the one by the full path of its file."),
        (&folder, "Sample.Library", "docs is in no project."),
        (&loading, "Sample.Library", "Sample.Standard is still loading."),
    ];

    for (node, projects, message) in cases {
        // Act
        let outcome = shell.run(ADD_PROJECT_REFERENCE, &[("node", node), ("projects", projects)]);

        // Assert
        assert_eq!(failed_message(&outcome), message, "case: {node} {projects}: {outcome:?}");
        assert_eq!(shell.files.everything_on_disk(), before, "case: {node} {projects}");
    }
    assert_eq!(shell.files.operations(), Vec::<Value>::new());
}

/// Covers REFS-009: a reference that would close a circle is refused, with the projects on the way.
#[test]
fn add_project_reference_when_it_closes_a_circle_should_refuse_and_say_through_which_projects() {
    let cases = [
        ("Sample.Standard", "Sample.Library", "Sample.Library cannot be added, because it references Sample.Standard itself."),
        ("Further0000", "Sample.Library", "Sample.Library cannot be added, because it depends on Further0000 through Sample.Standard."),
        ("Further0001", "Sample.Library", "Sample.Library cannot be added, because it depends on Further0001 through Sample.Standard and Further0000."),
    ];
    for (project, added, message) in cases {
        // Arrange
        let references: [(&str, &[&str]); 4] =
            [("Sample.Library", &["Sample.Standard"]), ("Sample.Standard", &["Further0000"]), ("Further0000", &["Further0001"]), ("Further0001", &[])];
        let shell = ReferenceShell::new(2, &references).expect("the shell can be set up");
        let before = shell.text(project);

        // Act
        shell.add(project, added);

        // Assert
        assert_eq!(shell.files.results(), ["failed"], "case: {project}");
        assert_eq!(shell.files.shell.status(), message, "case: {project}");
        assert_eq!(shell.text(project), before, "case: {project}");
    }
}

/// Covers REFS-013: one operation at a time.
#[test]
fn add_project_reference_when_another_operation_runs_should_refuse() {
    // Arrange
    let shell = ReferenceShell::new(0, &[]).expect("the shell can be set up");
    shell.files.shell.start(ADD_NEW_FOLDER, &[("node", &shell.files.key("Sample.Library"))]);

    // Act
    let outcome = shell.files.shell.start(ADD_PROJECT_REFERENCE, &[("node", &shell.files.key("Sample.Library")), ("projects", "Sample.Standard")]);
    shell.files.shell.context.run_until_parked();

    // Assert
    assert_eq!(failed_message(&outcome), "Another operation on files is still running.");
    assert_eq!(shell.files.results(), ["succeeded"]);
}

/// Covers REFS-013 and FILEOP-213: an operation that is stopped before the file is written changes nothing.
#[test]
fn stop_file_operation_when_references_are_about_to_change_should_leave_the_file() {
    // Arrange
    let shell = ReferenceShell::new(0, &[]).expect("the shell can be set up");
    let before = shell.text("Sample.Library");
    shell.files.shell.start(ADD_PROJECT_REFERENCE, &[("node", &shell.files.key("Sample.Library")), ("projects", "Sample.Standard")]);

    // Act
    shell.run("solution-explorer.stop-file-operation", &[]);

    // Assert
    assert_eq!((shell.files.results(), shell.text("Sample.Library")), (vec!["stopped".to_owned()], before));
}

/// Covers REFS-056: a person stops the change of the references of a project outside of the folders of an agent. The agent does not read its name; the person
/// does.
#[test]
fn add_project_reference_when_it_is_stopped_should_not_name_a_project_outside_to_an_agent() {
    // Arrange
    let elsewhere = TempDir::new().expect("a temporary folder can be created");
    let outside = elsewhere.path().join("Vault").join("Vault.csproj");
    let shell = ReferenceShell::with_projects(|files| Ok(vec![(files.project_path("Sample.Library"), Vec::new()), (outside.clone(), Vec::new())]))
        .expect("the shell can be set up");
    let read = || {
        let by_an_agent = shell.state_for_an_agent("shell.status-bar").get("text").and_then(Value::as_str).unwrap_or_default().to_owned();
        [shell.files.shell.status(), by_an_agent]
    };
    let node = format!("project|{}", outside.to_string_lossy());

    // Act
    shell.files.shell.start(ADD_PROJECT_REFERENCE, &[("node", &node), ("projects", "Sample.Library")]);
    shell.files.shell.start("solution-explorer.stop-file-operation", &[]);
    shell.files.shell.context.run_until_parked();

    // Assert
    assert_eq!(read(), ["Vault.csproj was not changed, because the operation was stopped.", "The references could not be changed."]);
}

/// Covers REFS-013, FILEOP-095 and FILEOP-180: a file that cannot be written is left alone, and the reason is told.
#[test]
fn add_project_reference_when_the_file_is_write_protected_should_say_why() {
    // Arrange
    let shell = ReferenceShell::new(0, &[]).expect("the shell can be set up");
    let path = shell.files.files.project_path("Sample.Library");
    let before = shell.text("Sample.Library");
    let usual = fs::metadata(&path).expect("the file is there").permissions();
    let mut protected = usual.clone();
    protected.set_readonly(true);
    fs::set_permissions(&path, protected).expect("the file can be protected");

    // Act
    shell.add("Sample.Library", "Sample.Standard");

    // Assert
    fs::set_permissions(&path, usual).expect("the file can be written again");
    assert_eq!((shell.files.results(), shell.text("Sample.Library")), (vec!["failed".to_owned()], before));
    let status = shell.files.shell.status();
    assert!(status.starts_with("Sample.Library.csproj could not be changed: ") && status.ends_with('.') && !status.ends_with(".."), "{status}");
    assert_eq!(shell.referenced("Sample.Library"), Vec::<String>::new());
}

/// Covers REFS-013 and FILEOP-094: a project file with unsaved edits is asked about first; Save keeps both, Cancel changes nothing.
#[test]
fn add_project_reference_when_the_project_file_has_unsaved_edits_should_ask_first() {
    for (answer, is_written) in [("save", true), ("cancel", false)] {
        // Arrange
        let shell = ReferenceShell::new(0, &[]).expect("the shell can be set up");
        let path = shell.path("Sample.Library");
        let before = shell.text("Sample.Library");
        shell.run("file.open-file", &[("path", &path)]);
        shell.files.shell.edit(&path, "<Project Sdk=\"Microsoft.NET.Sdk\">\n  <!-- edited -->\n</Project>\n");

        // Act
        let outcome = shell.add("Sample.Library", "Sample.Standard");
        let question = shell.files.shell.context.read(|app| StateRegistry::read(app, "shell.question")).unwrap_or_default();
        let while_asking = shell.text("Sample.Library");
        let number = question.get("id").and_then(Value::as_u64).unwrap_or_default().to_string();
        shell.run(ANSWER_QUESTION, &[("question", &number), ("answer", answer)]);

        // Assert
        assert!(matches!(outcome, CommandOutcome::Asked { .. }), "{outcome:?}");
        let asked = question.to_string();
        assert!(asked.contains("Sample.Library.csproj has unsaved edits, and this operation changes the file."), "{asked}");
        assert!(asked.contains("solution-explorer.save-project-file") && asked.contains("Save and Continue"), "{asked}");
        assert_eq!(while_asking, before, "nothing is written before the answer");
        let text = shell.text("Sample.Library");
        assert_eq!((text.contains("<!-- edited -->"), text.contains("ProjectReference")), (is_written, is_written), "answer: {answer}: {text}");
        assert_eq!(shell.referenced("Sample.Library").len(), usize::from(is_written), "answer: {answer}");
    }
}

/// Covers FILEOP-094: nothing is asked when nothing changes, and the harmless answer is registered as such.
#[test]
fn add_project_reference_when_nothing_changes_should_not_ask_about_unsaved_edits() {
    // Arrange
    let shell = ReferenceShell::new(0, &[("Sample.Library", &["Sample.Standard"])]).expect("the shell can be set up");
    let path = shell.path("Sample.Library");
    shell.run("file.open-file", &[("path", &path)]);
    shell.files.shell.edit(&path, "<Project />\n");

    // Act
    let outcome = shell.add("Sample.Library", "Sample.Standard");

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    let kinds = shell.files.shell.context.read(QuestionService::kinds);
    let kind = kinds.iter().find(|kind| kind.id == "solution-explorer.save-project-file").expect("the question is registered");
    assert!(kind.answers.iter().all(|answer| answer.permissions.is_empty()));
}

/// Covers REFS-020: at once and without a question, the selection goes to a neighbor, and the project stays in the solution.
#[test]
fn remove_when_a_reference_is_selected_should_take_it_out_and_select_a_neighbor() {
    // Arrange
    let names = ["Further0000", "Further0001", "Sample.Standard"];
    let shell = ReferenceShell::new(2, &[("Sample.Library", &names)]).expect("the shell can be set up");
    shell.run(SELECT_NODE, &[("node", &shell.reference_key("Sample.Library", "Further0001"))]);
    let steps = [(&["Further0000", "Sample.Standard"][..], "Sample.Standard"), (&["Further0000"][..], "Further0000"), (&[][..], "Dependencies")];

    for (left, selected) in steps {
        // Act
        let outcome = shell.run(REMOVE, &[]);

        // Assert
        assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
        assert_eq!(shell.referenced("Sample.Library"), left);
        assert_eq!(shell.files.shell.selected().as_deref(), Some(selected));
    }
    assert!(!shell.text("Sample.Library").contains("ItemGroup"), "{}", shell.text("Sample.Library"));
    assert!(!shell.files.shell.rows().iter().any(|row| row.trim() == "Projects"), "the group goes with its last reference");
    assert!(shell.files.shell.rows().iter().any(|row| row.trim() == "Further0001"), "the project itself stays");
}

/// Covers REFS-020 and REFS-051: with a node the selection has nothing to do with it.
#[test]
fn remove_when_a_node_is_given_should_leave_the_selection() {
    // Arrange
    let shell = ReferenceShell::new(0, &[("Sample.Library", &["Sample.Standard"])]).expect("the shell can be set up");
    shell.run(SELECT_NODE, &[("node", &shell.files.key("Sample.Listing"))]);

    // Act
    shell.run(REMOVE, &[("node", &shell.reference_key("Sample.Library", "Sample.Standard"))]);

    // Assert
    assert_eq!(shell.referenced("Sample.Library"), Vec::<String>::new());
    assert_eq!(shell.files.shell.selected().as_deref(), Some("Sample.Listing"));
}

/// Covers REFS-021: a reference that the project file does not name itself stays, the command is disabled, and Remove says why.
#[test]
fn remove_when_the_reference_comes_from_another_file_should_be_disabled_and_say_why() {
    // Arrange
    let shell = ReferenceShell::new(1, &[("Sample.Library", &["Sample.Standard", "Further0000"])]).expect("the shell can be set up");
    // The solution still has both references, as if an imported file named the first one.
    let path = shell.files.files.project_path("Sample.Library");
    write_project(&path, "<Project><ItemGroup><ProjectReference Include=\"..\\Further0000\\Further0000.csproj\" /></ItemGroup></Project>")
        .expect("the file can be written");
    let is_enabled = || shell.files.shell.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new(REMOVE)));

    // Act
    shell.run(SELECT_NODE, &[("node", &shell.reference_key("Sample.Library", "Further0000"))]);
    let for_its_own = is_enabled();
    let key = shell.reference_key("Sample.Library", "Sample.Standard");
    shell.run(SELECT_NODE, &[("node", &key)]);
    let for_an_imported = is_enabled();
    shell.run(REMOVE, &[("node", &key)]);

    // Assert
    assert_eq!((for_its_own, for_an_imported), (true, false));
    let message =
        "Sample.Standard is not named in Sample.Library.csproj itself, but in a file that it imports or through another project. Change it there first.";
    assert_eq!(shell.files.shell.status(), message);
    assert_eq!(shell.referenced("Sample.Library"), ["Further0000", "Sample.Standard"]);
}

/// Covers REFS-022: of two referenced projects with one name nobody can say which one the row means.
#[test]
fn remove_when_two_referenced_projects_have_the_name_should_refuse_and_point_to_the_dialog() {
    // Arrange
    let shell = ReferenceShell::with_solution(
        r#"<Project Path="Sample.Library/Sample.Library.csproj" /><Project Path="Sample.Standard/Sample.Standard.csproj" />
        <Project Path="Other/Sample.Standard.csproj" />"#,
    )
    .expect("the shell can be set up");
    let other = shell.files.files.path("Other/Sample.Standard.csproj");
    write_project(&other, "<Project />").expect("the file can be written");
    shell.add("Sample.Library", &format!("{};{}", shell.path("Sample.Standard"), other.to_string_lossy()));
    let before = shell.text("Sample.Library");

    // Act
    let outcome = shell.run(REMOVE, &[("node", &shell.reference_key("Sample.Library", "Sample.Standard"))]);

    // Assert
    assert_eq!(shell.files.results(), ["succeeded"], "{}", shell.failure());
    let message =
        "Sample.Library references several projects called Sample.Standard. Remove the right one with Add Project Reference..., which shows their paths.";
    assert_eq!(failed_message(&outcome), message);
    assert_eq!(shell.text("Sample.Library"), before);
}

/// Covers REFS-023: everything else cannot be removed yet, which is not shown as if it could.
#[test]
fn remove_when_the_node_is_no_reference_should_be_disabled_and_refuse() {
    // Arrange
    let shell = ReferenceShell::new(0, &[("Sample.Library", &["Sample.Standard"])]).expect("the shell can be set up");
    let library = shell.files.key("Sample.Library");
    let nodes = [library.clone(), format!("{library}/|dependencies"), format!("{library}/|dependencies/Projects"), format!("{library}/Models")];
    let before = shell.files.everything_on_disk();

    for node in nodes {
        // Act
        shell.run(SELECT_NODE, &[("node", &node)]);
        let is_enabled = shell.files.shell.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new(REMOVE)));
        let outcome = shell.run(REMOVE, &[("node", &node)]);

        // Assert
        assert!(!is_enabled, "case: {node}");
        assert!(failed_message(&outcome).ends_with("Only links and references to projects and packages can be removed so far."), "case: {node}: {outcome:?}");
    }
    assert_eq!((shell.files.everything_on_disk(), shell.files.operations().len()), (before, 0));
}

/// Covers REFS-020 and REFS-021 with the keys: Del removes the reference, and says why when it cannot.
#[test]
fn remove_when_delete_is_pressed_in_the_tree_should_act_on_the_reference() {
    // Arrange
    let mut shell = ReferenceShell::new(1, &[("Sample.Library", &["Further0000", "Sample.Standard"])]).expect("the shell can be set up");
    shell.run(SELECT_NODE, &[("node", &shell.reference_key("Sample.Library", "Further0000"))]);
    let mut window = shell.files.shell.open_window();

    // Act
    window.simulate_keystrokes("delete");
    window.run_until_parked();
    let after_the_first = shell.referenced("Sample.Library");
    let path = shell.files.files.project_path("Sample.Library");
    write_project(&path, "<Project />").expect("the file can be written");
    shell.run(SELECT_NODE, &[("node", &shell.files.key("Sample.Library"))]);
    shell.run(SELECT_NODE, &[("node", &shell.reference_key("Sample.Library", "Sample.Standard"))]);
    window.simulate_keystrokes("delete");
    window.run_until_parked();

    // Assert
    assert_eq!(after_the_first, ["Sample.Standard"]);
    assert_eq!(shell.referenced("Sample.Library"), ["Sample.Standard"]);
    assert!(shell.files.shell.status().contains("is not named in Sample.Library.csproj itself"), "{}", shell.files.shell.status());
}

/// Covers REFS-052: a project outside of the agent's folders is neither changed nor added, and a reference to one can go.
#[test]
fn project_references_when_an_agent_changes_them_should_stay_in_its_folders() {
    // Arrange
    let elsewhere = TempDir::new().expect("a temporary folder can be created");
    let outside = elsewhere.path().join("Outside").join("Outside.csproj");
    write_project(&outside, "<Project />").expect("the file can be written");
    let solution = format!(
        r#"<Project Path="Sample.Library/Sample.Library.csproj" /><Project Path="Sample.Standard/Sample.Standard.csproj" /><Project Path="{}" />"#,
        outside.to_string_lossy()
    );
    let shell = ReferenceShell::with_solution(&solution).expect("the shell can be set up");
    let library = shell.files.key("Sample.Library");
    let outside_path = outside.to_string_lossy().into_owned();
    let unknown = |name: &str| format!("{name} is not a project of this solution, or it lies outside the folders AI agents may use.");

    // Act
    let by_name = shell.run_as_an_agent(ADD_PROJECT_REFERENCE, &[("node", &library), ("projects", "Outside")]);
    let by_path = shell.run_as_an_agent(ADD_PROJECT_REFERENCE, &[("node", &library), ("projects", &outside_path)]);
    let of_the_outside = shell.run_as_an_agent(ADD_PROJECT_REFERENCE, &[("node", &format!("project|{outside_path}")), ("projects", "Sample.Library")]);
    let after_the_agent = shell.files.operations().len();
    shell.add("Sample.Library", "Outside");
    let by_a_person = shell.referenced("Sample.Library");
    let reference = shell.reference_key("Sample.Library", "Outside");
    let without_permission = shell.run_as_an_agent(REMOVE, &[("node", &reference)]);
    let after_the_refusal = shell.referenced("Sample.Library");
    shell.run_as_an_agent_with(&[DELETE_FILES.name], REMOVE, &[("node", &reference)]);

    // Assert
    assert_eq!((failed_message(&by_name), failed_message(&by_path)), (unknown("Outside").as_str(), unknown(&outside_path).as_str()));
    assert_eq!(failed_message(&of_the_outside), OUTSIDE);
    assert_eq!((after_the_agent, by_a_person.clone()), (0, vec!["Outside".to_owned()]));
    assert!(failed_message(&without_permission).contains(DELETE_FILES.name), "{without_permission:?}");
    assert_eq!(after_the_refusal, by_a_person);
    assert_eq!(fs::read_to_string(&outside).ok().as_deref(), Some("<Project />"));
    assert_eq!(shell.referenced("Sample.Library"), Vec::<String>::new());
}

/// Covers REFS-007 and the edge cases: a project whose file is missing cannot be added.
#[test]
fn add_project_reference_when_the_file_of_the_project_is_missing_should_refuse() {
    // Arrange
    let shell = ReferenceShell::new(1, &[]).expect("the shell can be set up");
    fs::remove_file(shell.files.files.project_path("Further0000")).expect("the file can be removed");
    let before = shell.text("Sample.Library");

    // Act
    shell.add("Sample.Library", "Further0000");

    // Assert
    assert_eq!((shell.files.results(), shell.text("Sample.Library")), (vec!["failed".to_owned()], before));
    assert_eq!(shell.files.shell.status(), "Further0000 cannot be added, because its file is missing.");
}

/// Covers REFS-030, REFS-023 and SECTX-012: the menus of a reference and of a project have the rows of this feature, and the main menu Project too.
#[test]
fn context_menu_when_a_reference_or_a_project_is_selected_should_have_the_rows() {
    // Arrange
    let shell = ReferenceShell::new(0, &[("Sample.Library", &["Sample.Standard"])]).expect("the shell can be set up");
    let menu_of = |node: &str| {
        shell.run(SELECT_NODE, &[("node", node)]);
        shell.files.shell.state().get("contextMenu").cloned().unwrap_or_default().to_string()
    };

    // Act
    let of_the_reference = menu_of(&shell.reference_key("Sample.Library", "Sample.Standard"));
    let of_the_project = menu_of(&shell.files.key("Sample.Library"));
    let solution = shell.files.shell.solution.clone();
    let is_registered = shell.files.shell.context.update(|app| register_shell_states(app, &solution)).is_ok();
    let menus = shell.files.shell.context.read(|app| StateRegistry::read(app, "shell.menus")).unwrap_or_default();

    // Assert
    for row in ["Navigate to Project", "\"Remove\"", "View in Object Browser", "Scope to This", "Copy Full Path", "Open Containing Folder", "Properties"] {
        assert!(of_the_reference.contains(row), "{row}: {of_the_reference}");
    }
    assert!(of_the_project.contains("Project Reference...") && of_the_project.contains("Set as Startup Project"), "{of_the_project}");
    let project_menu = menus.to_string();
    assert!(
        is_registered && project_menu.contains(ADD_PROJECT_REFERENCE) && project_menu.contains("solution-explorer.set-as-startup-project"),
        "{project_menu}"
    );
}

/// Covers MCPOPTIONS-061 and MCPOPTIONS-067: a project file is one that the build reads, so an agent's change of its references is noted on the disk before it
/// is written, where a later session finds it. When it cannot be noted, nothing is written. A person's change needs no note.
#[test]
fn add_project_reference_when_it_cannot_be_noted_should_write_nothing_for_an_agent() {
    for (is_agent, can_note) in [(true, false), (false, false), (true, true)] {
        // Arrange
        let shell = ReferenceShell::new(0, &[]).expect("the shell can be set up");
        let private = TempDir::new().expect("a temporary folder can be created");
        let computer = private.path().join("Computer");
        if !can_note {
            fs::write(&computer, "a file where the folder should be").expect("the file can be written");
        }
        shell.files.shell.context.update(|app| SolutionState::start(app, Some(computer.join("Rustide"))));
        let before = shell.text("Sample.Library");
        let node = shell.files.key("Sample.Library");

        // Act
        if is_agent {
            shell.run_as_an_agent_with(&[], ADD_PROJECT_REFERENCE, &[("node", &node), ("projects", "Sample.Standard")]);
        } else {
            shell.add("Sample.Library", "Sample.Standard");
        }

        // Assert
        let later = EvaluationGate::default();
        later.keep_notes(Some(&computer.join("Rustide")));
        let clearance = later.decide(EvaluationCause::Rustide, EvaluationWork::Load).expect("this session has seen no write");
        let later_waits = clearance.for_solution(&shell.files.files.path("SampleSolution.slnx")).still_holds().is_err();
        let is_written = shell.text("Sample.Library") != before;
        assert_eq!(is_written, !is_agent || can_note, "agent: {is_agent}, can note: {can_note}: {}", shell.failure());
        assert_eq!(shell.failure().contains("could not note"), !is_written, "agent: {is_agent}, can note: {can_note}: {}", shell.failure());
        assert!(!can_note || later_waits, "a later session knows nothing of what the agent has written");
    }
}
