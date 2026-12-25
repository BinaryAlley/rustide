//! Integration tests for the question before Rustide exits when files that are no documents have unsaved changes, such as the solution and project files, and
//! for the waiting until they are written (specs/shell/exiting.md, EXITING-005; BUILDCONFIG-052, QUESTION-022, QUESTION-023).

use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::Rc,
};

use futures_channel::oneshot;
use gpui::Task;
use rustide_commands::{AgentPermission, CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_user_interface::{ChangedFilesHook, CommandDispatcher, DISCARD_UNSAVED_WORK, EXIT_RUSTIDE, ExitProgress, register_changed_files};
use serde_json::{Value, json};

use crate::{
    file_command_shell::FileCommandShell,
    finishing_feature::{exit, progress},
};

/// File > Exit.
const EXIT: &str = "file.exit";

/// The state that shows the open question.
const QUESTION: &str = "shell.question";

/// The changed files of a feature, whose saving the test ends.
#[derive(Clone, Default)]
struct ChangedProjects {
    /// The files that have unsaved changes.
    changed: Rc<RefCell<Vec<PathBuf>>>,
    /// Why they cannot be saved, if they cannot.
    failure: Rc<RefCell<Option<String>>>,
    /// What the next save waits for.
    gate: Rc<Cell<Option<oneshot::Receiver<()>>>>,
    /// How many saves have begun.
    saves: Rc<Cell<usize>>,
}

impl ChangedProjects {
    /// Registers the feature in `shell` with the changed files `names`.
    fn register(shell: &FileCommandShell, names: &[&str]) -> Self {
        let this = Self::default();
        this.change(names);
        let (listed, saved) = (this.clone(), this.clone());
        let save = move |app: &mut gpui::App, _: Option<&[PathBuf]>| {
            let written = saved.clone();
            if written.changed.borrow().is_empty() {
                return None;
            }
            written.saves.set(written.saves.get() + 1);
            let gate = written.gate.take();
            Some(app.spawn(async move |_| {
                if let Some(gate) = gate {
                    let _opened = gate.await;
                }
                if let Some(reason) = written.failure.borrow().clone() {
                    return Err(reason);
                }
                written.changed.borrow_mut().clear();
                Ok(())
            }))
        };
        shell.context.update(|app| {
            register_changed_files(app, ChangedFilesHook { changed_files: Rc::new(move |_| listed.changed.borrow().clone()), save: Rc::new(save) });
        });
        this
    }

    /// Makes `names` the files with unsaved changes.
    fn change(&self, names: &[&str]) {
        *self.changed.borrow_mut() = names.iter().map(|name| PathBuf::from(format!("C:/work/{name}"))).collect();
    }

    /// Makes the next save last until the returned sender is used or dropped.
    fn hold_saving(&self) -> oneshot::Sender<()> {
        let (opener, gate) = oneshot::channel();
        self.gate.set(Some(gate));
        opener
    }
}

/// Returns the number of the open question as text, or nothing when none is open.
fn number(shell: &FileCommandShell) -> String {
    shell.state(QUESTION).get("id").filter(|id| !id.is_null()).map_or_default(Value::to_string)
}

/// Gives `answer` to the open question, as a person.
fn answer_with(shell: &FileCommandShell, answer: &str) -> CommandOutcome {
    shell.run("window.answer-question", &[("question", &number(shell)), ("answer", answer)])
}

/// Returns the texts of the items of the open question.
fn items(shell: &FileCommandShell) -> Vec<String> {
    let state = shell.state(QUESTION);
    state.get("items").and_then(Value::as_array).into_iter().flatten().filter_map(|item| Some(item.get("text")?.as_str()?.to_owned())).collect()
}

/// Runs the command `id` with `pairs` for an agent that has the permissions `on`.
fn run_as_agent(shell: &FileCommandShell, on: &[AgentPermission], id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
    let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
    let names = on.iter().map(|permission| permission.name).collect();
    let run = |app: &mut gpui::App| CommandDispatcher::run(CommandId::new(id), &arguments, app);
    let outcome = shell.context.update(|app| CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), names, run));
    shell.context.run_until_parked();
    outcome
}

/// Covers EXITING-005 and EXITING-001: File > Exit and closing the main window ask one question, documents first and then the changed files. Cancel leaves
/// everything, Don't Save exits and writes nothing, and Save writes everything first.
#[test]
fn exit_when_documents_and_project_files_are_unsaved_should_ask_once_about_all_of_them() {
    for (is_window_closed, answer) in [(false, "cancel"), (false, "dont-save"), (false, "save"), (true, "cancel"), (true, "dont-save"), (true, "save")] {
        // Arrange
        let mut shell = FileCommandShell::new().expect("the shell can be set up");
        let mut main = shell.open_window();
        let document = shell.open("a.txt");
        shell.change(&document);
        let projects = ChangedProjects::register(&shell, &["Shop.slnx", "App.csproj"]);

        // Act
        let may_close = is_window_closed && main.simulate_close();
        if !is_window_closed {
            shell.run(EXIT, &[]);
        }
        shell.context.run_until_parked();
        let asked = (items(&shell), shell.state(QUESTION)["kind"].clone());
        let while_asked = progress(&shell.context);
        answer_with(&shell, answer);

        // Assert
        let case = format!("{answer}, by the window: {is_window_closed}");
        let expected = ["a.txt*", "Shop.slnx", "App.csproj"].map(str::to_owned).to_vec();
        assert_eq!(asked, (expected, json!("documents.save-changes-before-exit")), "{case}");
        assert_eq!((may_close, while_asked), (false, ExitProgress::Running), "{case}");
        assert_eq!(number(&shell), "", "{case}: one question is enough");
        assert_eq!(progress(&shell.context), if answer == "cancel" { ExitProgress::Running } else { ExitProgress::Ended }, "{case}");
        let is_saved = answer == "save";
        assert_eq!(shell.changes_and_saves(&document), Some((!is_saved, usize::from(is_saved))), "{case}");
        assert_eq!((projects.changed.borrow().is_empty(), projects.saves.get()), (is_saved, usize::from(is_saved)), "{case}");
    }
}

/// Covers EXITING-005: Rustide asks when only project files have changed, and exits only when they are written.
#[test]
fn answer_question_when_project_files_are_being_written_should_exit_only_after_that() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let projects = ChangedProjects::register(&shell, &["App.csproj"]);
    let gate = projects.hold_saving();
    shell.run(EXIT, &[]);
    let asked = items(&shell);

    // Act
    answer_with(&shell, "save");
    let while_saving = progress(&shell.context);
    drop(gate);
    shell.context.run_until_parked();

    // Assert
    assert_eq!((asked, while_saving), (vec!["App.csproj".to_owned()], ExitProgress::Running));
    assert_eq!((progress(&shell.context), projects.changed.borrow().len()), (ExitProgress::Ended, 0));
}

/// Covers EXITING-005 with QUESTION-023: when a project file cannot be written, Rustide stays open, says why, and does not ask again by itself.
#[test]
fn answer_question_when_a_project_file_cannot_be_saved_should_keep_rustide_open_and_say_why() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let document = shell.open("a.txt");
    shell.change(&document);
    let projects = ChangedProjects::register(&shell, &["App.csproj"]);
    *projects.failure.borrow_mut() = Some("App.csproj could not be saved: the disk is full".to_owned());
    shell.run(EXIT, &[]);

    // Act
    answer_with(&shell, "save");

    // Assert
    assert_eq!((progress(&shell.context), number(&shell).as_str()), (ExitProgress::Running, ""));
    assert!(shell.status().contains("App.csproj could not be saved: the disk is full"), "{}", shell.status());
    assert_eq!((shell.tabs().0, projects.changed.borrow().len()), (vec![document], 1));
}

/// Covers EXITING-005 with QUESTION-022 and QUESTION-023: a project file that changes while the question is open, or while the files are written, is asked
/// about before Rustide exits.
#[test]
fn answer_question_when_a_project_file_is_changed_meanwhile_should_ask_again() {
    for (answer, is_changed_while_saving) in [("dont-save", false), ("save", false), ("save", true)] {
        // Arrange
        let shell = FileCommandShell::new().expect("the shell can be set up");
        let document = shell.open("a.txt");
        shell.change(&document);
        let projects = ChangedProjects::register(&shell, &[]);
        let gate = shell.hold_saving(&document);
        shell.run(EXIT, &[]);
        let before = number(&shell);

        // Act
        if !is_changed_while_saving {
            projects.change(&["App.csproj"]);
        }
        answer_with(&shell, answer);
        if is_changed_while_saving {
            projects.change(&["App.csproj"]);
        }
        drop(gate);
        shell.context.run_until_parked();

        // Assert
        let case = format!("{answer}, while saving: {is_changed_while_saving}");
        let expected = if is_changed_while_saving { vec!["App.csproj"] } else { vec!["a.txt*", "App.csproj"] };
        assert_eq!(items(&shell), expected, "{case}");
        assert_ne!(number(&shell), before, "{case}: it is a new question");
        assert_eq!((progress(&shell.context), projects.saves.get()), (ExitProgress::Running, 0), "{case}");
    }
}

/// Covers EXITING-005 for agents, with QUESTION-062: the changes of a person in project files are thrown away only with Discard Unsaved Work.
#[test]
fn answer_question_when_an_agent_does_not_save_project_files_should_need_the_permission_for_that() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let projects = ChangedProjects::register(&shell, &["App.csproj"]);
    run_as_agent(&shell, &[EXIT_RUSTIDE], EXIT, &[]);
    let question = number(&shell);
    let answer = |on: &[AgentPermission]| run_as_agent(&shell, on, "window.answer-question", &[("question", &question), ("answer", "dont-save")]);

    // Act
    let without = answer(&[EXIT_RUSTIDE]);
    let after_it = progress(&shell.context);
    let with = answer(&[EXIT_RUSTIDE, DISCARD_UNSAVED_WORK]);

    // Assert
    assert!(matches!(&without, CommandOutcome::Failed { message } if message.contains(DISCARD_UNSAVED_WORK.name)), "{without:?}");
    assert_eq!((after_it, with, progress(&shell.context)), (ExitProgress::Running, CommandOutcome::Completed, ExitProgress::Ended));
    assert_eq!(projects.saves.get(), 0, "nothing is written");
}

/// Covers EXITING-011 and EXITING-013 for project files: Rustide does not end while Save All still writes them, also where nobody is asked.
#[test]
fn exit_rustide_when_project_files_are_being_saved_should_not_end_before_they_are_written() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let projects = ChangedProjects::register(&shell, &["App.csproj"]);
    let gate = projects.hold_saving();
    shell.run("file.save-all", &[]);

    // Act
    exit(&shell.context);
    let while_saving = progress(&shell.context);
    drop(gate);
    shell.context.run_until_parked();

    // Assert
    assert_eq!((while_saving, progress(&shell.context)), (ExitProgress::Finishing, ExitProgress::Ended));
    assert!(projects.changed.borrow().is_empty(), "the file is written");
}

/// A feature with nothing to save does not keep Rustide open.
#[test]
fn exit_when_no_project_file_is_changed_should_exit_without_a_question() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    shell.context.update(|app| {
        let hook = ChangedFilesHook { changed_files: Rc::new(|_| Vec::new()), save: Rc::new(|_, _| Some(Task::ready(Ok(())))) };
        register_changed_files(app, hook);
    });

    // Act
    let outcome = shell.run(EXIT, &[]);

    // Assert
    assert_eq!((outcome, number(&shell).as_str(), progress(&shell.context)), (CommandOutcome::Completed, "", ExitProgress::Ended));
}
