//! Tests for what unloading projects must never do: lose edits, or do something for an agent that it may not do (specs/solution-explorer/context-menus.md,
//! SECTX-050, SECTX-057, SECTX-058 and SECTX-060; QUESTION-062 and QUESTION-070; MCPOPTIONS-041 and MCPOPTIONS-059), written from the specification by a
//! session that knows no implementation.

use std::{fs, path::Path};

use rustide_commands::CommandOutcome;
use rustide_user_interface::{
    DELETE_FILES, DISCARD_UNSAVED_WORK, OPEN_SOLUTIONS, OUTSIDE_REFUSAL, RUN_PROGRAMS, StateRegistry, fixtures::switch_mcp, main_document_well,
};
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::reference_shell::ReferenceShell;

/// The command that unloads projects.
const UNLOAD: &str = "solution-explorer.unload-project";

/// The command that loads projects.
const RELOAD: &str = "solution-explorer.reload-project";

/// The command that answers a question.
const ANSWER: &str = "window.answer-question";

/// The kind of the question before projects are unloaded or loaded again.
const KIND: &str = "documents.save-changes-before-unloading";

/// The fields that the state of the question always has (QUESTION-060).
const QUESTION_FIELDS: [&str; 11] = ["id", "kind", "title", "question", "note", "answers", "items", "itemCount", "firstItem", "isUserOnly", "causedBy"];

/// The project that is unloaded, which references [`STANDARD`].
const LIBRARY: &str = "Sample.Library";

/// Another project.
const STANDARD: &str = "Sample.Standard";

/// The file of [`LIBRARY`] that is opened second.
const SECOND: &str = "Sample.Library/Services/OrderService.cs";

/// The file of [`LIBRARY`] that is opened last.
const THIRD: &str = "Sample.Library/Third.cs";

/// The files of [`LIBRARY`], in the order in which they are opened.
const FILES: [&str; 3] = ["Sample.Library/Models/Customer.cs", SECOND, THIRD];

/// The names of [`FILES`].
const NAMES: [&str; 3] = ["Customer.cs", "OrderService.cs", "Third.cs"];

/// The unsaved text of each document.
const EDITED: &str = "// edited";

/// Returns the shell with every file of [`FILES`] open and with unsaved edits.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn shell_with_edits() -> Result<ReferenceShell, String> {
    let shell = ReferenceShell::new(0, &[(LIBRARY, &[STANDARD])])?;
    fs::write(shell.files.files.path(THIRD), "").map_err(|error| error.to_string())?;
    shell.files.files.evaluate_project(LIBRARY);
    shell.files.shell.context.run_until_parked();
    FILES.iter().for_each(|name| open_and_edit(&shell, &shell.files.files.path(name)));
    Ok(shell)
}

/// Opens the file at `path` and gives it the unsaved text [`EDITED`].
fn open_and_edit(shell: &ReferenceShell, path: &Path) {
    let path = path.to_string_lossy();
    shell.run("file.open-file", &[("path", &path)]);
    shell.files.shell.edit(&path, EDITED);
}

/// Returns the names of the open documents, each with whether it has unsaved edits.
fn documents(shell: &ReferenceShell) -> Vec<(String, bool)> {
    let open = shell.files.shell.context.read(|app| {
        let well = main_document_well(app)?;
        let name = |path: &Path| path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        Some(well.read(app).documents().into_iter().map(|entry| (name(entry.path()), entry.is_dirty(app))).collect())
    });
    open.unwrap_or_default()
}

/// Returns what [`documents`] returns while every file of [`FILES`] is open and has unsaved edits: the one opened last comes first (DOCWELL-004).
fn all_edited() -> Vec<(String, bool)> {
    NAMES.into_iter().rev().map(|name| (name.to_owned(), true)).collect()
}

/// Returns the texts that [`FILES`] have on the disk.
fn on_disk(shell: &ReferenceShell) -> [Option<String>; 3] {
    FILES.map(|name| shell.files.text(name))
}

/// Returns whether `project` is unloaded, as its row says; `None` when it has no row.
fn is_unloaded(shell: &ReferenceShell, project: &str) -> Option<bool> {
    let has_row = |text: &str| shell.files.shell.row(text).is_some();
    if has_row(&format!("{project} (unloaded)")) { Some(true) } else { has_row(project).then_some(false) }
}

/// Returns the state of the question, which has all of its fields also while none is open (QUESTION-060).
fn question(shell: &ReferenceShell) -> Value {
    shell.files.shell.context.read(|app| StateRegistry::read(app, "shell.question")).unwrap_or_default()
}

/// Returns the fields of the question's state that are missing or tell of a question. There are none while no question is open: every field is there then, and
/// null or empty (QUESTION-060).
fn told_of_a_question(shell: &ReferenceShell) -> Vec<String> {
    let state = question(shell);
    let missing = QUESTION_FIELDS.into_iter().filter(|name| state.get(name).is_none()).map(|name| format!("{name} is missing"));
    let is_empty = |name: &str, value: &Value| match value {
        Value::Null => true,
        Value::String(text) => text.is_empty(),
        Value::Array(entries) => entries.is_empty(),
        Value::Number(number) => ["itemCount", "firstItem"].contains(&name) && number.as_u64() == Some(0),
        Value::Bool(_) | Value::Object(_) => false,
    };
    let filled = state.as_object().into_iter().flatten().filter(|(name, value)| !is_empty(name, value)).map(|(name, value)| format!("{name} is {value}"));
    missing.chain(filled).collect()
}

/// Returns the number of the open question, or an empty text when none is open.
fn number(shell: &ReferenceShell) -> String {
    question(shell).get("id").and_then(Value::as_u64).map_or_default(|number| number.to_string())
}

/// Unloads `project` as a person does.
fn unload(shell: &ReferenceShell, project: &str) -> CommandOutcome {
    shell.run(UNLOAD, &[("node", &shell.files.key(project))])
}

/// Gives `answer` to the open question as a person does.
fn answer(shell: &ReferenceShell, answer: &str) -> CommandOutcome {
    shell.run(ANSWER, &[("question", &number(shell)), ("answer", answer)])
}

/// Returns whether `outcome` is a refusal that contains `reason`.
fn is_refused_for(outcome: &CommandOutcome, reason: &str) -> bool {
    matches!(outcome, CommandOutcome::Failed { message } if message.contains(reason))
}

/// Covers SECTX-057: Cancel unloads none of the projects, closes nothing, writes nothing and leaves every edit.
#[test]
fn unload_project_when_the_question_is_cancelled_should_change_nothing() {
    // Arrange
    let shell = shell_with_edits().expect("the shell can be set up");
    let (texts, rows) = (on_disk(&shell), shell.files.shell.rows());
    let nodes = [shell.files.key(STANDARD), shell.files.key(LIBRARY)].join(";");

    // Act
    let outcome = shell.run(UNLOAD, &[("nodes", &nodes)]);
    let while_asking = (documents(&shell), shell.files.shell.rows());
    let cancelled = answer(&shell, "cancel");

    // Assert
    assert!(!matches!(outcome, CommandOutcome::Failed { .. }), "{outcome:?}");
    assert_eq!(cancelled, CommandOutcome::Completed);
    assert_eq!(while_asking, (all_edited(), rows.clone()));
    assert_eq!((documents(&shell), shell.files.shell.rows(), on_disk(&shell)), (all_edited(), rows, texts));
}

/// Covers SECTX-057: Save writes every document of the project, and only then is it unloaded.
#[test]
fn unload_project_when_the_answer_is_save_should_write_every_document_first() {
    // Arrange
    let shell = shell_with_edits().expect("the shell can be set up");
    let gate = shell.files.shell.hold_saving();
    unload(&shell, LIBRARY);

    // Act
    answer(&shell, "save");
    let while_saving = (is_unloaded(&shell, LIBRARY), documents(&shell).len());
    drop(gate);
    shell.files.shell.context.run_until_parked();

    // Assert
    assert_eq!(while_saving, (Some(false), FILES.len()));
    assert_eq!(on_disk(&shell), FILES.map(|_| Some(EDITED.to_owned())));
    assert_eq!((is_unloaded(&shell, LIBRARY), documents(&shell)), (Some(true), Vec::new()));
}

/// Covers SECTX-057: the second of three documents cannot be written. Nothing is unloaded, what was not saved is still open with its edits, and the status bar
/// says that something went wrong.
#[test]
fn unload_project_when_a_document_cannot_be_saved_should_unload_nothing_and_lose_no_edit() {
    // Arrange
    let shell = shell_with_edits().expect("the shell can be set up");
    let blocked = shell.files.files.path(SECOND);
    fs::remove_file(&blocked).and_then(|()| fs::create_dir(&blocked)).expect("a folder can take the place of the file");
    unload(&shell, LIBRARY);
    let status = shell.files.shell.status();

    // Act
    answer(&shell, "save");

    // Assert
    let open = documents(&shell);
    assert_eq!(is_unloaded(&shell, LIBRARY), Some(false));
    assert!(open.contains(&("OrderService.cs".to_owned(), true)), "{open:?}");
    for (name, text) in NAMES.into_iter().zip(on_disk(&shell)) {
        let has_edit = open.contains(&(name.to_owned(), true));
        assert!(has_edit || text.as_deref() == Some(EDITED), "the edit of {name} is lost: {open:?}");
        assert!(has_edit || open.contains(&(name.to_owned(), false)), "{name} was closed although the project stays: {open:?}");
    }
    assert_ne!(shell.files.shell.status(), status, "the person is told");
}

/// Covers SECTX-050 with SECTX-057: the project file of an unloaded project has unsaved edits. Cancel loads nothing and leaves them.
#[test]
fn reload_project_when_the_question_about_its_file_is_cancelled_should_leave_it_unloaded_and_edited() {
    // Arrange
    let shell = ReferenceShell::new(0, &[(LIBRARY, &[STANDARD])]).expect("the shell can be set up");
    unload(&shell, LIBRARY);
    open_and_edit(&shell, &shell.files.files.project_path(LIBRARY));
    let text = shell.text(LIBRARY);

    // Act
    shell.run(RELOAD, &[("node", &shell.files.key(LIBRARY))]);
    let kind = question(&shell).get("kind").cloned();
    let cancelled = answer(&shell, "cancel");

    // Assert
    assert_eq!((kind, cancelled), (Some(json!(KIND)), CommandOutcome::Completed));
    assert_eq!(is_unloaded(&shell, LIBRARY), Some(true));
    assert_eq!(documents(&shell), [("Sample.Library.csproj".to_owned(), true)]);
    assert_eq!(shell.text(LIBRARY), text);
}

/// Covers SECTX-060: each command that unloads or loads needs Open Solutions, whatever else is on. It is refused before anything happens or is asked.
#[test]
fn unload_project_when_an_agent_lacks_open_solutions_should_be_refused_like_every_command_that_loads() {
    // Arrange
    let shell = shell_with_edits().expect("the shell can be set up");
    unload(&shell, STANDARD);
    let (library, standard) = (shell.files.key(LIBRARY), shell.files.key(STANDARD));
    let rows = shell.files.shell.rows();
    let cases: [(&'static str, Option<&str>); 8] = [
        (UNLOAD, Some(&library)),
        (RELOAD, Some(&standard)),
        ("solution-explorer.reload-project-with-dependencies", Some(&standard)),
        ("solution-explorer.load-direct-dependencies", Some(&library)),
        ("solution-explorer.unload-projects-in-solution-folder", Some(&library)),
        ("solution-explorer.reload-projects-in-solution-folder", Some(&standard)),
        ("solution-explorer.load-all-projects", None),
        ("solution-explorer.resolve-errors", None),
    ];

    for (command, node) in cases {
        // Act
        let arguments: Vec<(&str, &str)> = node.iter().map(|key| ("node", *key)).collect();
        let outcome = shell.run_as_an_agent_with(&[DISCARD_UNSAVED_WORK.name, DELETE_FILES.name, RUN_PROGRAMS.name], command, &arguments);

        // Assert
        assert!(is_refused_for(&outcome, OPEN_SOLUTIONS.name), "case: {command}: {outcome:?}");
        assert_eq!((told_of_a_question(&shell), documents(&shell)), (Vec::new(), all_edited()), "case: {command}");
        assert_eq!(shell.files.shell.rows(), rows, "case: {command}");
    }
}

/// Covers SECTX-060: an agent is told every document that it has to save first, whatever it is allowed, and is not asked.
#[test]
fn unload_project_when_an_agent_would_close_several_edited_documents_should_name_each_of_them() {
    // Arrange
    let shell = shell_with_edits().expect("the shell can be set up");
    let texts = on_disk(&shell);

    // Act
    let outcome = shell.run_as_an_agent_with(&[OPEN_SOLUTIONS.name, DISCARD_UNSAVED_WORK.name], UNLOAD, &[("node", &shell.files.key(LIBRARY))]);

    // Assert
    let missing: Vec<&str> = NAMES.into_iter().filter(|name| !is_refused_for(&outcome, name)).collect();
    assert!(missing.is_empty(), "{missing:?} not in {outcome:?}");
    assert_eq!((told_of_a_question(&shell), documents(&shell), on_disk(&shell)), (Vec::new(), all_edited(), texts));
    assert_eq!(is_unloaded(&shell, LIBRARY), Some(false));
}

/// Covers QUESTION-062 with SECTX-060: an agent answers the question of a person. What follows from the answer counts, so each answer that goes on needs Open
/// Solutions, and Don't Save needs Discard Unsaved Work too. A refused answer leaves the question and everything else as it was.
#[test]
fn answer_question_when_an_agent_lacks_what_the_answer_does_should_refuse_and_leave_the_question() {
    let cases = [
        ("save", DISCARD_UNSAVED_WORK.name, OPEN_SOLUTIONS.name),
        ("dont-save", DISCARD_UNSAVED_WORK.name, OPEN_SOLUTIONS.name),
        ("dont-save", OPEN_SOLUTIONS.name, DISCARD_UNSAVED_WORK.name),
    ];
    for (given, allowed, missing) in cases {
        // Arrange
        let shell = shell_with_edits().expect("the shell can be set up");
        unload(&shell, LIBRARY);
        let (asked, texts) = (number(&shell), on_disk(&shell));

        // Act
        let outcome = shell.run_as_an_agent_with(&[allowed], ANSWER, &[("question", &asked), ("answer", given)]);

        // Assert
        assert!(is_refused_for(&outcome, missing), "case: {given} with {allowed}: {outcome:?}");
        assert_ne!(asked, "", "case: {given} with {allowed}: there was a question");
        assert_eq!((number(&shell), documents(&shell), on_disk(&shell)), (asked, all_edited(), texts), "case: {given} with {allowed}");
        assert_eq!(is_unloaded(&shell, LIBRARY), Some(false), "case: {given} with {allowed}");
    }
}

/// Covers MCPOPTIONS-041 with QUESTION-062: everything was allowed when the question opened, and a person switches it off before the agent answers. What is in
/// force at the answer counts.
#[test]
fn answer_question_when_something_is_switched_off_while_it_is_open_should_refuse_the_agent() {
    let all = [OPEN_SOLUTIONS.name, DISCARD_UNSAVED_WORK.name];
    let cases = [
        ("save", Some(OPEN_SOLUTIONS.name)),
        ("dont-save", Some(OPEN_SOLUTIONS.name)),
        ("dont-save", Some(DISCARD_UNSAVED_WORK.name)),
        ("save", None),
        ("dont-save", None),
    ];
    for (given, gone) in cases {
        // Arrange
        let shell = shell_with_edits().expect("the shell can be set up");
        shell.switch_on(&all);
        unload(&shell, LIBRARY);
        let (asked, texts) = (number(&shell), on_disk(&shell));
        match gone {
            Some(name) => shell.switch_off(&[name]),
            None => shell.files.shell.context.update(|app| switch_mcp(app, false)),
        }

        // Act
        let outcome = shell.run_as_an_agent(ANSWER, &[("question", &asked), ("answer", given)]);

        // Assert
        assert!(is_refused_for(&outcome, gone.unwrap_or("MCP")), "case: {given} without {gone:?}: {outcome:?}");
        assert_eq!((number(&shell), documents(&shell), on_disk(&shell)), (asked, all_edited(), texts), "case: {given} without {gone:?}");
        assert_eq!(is_unloaded(&shell, LIBRARY), Some(false), "case: {given} without {gone:?}");
    }
}

/// Covers MCPOPTIONS-041 and MCPOPTIONS-066: an agent has answered Save for a person, and Open Solutions is switched off while the files are being written.
/// Saving goes on, since it has started, but unloading has not, so it is checked again. The status bar says why the project stays.
#[test]
fn answer_question_when_the_permission_is_gone_before_the_files_are_written_should_save_and_unload_nothing() {
    // Arrange
    let shell = shell_with_edits().expect("the shell can be set up");
    shell.switch_on(&[OPEN_SOLUTIONS.name]);
    unload(&shell, LIBRARY);
    let gate = shell.files.shell.hold_saving();

    // Act
    let outcome = shell.run_as_an_agent(ANSWER, &[("question", &number(&shell)), ("answer", "save")]);
    shell.switch_off(&[OPEN_SOLUTIONS.name]);
    drop(gate);
    shell.files.shell.context.run_until_parked();

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed, "it was allowed when it was given");
    assert_eq!(is_unloaded(&shell, LIBRARY), Some(false));
    assert_eq!(documents(&shell).len(), FILES.len(), "nothing closes: {:?}", documents(&shell));
    assert_eq!(on_disk(&shell), FILES.map(|_| Some(EDITED.to_owned())));
    assert!(shell.files.shell.status().contains(OPEN_SOLUTIONS.name), "{}", shell.files.shell.status());
}

/// Covers QUESTION-062: the way out needs no permission, and an answer for which an agent has what it needs is carried out for the person.
#[test]
fn answer_question_when_an_agent_may_give_the_answer_should_do_what_it_says() {
    let cases: [(&str, &[&'static str], bool, usize); 3] =
        [("cancel", &[], false, 3), ("save", &[OPEN_SOLUTIONS.name], true, 0), ("dont-save", &[OPEN_SOLUTIONS.name, DISCARD_UNSAVED_WORK.name], true, 0)];
    for (given, allowed, unloads, document_count) in cases {
        // Arrange
        let shell = shell_with_edits().expect("the shell can be set up");
        let before = on_disk(&shell);
        unload(&shell, LIBRARY);

        // Act
        let outcome = shell.run_as_an_agent_with(allowed, ANSWER, &[("question", &number(&shell)), ("answer", given)]);

        // Assert
        let expected = if given == "save" { FILES.map(|_| Some(EDITED.to_owned())) } else { before };
        assert_eq!(outcome, CommandOutcome::Completed, "case: {given}");
        assert_eq!((told_of_a_question(&shell), is_unloaded(&shell, LIBRARY)), (Vec::new(), Some(unloads)), "case: {given}");
        assert_eq!((documents(&shell).len(), on_disk(&shell)), (document_count, expected), "case: {given}");
    }
}

/// Covers QUESTION-070 with MCPOPTIONS-059: a person unloads a project outside of the agent's folders. The agent's Save would write a file there, so it is
/// refused whatever is on, and the person can still give the answer. The agent reads of the question which one it is and what can be answered.
#[test]
fn answer_question_when_the_document_lies_outside_the_agents_folders_should_not_save_it_for_an_agent() {
    // Arrange
    let elsewhere = TempDir::new().expect("a temporary folder can be created");
    let outside = elsewhere.path().join("Outside").join("Outside.csproj");
    let shell = ReferenceShell::with_projects(|files| Ok(vec![(files.project_path(LIBRARY), Vec::new()), (outside.clone(), Vec::new())]))
        .expect("the shell can be set up");
    let file = outside.with_file_name("Secret.cs");
    fs::write(&file, "").expect("the file can be written");
    shell.files.files.evaluate_project_at(&outside, &[]);
    shell.files.shell.context.run_until_parked();
    open_and_edit(&shell, &file);
    let node = shell.files.shell.key("Outside");
    shell.run(UNLOAD, &[("node", &node)]);
    let asked = number(&shell);
    let for_an_agent = shell.state_for_an_agent("shell.question");

    // Act
    let refused = shell.run_as_an_agent_with(&[OPEN_SOLUTIONS.name, DISCARD_UNSAVED_WORK.name], ANSWER, &[("question", &asked), ("answer", "save")]);
    let after_refusal = (number(&shell), documents(&shell), fs::read_to_string(&file).ok(), is_unloaded(&shell, "Outside"));
    let answered = answer(&shell, "save");

    // Assert
    assert_eq!(for_an_agent.get("id").map(Value::to_string), Some(asked.clone()));
    assert_eq!(for_an_agent.get("kind"), Some(&json!(KIND)));
    assert!(is_refused_for(&refused, OUTSIDE_REFUSAL), "{refused:?}");
    assert_eq!(after_refusal, (asked, vec![("Secret.cs".to_owned(), true)], Some(String::new()), Some(false)));
    assert_eq!((answered, is_unloaded(&shell, "Outside")), (CommandOutcome::Completed, Some(true)));
    assert_eq!(fs::read_to_string(&file).ok().as_deref(), Some(EDITED));
}

/// Covers SECTX-058: the state of the solution says of each project whether it is unloaded, to an agent as to a person, also of one outside of the agent's
/// folders, which the solution file names. The tree says the same.
#[test]
fn state_when_a_project_outside_is_unloaded_should_say_so_to_an_agent_too() {
    // Arrange
    let elsewhere = TempDir::new().expect("a temporary folder can be created");
    let outside = elsewhere.path().join("Outside").join("Outside.csproj");
    let shell = ReferenceShell::with_projects(|files| Ok(vec![(files.project_path(LIBRARY), Vec::new()), (outside.clone(), Vec::new())]))
        .expect("the shell can be set up");
    let node = shell.files.shell.key("Outside");

    // Act
    shell.run(UNLOAD, &[("node", &node)]);
    let solution = shell.state_for_an_agent("workspace.solution");
    let tree = shell.state_for_an_agent("solution-explorer.tree");

    // Assert
    let projects = solution.get("projects").and_then(Value::as_array).cloned().unwrap_or_default();
    let states: Vec<&str> = projects.iter().filter_map(|project| project.get("state").and_then(Value::as_str)).collect();
    assert_eq!(states, ["loaded", "unloaded"]);
    let rows = tree.get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
    assert!(rows.iter().any(|row| row.get("text") == Some(&json!("Outside (unloaded)"))), "{rows:?}");
}
