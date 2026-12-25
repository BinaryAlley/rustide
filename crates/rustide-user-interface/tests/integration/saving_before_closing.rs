//! Integration tests for what the save prompt does when documents are saved or changed while it is open or while its files are written (QUESTION-022 and
//! QUESTION-023).

use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::Rc,
};

use async_channel::Sender;
use gpui::{App, Task};
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_user_interface::{ChangedFilesHook, CommandDispatcher, EXIT_RUSTIDE, register_changed_files};
use serde_json::{Value, json};

use crate::file_command_shell::FileCommandShell;

/// The command that closes a document.
const CLOSE: &str = "window.close-document";

/// File > Exit.
const EXIT: &str = "file.exit";

/// The state that shows the open question.
const QUESTION: &str = "shell.question";

/// Returns the shell with the documents `names`, the first of them active.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn shell_with(names: [&str; 2]) -> Result<(FileCommandShell, [PathBuf; 2]), String> {
    let shell = FileCommandShell::new()?;
    let paths = names.map(|name| shell.open(name));
    shell.open(names[0]);
    Ok((shell, paths))
}

/// Gives `answer` to the open question.
fn answer_with(shell: &FileCommandShell, answer: &str) -> CommandOutcome {
    let number = shell.state(QUESTION).get("id").map_or_default(Value::to_string);
    shell.run("window.answer-question", &[("question", &number), ("answer", answer)])
}

/// Returns the number of the open question, or `None` when none is open.
fn question_number(shell: &FileCommandShell) -> Option<u64> {
    shell.state(QUESTION).get("id")?.as_u64()
}

/// Returns the texts of the items of the open question.
fn items(shell: &FileCommandShell) -> Vec<String> {
    let state = shell.state(QUESTION);
    state.get("items").and_then(Value::as_array).into_iter().flatten().filter_map(|item| Some(item.get("text")?.as_str()?.to_owned())).collect()
}

/// Covers QUESTION-022: when the documents were saved while the question was open, every answer but the way out goes on without another question.
#[test]
fn answer_question_when_the_documents_were_saved_meanwhile_should_go_on_without_a_question() {
    for (command, answer) in [(CLOSE, "save"), (CLOSE, "dont-save"), (CLOSE, "cancel"), (EXIT, "save"), (EXIT, "dont-save"), (EXIT, "cancel")] {
        // Arrange
        let (shell, [first, second]) = shell_with(["a.txt", "b.txt"]).expect("the shell can be set up");
        shell.change(&first);
        shell.run(command, &[]);
        let was_asked = question_number(&shell).is_some();
        shell.run("file.save", &[]);
        let saved = shell.changes_and_saves(&first);

        // Act
        let outcome = answer_with(&shell, answer);

        // Assert
        assert!(was_asked, "{command}, {answer}");
        assert_eq!(saved, Some((false, 1)), "{command}, {answer}: it was saved while the question was open");
        assert_eq!(outcome, CommandOutcome::Completed, "{command}, {answer}");
        assert_eq!(question_number(&shell), None, "{command}, {answer}: nothing is left to ask");
        if command == CLOSE {
            let expected = if answer == "cancel" { vec![second, first] } else { vec![second] };
            assert_eq!(shell.tabs().0, expected, "{answer}");
        }
    }
}

/// Covers QUESTION-023: nothing is closed and Rustide does not exit while something is unsaved, and the question comes again with what is unsaved now.
#[test]
fn answer_question_when_a_document_is_changed_while_files_are_written_should_ask_again() {
    // Arrange
    let cases = [
        ("the document that is closed", CLOSE, &["a.txt"][..], "a.txt"),
        ("the document that was saved before exiting", EXIT, &["a.txt"], "a.txt"),
        ("another document before exiting", EXIT, &["a.txt"], "b.txt"),
        ("one that was saved before another one was written", EXIT, &["b.txt", "a.txt"], "b.txt"),
    ];

    for (case, command, changed_before, changed_while_saving) in cases {
        let (shell, [first, second]) = shell_with(["a.txt", "b.txt"]).expect("the shell can be set up");
        let path_of = |name: &str| if name == "a.txt" { first.clone() } else { second.clone() };
        for name in changed_before {
            shell.change(&path_of(name));
        }
        shell.run(command, &[]);
        let (number, kind) = (question_number(&shell), shell.state(QUESTION)["kind"].clone());
        let gates: Vec<_> = changed_before.iter().map(|name| shell.hold_saving(&path_of(name))).collect();
        answer_with(&shell, "save");
        let open_while_saving = shell.tabs().0;
        let mut gates = gates.into_iter();
        let last = gates.next_back();
        drop(gates);
        shell.context.run_until_parked();

        // Act
        shell.change(&path_of(changed_while_saving));
        drop(last);
        shell.context.run_until_parked();

        // Assert
        assert_eq!(open_while_saving, [second.clone(), first.clone()], "case: {case}");
        assert_eq!(shell.tabs().0, [second.clone(), first.clone()], "case: {case}: nothing is closed");
        assert_eq!(items(&shell), [format!("{changed_while_saving}*")], "case: {case}: what is unsaved now");
        assert!(question_number(&shell) > number && number.is_some(), "case: {case}: it is a new question");
        assert_eq!(shell.state(QUESTION)["kind"], kind, "case: {case}");
        assert_eq!(shell.changes_and_saves(&path_of(changed_while_saving)).map(|(is_changed, _)| is_changed), Some(true), "case: {case}");

        answer_with(&shell, "save");
        assert_eq!(question_number(&shell), None, "case: {case}: once everything is saved, it goes on");
        if command == CLOSE {
            assert_eq!(shell.tabs().0, [second], "case: {case}");
        }
    }
}

/// Covers QUESTION-023: only the document that is closed counts. Another one with changes stays open and asks nothing, whenever it was changed.
#[test]
fn close_document_when_another_document_has_unsaved_changes_should_close_only_the_saved_one_and_ask_nothing() {
    for is_changed_while_saving in [false, true] {
        // Arrange
        let (shell, [first, second]) = shell_with(["a.txt", "b.txt"]).expect("the shell can be set up");
        shell.change(&first);
        if !is_changed_while_saving {
            shell.change(&second);
        }
        shell.run(CLOSE, &[]);
        let gate = shell.hold_saving(&first);

        // Act
        answer_with(&shell, "save");
        if is_changed_while_saving {
            shell.change(&second);
        }
        drop(gate);
        shell.context.run_until_parked();

        // Assert
        assert_eq!(shell.changes_and_saves(&first), Some((false, 1)), "changed while saving: {is_changed_while_saving}");
        assert_eq!(shell.changes_and_saves(&second), Some((true, 0)), "changed while saving: {is_changed_while_saving}");
        assert_eq!(shell.tabs().0, [second], "changed while saving: {is_changed_while_saving}");
        assert_eq!(question_number(&shell), None, "changed while saving: {is_changed_while_saving}");
    }
}

/// Covers QUESTION-023: after a save that failed Rustide does not exit, and the question does not come back by itself.
#[test]
fn answer_question_when_a_save_before_exiting_fails_should_keep_the_documents_and_say_why() {
    // Arrange
    let (shell, [first, second]) = shell_with(["a.txt", "b.txt"]).expect("the shell can be set up");
    shell.change(&first);
    shell.fail_saving(&first, "the disk is full");
    shell.run(EXIT, &[]);
    let was_asked = question_number(&shell).is_some();

    // Act
    answer_with(&shell, "save");

    // Assert
    assert!(was_asked);
    assert_eq!(question_number(&shell), None, "the question does not come back by itself");
    assert_eq!(shell.changes_and_saves(&first), Some((true, 1)), "the save was tried, and the changes are still there");
    assert_eq!(shell.tabs().0, [second, first], "nothing is closed");
    assert!(shell.status().contains("the disk is full"), "the status bar says why: {}", shell.status());
}

/// Covers QUESTION-022, QUESTION-023 and QUESTION-065: a question that is shown again still says that an agent started it, whoever answered the first.
#[test]
fn answer_question_when_the_question_of_an_agent_is_shown_again_should_still_name_the_agent() {
    for is_changed_while_saving in [false, true] {
        // Arrange
        let shell = FileCommandShell::new().expect("the shell can be set up");
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        shell.open_solution_in(folder.path()).expect("the solution can be written");
        let [first, second] = ["a.txt", "b.txt"].map(|name| shell.open(&folder.path().join(name).to_string_lossy()));
        shell.change(&first);
        let exit = |app: &mut App| CommandDispatcher::run(CommandId::new(EXIT), &CommandArguments::default(), app);
        shell.context.update(|app| CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), [EXIT_RUSTIDE.name].into(), exit));
        let number = question_number(&shell);
        let gate = shell.hold_saving(&first);

        // Act
        if !is_changed_while_saving {
            shell.change(&second);
        }
        answer_with(&shell, "save");
        if is_changed_while_saving {
            shell.change(&second);
        }
        drop(gate);
        shell.context.run_until_parked();

        // Assert
        assert!(question_number(&shell) > number && number.is_some(), "changed while saving: {is_changed_while_saving}");
        assert_eq!(shell.state(QUESTION)["causedBy"], "agent", "changed while saving: {is_changed_while_saving}");
    }
}

/// Covers BUILDCONFIG-052, BUILDCONFIG-053 and FILECMD-030: closing a solution with unsaved configuration files asks first with the same question as
/// documents, shows the folders of files with the same name, cancels, closes without saving on Don't Save, and saves before closing on Save, keeping the
/// solution open with the status message when saving fails.
#[test]
#[expect(clippy::too_many_lines, reason = "the test covers the cancel, don't-save, failing-save, saving and no-question flows of closing a solution in order")]
fn close_solution_when_configuration_files_are_unsaved_should_ask_and_act_on_the_answer() {
    // Arrange — Cancel and Don't Save
    let changed = vec![PathBuf::from("C:/work/One/Demo.csproj"), PathBuf::from("C:/work/Two/Demo.csproj"), PathBuf::from("C:/work/Three/Only.sln")];
    let mut shell = FileCommandShell::new().expect("the shell can be set up");
    shell.open_solution().expect("the solution opens");
    let calls = Rc::new(RefCell::new(Vec::new()));
    let recorded = Rc::clone(&calls);
    let listed = changed.clone();
    shell.context.update(|app| {
        register_changed_files(
            app,
            ChangedFilesHook {
                changed_files: Rc::new(move |_| listed.clone()),
                save: Rc::new(move |_, only| {
                    recorded.borrow_mut().push(only.map(<[PathBuf]>::to_vec));
                    Some(Task::ready(Ok(())))
                }),
            },
        );
    });
    let close = shell.run("file.close-solution", &[]);
    let question = shell.state(QUESTION);
    let listed_items = items(&shell);
    let details: Vec<Option<String>> = question
        .get("items")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|item| item.get("detail").and_then(Value::as_str).map(str::to_owned))
        .collect();
    let cancel = answer_with(&shell, "cancel");
    let still_open = shell.state("workspace.solution");
    let close_again = shell.run("file.close-solution", &[]);
    let dont_save = answer_with(&shell, "dont-save");
    let closed = shell.state("workspace.solution");

    // Assert — Cancel and Don't Save
    assert!(matches!(close, CommandOutcome::Asked { .. }), "{close:?}");
    assert_eq!(question.get("kind"), Some(&json!("documents.save-changes-before-closing-solution")));
    assert_eq!(question.get("title"), Some(&json!("Rustide")));
    assert_eq!(listed_items, ["Demo.csproj", "Demo.csproj", "Only.sln"]);
    assert_eq!(details, [Some("C:/work/One".to_owned()), Some("C:/work/Two".to_owned()), None]);
    assert_eq!(cancel, CommandOutcome::Completed);
    assert!(!still_open.is_null(), "Cancel keeps the solution open");
    assert!(matches!(close_again, CommandOutcome::Asked { .. }), "{close_again:?}");
    assert_eq!(dont_save, CommandOutcome::Completed);
    assert!(closed.is_null(), "Don't Save closes the solution");
    assert!(calls.borrow().is_empty(), "Don't Save writes nothing");

    // Act and assert — Save fails and keeps the solution open; Save succeeds and closes it
    for (outcome, expected_status, expected_closed) in [(Err("disk full".to_owned()), Some("disk full"), false), (Ok(()), None, true)] {
        let mut saving_shell = FileCommandShell::new().expect("the shell can be set up");
        saving_shell.open_solution().expect("the solution opens");
        let saving_calls = Rc::new(RefCell::new(Vec::new()));
        let saving_recorded = Rc::clone(&saving_calls);
        let saving_listed = Rc::new(RefCell::new(changed.clone()));
        let written = Rc::clone(&saving_listed);
        saving_shell.context.update(|app| {
            register_changed_files(
                app,
                ChangedFilesHook {
                    changed_files: Rc::new(move |_| saving_listed.borrow().clone()),
                    save: Rc::new(move |_, only| {
                        saving_recorded.borrow_mut().push(only.map(<[PathBuf]>::to_vec));
                        if outcome.is_ok() {
                            written.borrow_mut().clear();
                        }
                        Some(Task::ready(outcome.clone()))
                    }),
                },
            );
        });
        let saving_close = saving_shell.run("file.close-solution", &[]);
        let saved = answer_with(&saving_shell, "save");
        saving_shell.context.run_until_parked();

        // Assert
        assert!(matches!(saving_close, CommandOutcome::Asked { .. }), "{saving_close:?}");
        assert_eq!(saved, CommandOutcome::Completed);
        if let Some(expected_status) = expected_status {
            assert_eq!(saving_shell.status(), expected_status);
        }
        assert_eq!(saving_shell.state("workspace.solution").is_null(), expected_closed);
        assert_eq!(saving_calls.borrow().as_slice(), [None], "Save saves every changed configuration file");
    }

    // Act and assert — with no changed files the solution closes without a question
    let mut quiet_shell = FileCommandShell::new().expect("the shell can be set up");
    quiet_shell.open_solution().expect("the solution opens");
    let closed_directly = quiet_shell.run("file.close-solution", &[]);

    // Assert
    assert_eq!(closed_directly, CommandOutcome::Completed);
    assert!(quiet_shell.state("workspace.solution").is_null());
}

/// A solution that is open, with changed project files.
struct ChangedSolution {
    /// The shell.
    shell: FileCommandShell,
    /// The files with unsaved changes now.
    changed: Rc<RefCell<Vec<PathBuf>>>,
    /// How often they were saved.
    save_count: Rc<Cell<usize>>,
    /// Saving ends when this is dropped.
    gate: Sender<()>,
}

impl ChangedSolution {
    /// Opens the solution with unsaved changes in the file `One.csproj`.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    fn open() -> Result<Self, String> {
        let mut shell = FileCommandShell::new()?;
        shell.open_solution()?;
        let changed = Rc::new(RefCell::new(vec![project("One.csproj")]));
        let save_count = Rc::new(Cell::new(0));
        let (gate, is_written) = async_channel::bounded::<()>(1);
        let (listed, written, counted) = (Rc::clone(&changed), Rc::clone(&changed), Rc::clone(&save_count));
        shell.context.update(|app| {
            let save = move |save_app: &mut App, _: Option<&[PathBuf]>| {
                counted.set(counted.get() + 1);
                written.borrow_mut().clear();
                let ended = is_written.clone();
                Some(save_app.spawn(async move |_| {
                    let _ended = ended.recv().await;
                    Ok(())
                }))
            };
            register_changed_files(app, ChangedFilesHook { changed_files: Rc::new(move |_| listed.borrow().clone()), save: Rc::new(save) });
        });
        Ok(Self { shell, changed, save_count, gate })
    }

    /// Returns whether the solution is open.
    fn is_open(&self) -> bool {
        !self.shell.state("workspace.solution").is_null()
    }
}

/// Returns the path of the project file `name`.
fn project(name: &str) -> PathBuf {
    PathBuf::from("C:/work").join(name)
}

/// Covers QUESTION-022 for closing a solution: when another file was changed while the question was open, no answer that goes on closes, saves or throws
/// anything away, and the question comes again with both files.
#[test]
fn close_solution_when_another_file_changes_while_the_question_is_open_should_ask_again() {
    for answer in ["save", "dont-save"] {
        // Arrange
        let solution = ChangedSolution::open().expect("the solution opens");
        solution.shell.run("file.close-solution", &[]);
        let number = question_number(&solution.shell);
        solution.changed.borrow_mut().push(project("Two.csproj"));

        // Act
        answer_with(&solution.shell, answer);
        solution.shell.context.run_until_parked();

        // Assert
        assert!(solution.is_open(), "{answer}: it closed over a change that nobody was asked about");
        assert_eq!(items(&solution.shell), ["One.csproj", "Two.csproj"], "{answer}");
        assert!(question_number(&solution.shell) > number && number.is_some(), "{answer}: it is a new question");
        assert_eq!((solution.save_count.get(), solution.changed.borrow().len()), (0, 2), "{answer}: nothing was saved yet");
        answer_with(&solution.shell, "dont-save");
        assert!(!solution.is_open(), "{answer}: the second question named everything");
    }
}

/// Covers QUESTION-023 for closing a solution: when a file is changed while the files are written, another one or one that was just written, the solution stays
/// open and the question comes again with what is unsaved now.
#[test]
fn close_solution_when_a_file_changes_while_the_files_are_written_should_ask_again() {
    for name in ["One.csproj", "Two.csproj"] {
        // Arrange
        let solution = ChangedSolution::open().expect("the solution opens");
        solution.shell.run("file.close-solution", &[]);
        let number = question_number(&solution.shell);
        answer_with(&solution.shell, "save");
        solution.changed.borrow_mut().push(project(name));

        // Act
        solution.gate.close();
        solution.shell.context.run_until_parked();

        // Assert
        assert_eq!(solution.save_count.get(), 1, "{name}");
        assert!(solution.is_open(), "{name}: it closed over a change that nobody was asked about");
        assert_eq!(items(&solution.shell), [name]);
        assert!(question_number(&solution.shell) > number && number.is_some(), "{name}: it is a new question");
    }
}
