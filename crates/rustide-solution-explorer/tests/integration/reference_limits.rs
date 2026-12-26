//! Integration tests for what an agent may do with references between projects (specs/solution-explorer/references.md, REFS-052, REFS-054, REFS-055 and
//! REFS-057): its folders, however a project is named, Delete Files for taking a reference away, and what happens when the solution goes meanwhile.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use rustide_commands::CommandOutcome;
use rustide_testkit::link_folder;
use rustide_user_interface::{
    DELETE_FILES, Evaluations, StateRegistry,
    fixtures::{switch_agent_permissions_off, switch_mcp},
};
use rustide_workspace::{EvaluationWork, fixtures::SampleSolutionFolder};
use serde_json::Value;
use tempfile::TempDir;

use crate::reference_shell::{ADD_PROJECT_REFERENCE, CONFIRM_REFERENCES, REMOVE, ReferenceShell, TOGGLE_REFERENCE, failed_message, write_project};

/// What an agent is told about a file outside of its folders.
const OUTSIDE: &str = "This did not run. The file is outside the folders AI agents may use.";

/// The command that answers a question.
const ANSWER_QUESTION: &str = "window.answer-question";

/// The project that the tests change.
const LIBRARY: &str = "Sample.Library";

/// A project of the solution that references nothing.
const STANDARD: &str = "Sample.Standard";

/// The ways to take a reference away that begin with a command: in the tree, and in the dialog.
const WAYS_TO_REMOVE: [&str; 2] = [REMOVE, CONFIRM_REFERENCES];

/// Returns the shell with [`LIBRARY`], [`STANDARD`] and the project whose file is at `outside`, none of which references another one.
///
/// # Errors
///
/// Returns why the shell or the solution could not be set up.
fn shell_beside(outside: &Path) -> Result<ReferenceShell, String> {
    ReferenceShell::with_projects(|files| {
        Ok([files.project_path(LIBRARY), files.project_path(STANDARD), outside.to_path_buf()].into_iter().map(|path| (path, Vec::new())).collect())
    })
}

/// Returns the shell in which [`LIBRARY`] references [`STANDARD`], with everything ready for the command `way` to take that away: the dialog is open, with the
/// check that a person has turned over, when `way` is its OK.
///
/// # Errors
///
/// Returns why the shell or the solution could not be set up.
fn shell_about_to_remove(way: &str) -> Result<ReferenceShell, String> {
    let shell = ReferenceShell::new(0, &[(LIBRARY, &[STANDARD])])?;
    if way == CONFIRM_REFERENCES {
        shell.open(LIBRARY);
        shell.toggle(STANDARD);
    }
    Ok(shell)
}

/// Returns the arguments with which the command `way` takes the reference of [`LIBRARY`] to [`STANDARD`] away, whose key is `key`.
fn arguments_of<'key>(way: &str, key: &'key str) -> Vec<(&'static str, &'key str)> {
    if way == REMOVE { vec![("node", key)] } else { Vec::new() }
}

/// Opens the project file of [`LIBRARY`] in `shell` and gives it an edit that is not saved, which keeps the reference to [`STANDARD`].
fn edit_the_project_file(shell: &ReferenceShell) {
    let path = shell.path(LIBRARY);
    let edited = format!("<!-- edited -->\n{}", shell.text(LIBRARY));
    shell.run("file.open-file", &[("path", &path)]);
    shell.files.shell.edit(&path, &edited);
}

/// Returns the number of the question that is open in `shell`, or an empty text when there is none.
fn open_question(shell: &ReferenceShell) -> String {
    let question = shell.files.shell.context.read(|app| StateRegistry::read(app, "shell.question")).unwrap_or_default();
    question.get("id").and_then(Value::as_u64).map_or_default(|number| number.to_string())
}

/// Covers REFS-054: a name that a project in the agent's folders has means that one, also when a project outside has it too. The answer does not tell that
/// there is another one.
#[test]
fn add_project_reference_when_a_project_outside_has_the_same_name_should_add_the_one_in_the_agents_folders() {
    // Arrange
    let elsewhere = TempDir::new().expect("a temporary folder can be created");
    let outside = elsewhere.path().join("Outside").join("Sample.Standard.csproj");
    let shell = shell_beside(&outside).expect("the shell can be set up");

    // Act
    let outcome = shell.run_as_an_agent(ADD_PROJECT_REFERENCE, &[("node", &shell.files.key(LIBRARY)), ("projects", STANDARD)]);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    let text = shell.text(LIBRARY);
    assert!(text.contains(r"..\Sample.Standard\Sample.Standard.csproj") && !text.contains("Outside"), "{text}");
}

/// Covers REFS-052 and REFS-054: whether a project outside is in the solution, is only on the disk or is nowhere, an agent gets the same sentence, however it
/// is named.
#[test]
fn add_project_reference_when_an_agent_names_what_is_outside_should_not_tell_whether_it_is_there() {
    // Arrange
    let elsewhere = TempDir::new().expect("a temporary folder can be created");
    let outside = elsewhere.path().join("Outside").join("Outside.csproj");
    let beside = elsewhere.path().join("Beside").join("Beside.csproj");
    write_project(&beside, "<Project />").expect("the file can be written");
    let shell = shell_beside(&outside).expect("the shell can be set up");
    let elsewhere_name = elsewhere.path().file_name().expect("the folder has a name").to_string_lossy().into_owned();
    let from_inside = shell.files.files.path("Sample.Standard").join("..").join("..").join(elsewhere_name).join("Outside").join("Outside.csproj");
    let named = [
        "Nowhere".to_owned(),
        "Outside".to_owned(),
        "outside".to_owned(),
        outside.to_string_lossy().into_owned(),
        beside.to_string_lossy().into_owned(),
        elsewhere.path().join("Nowhere.csproj").to_string_lossy().into_owned(),
        from_inside.to_string_lossy().into_owned(),
    ];
    let before = shell.text(LIBRARY);

    for name in named {
        // Act
        let outcome = shell.run_as_an_agent(ADD_PROJECT_REFERENCE, &[("node", &shell.files.key(LIBRARY)), ("projects", &name)]);

        // Assert
        let expected = format!("{name} is not a project of this solution, or it lies outside the folders AI agents may use.");
        assert_eq!(failed_message(&outcome), expected, "case: {name}: {outcome:?}");
        assert_eq!((shell.text(LIBRARY), shell.files.operations().len()), (before.clone(), 0), "case: {name}");
    }
}

/// Covers REFS-054 and REFS-012: another spelling of a path leads to the same project, which is referenced once.
#[test]
fn add_project_reference_when_an_agent_spells_a_path_differently_should_find_the_project_and_add_it_once() {
    // Arrange
    let shell = ReferenceShell::new(0, &[]).expect("the shell can be set up");
    let folder = shell.files.files.path(LIBRARY);
    let with_parents = folder.join("..").join(STANDARD).join("Sample.Standard.csproj").to_string_lossy().into_owned();
    let mut spellings = vec![with_parents];
    if shell.files.files.path("SAMPLE.STANDARD").exists() {
        spellings.push(shell.path(STANDARD).to_uppercase());
    }
    spellings.push(shell.path(STANDARD));
    let mut problems = Vec::new();

    for spelling in spellings {
        // Act
        let outcome = shell.run_as_an_agent(ADD_PROJECT_REFERENCE, &[("node", &shell.files.key(LIBRARY)), ("projects", &spelling)]);

        // Assert
        let is_there_once = shell.text(LIBRARY).matches("<ProjectReference").count() == 1 && shell.referenced(LIBRARY) == [STANDARD];
        if !is_there_once || !failed_message(&outcome).is_empty() {
            problems.push(format!("case: {spelling}: {outcome:?}: {}", shell.text(LIBRARY)));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// Covers REFS-052, REFS-054 and FILEOP-212: only the disk knows that a project file lies outside behind a link. Then the operation of an agent fails, whether
/// that file would be changed or added, and nothing is written.
#[test]
fn add_project_reference_when_a_link_leads_out_of_the_agents_folders_should_fail_and_write_nothing() {
    // Arrange
    let elsewhere = TempDir::new().expect("a temporary folder can be created");
    let link_and_projects = |files: &SampleSolutionFolder| -> io::Result<Vec<(PathBuf, Vec<PathBuf>)>> {
        link_folder(elsewhere.path(), &files.path("Linked"))?;
        Ok([files.project_path(LIBRARY), files.path("Linked/Linked.csproj")].into_iter().map(|path| (path, Vec::new())).collect())
    };
    let shell = ReferenceShell::with_projects(link_and_projects).expect("the shell can be set up");
    let texts = || (shell.text(LIBRARY), fs::read_to_string(elsewhere.path().join("Linked.csproj")).unwrap_or_default());
    let before = texts();
    let linked = format!("project|{}", shell.files.files.path("Linked/Linked.csproj").to_string_lossy());
    let cases = [("added", shell.files.key(LIBRARY), "Linked"), ("changed", linked, LIBRARY)];

    for (index, (case, node, added)) in cases.into_iter().enumerate() {
        // Act
        let outcome = shell.run_as_an_agent(ADD_PROJECT_REFERENCE, &[("node", &node), ("projects", added)]);

        // Assert
        assert_eq!((shell.files.results().len(), shell.failure().as_str()), (index + 1, OUTSIDE), "case: {case}: {outcome:?}");
        assert_eq!(texts(), before, "case: {case}");
    }
}

/// Covers REFS-055 and MCPOPTIONS-041: a person removes a reference, and Rustide asks about the unsaved edits of the project file. An agent that answers for
/// the person would take the reference away, so it needs Delete Files. Refused, it leaves the question open.
#[test]
fn answer_question_when_an_agent_answers_what_takes_a_reference_away_should_need_delete_files() {
    for way in WAYS_TO_REMOVE {
        // Arrange
        let shell = shell_about_to_remove(way).expect("the shell can be set up");
        edit_the_project_file(&shell);
        let before = shell.text(LIBRARY);
        let key = shell.reference_key(LIBRARY, STANDARD);
        let asked = shell.run(way, &arguments_of(way, &key));
        let question = open_question(&shell);
        let answer = [("question", question.as_str()), ("answer", "save")];
        shell.switch_on(&[]);

        // Act
        let refused = shell.run_as_an_agent(ANSWER_QUESTION, &answer);
        let after_the_refusal = (open_question(&shell), shell.text(LIBRARY));
        shell.run_as_an_agent_with(&[DELETE_FILES.name], ANSWER_QUESTION, &answer);

        // Assert
        assert!(matches!(asked, CommandOutcome::Asked { .. }), "case: {way}: {asked:?}");
        assert!(failed_message(&refused).contains(DELETE_FILES.name), "case: {way}: {refused:?}");
        assert_eq!(after_the_refusal, (question.clone(), before), "case: {way}: the question stays open and nothing is written");
        assert_eq!(shell.referenced(LIBRARY), Vec::<String>::new(), "case: {way}: with the permission the reference goes");
    }
}

/// Covers REFS-013 and REFS-055: the same answer stays harmless when nothing is taken away after it.
#[test]
fn answer_question_when_an_agent_answers_what_adds_a_reference_should_need_nothing() {
    // Arrange
    let shell = ReferenceShell::new(0, &[]).expect("the shell can be set up");
    edit_the_project_file(&shell);
    shell.add(LIBRARY, STANDARD);
    let question = open_question(&shell);

    // Act
    let outcome = shell.run_as_an_agent(ANSWER_QUESTION, &[("question", &question), ("answer", "save")]);

    // Assert
    assert_eq!(failed_message(&outcome), "");
    let text = shell.text(LIBRARY);
    assert!(text.contains("<!-- edited -->") && text.contains("Sample.Standard.csproj"), "{text}");
}

/// Covers REFS-055 and MCPOPTIONS-041: Delete Files is switched off while the question that the agent itself has caused is open.
#[test]
fn answer_question_when_delete_files_was_switched_off_meanwhile_should_refuse_and_write_nothing() {
    for way in WAYS_TO_REMOVE {
        // Arrange
        let shell = shell_about_to_remove(way).expect("the shell can be set up");
        edit_the_project_file(&shell);
        let before = shell.text(LIBRARY);
        let key = shell.reference_key(LIBRARY, STANDARD);
        let asked = shell.run_as_an_agent_with(&[DELETE_FILES.name], way, &arguments_of(way, &key));
        let question = open_question(&shell);

        // Act
        let refused = shell.run_as_an_agent(ANSWER_QUESTION, &[("question", &question), ("answer", "save")]);

        // Assert
        assert!(matches!(asked, CommandOutcome::Asked { .. }), "case: {way}: {asked:?}");
        assert!(failed_message(&refused).contains(DELETE_FILES.name), "case: {way}: {refused:?}");
        assert_eq!((open_question(&shell), shell.text(LIBRARY)), (question, before), "case: {way}");
    }
}

/// Covers REFS-055, MCPOPTIONS-041 and MCPOPTIONS-043: Delete Files, or MCP itself, is switched off after the command has started and before the file is
/// written. The operation fails and says which of them is off.
#[test]
fn remove_when_the_permission_is_switched_off_before_the_file_is_written_should_fail_and_write_nothing() {
    let mut problems = Vec::new();
    for way in WAYS_TO_REMOVE {
        for (is_mcp, reason) in [(false, DELETE_FILES.name), (true, "MCP was switched off meanwhile")] {
            // Arrange
            let shell = shell_about_to_remove(way).expect("the shell can be set up");
            let before = shell.text(LIBRARY);
            let key = shell.reference_key(LIBRARY, STANDARD);
            shell.switch_on(&[DELETE_FILES.name]);

            // Act
            let started = shell.start_as_an_agent(way, &arguments_of(way, &key));
            shell.files.shell.context.update(|app| if is_mcp { switch_mcp(app, false) } else { switch_agent_permissions_off(app, &[DELETE_FILES.name]) });
            shell.files.shell.context.run_until_parked();

            // Assert
            assert!(matches!(started, CommandOutcome::Started { .. }), "case: {way}, MCP: {is_mcp}: {started:?}");
            let is_untouched = shell.text(LIBRARY) == before && shell.referenced(LIBRARY) == [STANDARD];
            if !is_untouched || shell.files.results() != ["failed"] || !shell.failure().contains(reason) {
                problems.push(format!("case: {way}, MCP: {is_mcp}: the file is untouched: {is_untouched}: {:?}", shell.files.operations()));
            }
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// Covers REFS-052 and REFS-055: an agent takes a reference to a project outside away with OK, after a person has unchecked it. Only the project's own file
/// changes.
#[test]
fn confirm_references_when_a_person_has_unchecked_a_project_outside_should_let_an_agent_with_delete_files_remove_it() {
    // Arrange
    let elsewhere = TempDir::new().expect("a temporary folder can be created");
    let outside = elsewhere.path().join("Outside").join("Outside.csproj");
    let references_it = |files: &SampleSolutionFolder| Ok(vec![(files.project_path(LIBRARY), vec![outside.clone()]), (outside.clone(), Vec::new())]);
    let shell = ReferenceShell::with_projects(references_it).expect("the shell can be set up");
    let text_outside = fs::read_to_string(&outside).unwrap_or_default();
    shell.open(LIBRARY);
    shell.run(TOGGLE_REFERENCE, &[("project", &outside.to_string_lossy())]);
    shell.switch_on(&[]);

    // Act
    let refused = shell.run_as_an_agent(CONFIRM_REFERENCES, &[]);
    let after_the_refusal = shell.text(LIBRARY);
    shell.run_as_an_agent_with(&[DELETE_FILES.name], CONFIRM_REFERENCES, &[]);

    // Assert
    assert!(failed_message(&refused).contains(DELETE_FILES.name), "{refused:?}");
    assert!(after_the_refusal.contains("Outside.csproj"), "{after_the_refusal}");
    assert_eq!((shell.text(LIBRARY).contains("Outside.csproj"), fs::read_to_string(&outside).unwrap_or_default()), (false, text_outside));
}

/// Covers REFS-057: at each moment of an operation, whoever does it, a person closes the solution or opens another one. The project file is as it was or has
/// the whole change, the operation has ended, and the other solution has nothing of it and can be worked with.
#[test]
fn add_project_reference_when_the_solution_goes_at_any_moment_should_not_touch_the_next_one() {
    for (is_an_agents, opens_another) in [(true, false), (true, true), (false, true)] {
        let mut has_ended_before = false;
        let mut steps = 0;
        while !has_ended_before {
            // Arrange
            let case = format!("an agent's: {is_an_agents}, another solution: {opens_another}, after {steps} steps");
            let mut shell = ReferenceShell::new(0, &[]).expect("the shell can be set up");
            let before = shell.text(LIBRARY);
            let other = SampleSolutionFolder::new(0).expect("the files can be written");
            let other_text = || fs::read_to_string(other.project_path(LIBRARY)).unwrap_or_default();
            let other_before = other_text();
            let key = shell.files.key(LIBRARY);
            let arguments = [("node", key.as_str()), ("projects", STANDARD)];
            if is_an_agents {
                shell.start_as_an_agent(ADD_PROJECT_REFERENCE, &arguments);
            } else {
                shell.files.shell.start(ADD_PROJECT_REFERENCE, &arguments);
            }
            has_ended_before = !(0..steps).all(|_| shell.files.shell.context.executor().tick());

            // Act
            if opens_another {
                let (load, solution) = (other.load(), shell.files.shell.solution.clone());
                solution.update(&mut shell.files.shell.context, |service, service_context| service.open_load(load, service_context));
                other.finish_everything();
            } else {
                shell.files.shell.start("file.close-solution", &[]);
            }
            shell.files.shell.context.run_until_parked();

            // Assert
            let text = shell.text(LIBRARY);
            let is_whole = text.contains(r#"<ProjectReference Include="..\Sample.Standard\Sample.Standard.csproj" />"#) && text.contains("</Project>");
            assert!(text == before || is_whole, "{case}: {text}");
            assert!(shell.files.results().iter().all(|result| !result.is_empty()), "{case}: {:?}", shell.files.operations());
            assert_eq!(other_text(), other_before, "{case}");
            if opens_another {
                let node = format!("project|{}", other.project_path(LIBRARY).to_string_lossy());
                shell.run("solution-explorer.expand-all-descendants", &[("node", &node)]);
                assert_eq!(shell.referenced(LIBRARY), Vec::<String>::new(), "{case}");
                shell.run(ADD_PROJECT_REFERENCE, &[("node", &node), ("projects", STANDARD)]);
                assert!(other_text().contains("Sample.Standard.csproj"), "{case}: {:?}", shell.files.operations());
            }
            steps += 1;
        }
        assert!(steps > 1, "the operation takes more than one step");
    }
}

/// Covers REFS-053 and REFS-057, as NEWPROJ-072 has it for added projects: an agent adds a reference, and a person answers the question about the unsaved
/// edits. The change stays the agent's, so it waits for a person before Rustide evaluates it. One that a person has begun does not.
#[test]
fn answer_question_when_a_person_answers_for_a_reference_of_an_agent_should_leave_it_the_agents() {
    for is_an_agents in [true, false] {
        // Arrange
        let shell = ReferenceShell::new(0, &[]).expect("the shell can be set up");
        edit_the_project_file(&shell);
        shell.switch_on(&[]);
        let key = shell.files.key(LIBRARY);
        let arguments = [("node", key.as_str()), ("projects", STANDARD)];
        let asked = if is_an_agents { shell.run_as_an_agent(ADD_PROJECT_REFERENCE, &arguments) } else { shell.run(ADD_PROJECT_REFERENCE, &arguments) };

        // Act
        shell.run(ANSWER_QUESTION, &[("question", &open_question(&shell)), ("answer", "save")]);

        // Assert
        assert!(matches!(asked, CommandOutcome::Asked { .. }), "an agent's: {is_an_agents}: {asked:?}");
        assert_eq!(shell.referenced(LIBRARY), [STANDARD], "an agent's: {is_an_agents}");
        let is_waiting = shell.files.shell.context.update(|app| Evaluations::clear_for_rustide(app, EvaluationWork::Load).is_err());
        assert_eq!(is_waiting, is_an_agents, "an agent's: {is_an_agents}");
    }
}

/// Covers REFS-055 and MCPOPTIONS-041: an agent takes a reference away, and Delete Files is off by the time a person answers the question about the unsaved
/// edits. The person's answer lends the agent nothing: nothing is written, also not the edits.
#[test]
fn answer_question_when_a_person_answers_for_an_agent_without_delete_files_should_write_nothing() {
    for way in WAYS_TO_REMOVE {
        // Arrange
        let shell = shell_about_to_remove(way).expect("the shell can be set up");
        edit_the_project_file(&shell);
        let before = shell.text(LIBRARY);
        let key = shell.reference_key(LIBRARY, STANDARD);
        let asked = shell.run_as_an_agent_with(&[DELETE_FILES.name], way, &arguments_of(way, &key));

        // Act
        let answered = shell.run(ANSWER_QUESTION, &[("question", &open_question(&shell)), ("answer", "save")]);

        // Assert
        assert!(matches!(asked, CommandOutcome::Asked { .. }), "case: {way}: {asked:?}");
        assert_eq!(shell.text(LIBRARY), before, "case: {way}: {answered:?}");
    }
}
