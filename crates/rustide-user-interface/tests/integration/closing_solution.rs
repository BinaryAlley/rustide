//! Integration tests for what closes with a solution, and what is asked before that, when it is closed and when another one takes its place
//! (specs/shell/recent-solutions.md, RECENTSLN-008 to RECENTSLN-012).

use std::{
    cell::RefCell,
    fs,
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::{AppContext as _, Task};
use rustide_commands::{AgentPermission, CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_user_interface::{
    ChangedFilesHook, CommandDispatcher, DELETE_FILES, DISCARD_UNSAVED_WORK, DocumentEntry, OPEN_SOLUTIONS, SolutionService, StateRegistry,
    fixtures::{switch_agent_permissions_on, switch_mcp},
    register_changed_files,
};
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::{debug_service::DebuggedShell, fake_document_view::FakeDocumentView, file_command_shell::FileCommandShell};

/// File > Close Solution.
pub(crate) const CLOSE: &str = "file.close-solution";

/// File > Open > Project/Solution.
pub(crate) const OPEN: &str = "file.open-project-solution";

/// The state that shows the open question.
const QUESTION: &str = "shell.question";

/// The kind of the save prompt before the solution closes or another one opens (RECENTSLN-009).
pub(crate) const SAVE_CHANGES: &str = "documents.save-changes-before-closing-solution";

/// The kind of the question about files that another program has changed, before the solution closes or another one opens (OUTSIDE-103).
pub(crate) const SAVE_OVER_CHANGES: &str = "documents.save-over-changes-before-closing-solution";

/// The kind of the question about what documents keep nowhere else, before the solution closes or another one opens (RECENTSLN-012).
pub(crate) const LOSE_CONTENTS: &str = "documents.lose-contents-before-closing-solution";

/// An agent with no folders but those of the open solution.
pub(crate) const AGENT: CommandOrigin = CommandOrigin::Agent(None);

/// The shell with the solution "One" open, beside another one, "Two".
pub(crate) struct Solutions {
    /// The shell.
    pub(crate) shell: FileCommandShell,
    /// The folder with a folder for each solution.
    pub(crate) folder: tempfile::TempDir,
}

impl Solutions {
    /// Writes both solutions and opens the first.
    ///
    /// # Errors
    ///
    /// Returns why that was not possible.
    pub(crate) fn new() -> Result<Self, String> {
        let this = Self { shell: FileCommandShell::new()?, folder: tempfile::tempdir().map_err(|error| error.to_string())? };
        for name in ["One", "Two"] {
            fs::create_dir_all(this.folder.path().join(name)).map_err(|error| error.to_string())?;
        }
        fs::write(this.path("Two"), "<Solution />").map_err(|error| error.to_string())?;
        this.shell.open_solution_in(&this.folder.path().join("One"))?;
        Ok(this)
    }

    /// Returns the path of the solution `name`.
    pub(crate) fn path(&self, name: &str) -> PathBuf {
        self.folder.path().join(name).join("Sample.slnx")
    }

    /// Opens the document `name`, such as `One/a.txt`, and returns its path.
    pub(crate) fn open_document(&self, name: &str) -> PathBuf {
        self.shell.open(&self.folder.path().join(name).to_string_lossy())
    }

    /// Opens a document with the identifier `name`, changed by `change`.
    pub(crate) fn open_view(&self, name: &str, change: impl FnOnce(&mut FakeDocumentView)) {
        self.shell.context.update(|app| {
            let view = app.new(|context| {
                let mut created = FakeDocumentView::new(Path::new(name), context);
                change(&mut created);
                created
            });
            let entry = DocumentEntry::new(&view, app);
            self.shell.documents.update(app, |well, context| well.open(entry, context));
        });
    }

    /// Runs the command that opens the solution `name`, as a person.
    fn open_solution(&self, name: &str) -> CommandOutcome {
        self.shell.run(OPEN, &[("path", &self.path(name).to_string_lossy())])
    }

    /// Returns the name of the open solution.
    pub(crate) fn open_name(&self) -> Option<String> {
        let state = self.shell.state("workspace.solution");
        let path = PathBuf::from(state.get("path")?.as_str()?);
        Some(path.parent()?.file_name()?.to_string_lossy().into_owned())
    }

    /// Waits until the solution `name` is open and nothing of it is loading any more.
    pub(crate) fn wait_for(&self, name: &str) {
        let (signal, opened) = async_channel::bounded::<()>(1);
        let expected = self.path(name);
        let _subscription = self.shell.context.update(|app| {
            app.observe(&self.shell.solution, move |service, observer_app| {
                let read = service.read(observer_app);
                if !read.is_loading() && read.session().is_some_and(|session| session.solution().path() == expected) {
                    signal.close();
                }
            })
        });
        self.shell.context.executor().allow_parking();
        let is_loading = self.shell.context.read(|app| self.shell.solution.read(app).is_loading());
        if is_loading || self.open_name().as_deref() != Some(name) {
            let _closed = self.shell.context.foreground_executor().block_test(opened.recv());
        }
        self.shell.context.run_until_parked();
    }

    /// Registers a feature with a changed file for each of `names`, whose saving ends as `outcome`, and returns the files that are still changed.
    fn change_projects(&self, names: &[&str], outcome: Result<(), String>) -> Rc<RefCell<Vec<PathBuf>>> {
        let changed: Rc<RefCell<Vec<PathBuf>>> = Rc::new(RefCell::new(names.iter().map(|name| self.folder.path().join(name)).collect()));
        let (listed, written) = (Rc::clone(&changed), Rc::clone(&changed));
        let save = move |_: &mut gpui::App, _: Option<&[PathBuf]>| {
            if outcome.is_ok() {
                written.borrow_mut().clear();
            }
            Some(Task::ready(outcome.clone()))
        };
        self.shell.context.update(|app| {
            register_changed_files(app, ChangedFilesHook { changed_files: Rc::new(move |_| listed.borrow().clone()), save: Rc::new(save) });
        });
        changed
    }

    /// Runs the command `id` with `pairs` for an agent that has the permissions `on`.
    pub(crate) fn run_as_agent(&self, on: &[AgentPermission], id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
        let names = on.iter().map(|permission| permission.name).collect();
        let outcome = self.shell.context.update(|app| {
            CommandDispatcher::run_with_permissions(app, AGENT, names, |agent_app| CommandDispatcher::run(CommandId::new(id), &arguments, agent_app))
        });
        self.shell.context.run_until_parked();
        outcome
    }

    /// Switches MCP and Open Solutions on in the user's settings, so that they stay on for what an agent's command or answer leaves for later, where it is
    /// checked again (MCPOPTIONS-066).
    fn leave_open_solutions_on(&self) {
        self.shell.context.update(|app| {
            switch_mcp(app, true);
            switch_agent_permissions_on(app, &[OPEN_SOLUTIONS.name]);
        });
    }

    /// Gives `answer` to the open question, as an agent that has the permissions `on`.
    pub(crate) fn answer_as_agent(&self, on: &[AgentPermission], answer: &str) -> CommandOutcome {
        self.run_as_agent(on, "window.answer-question", &[("question", &number(&self.shell)), ("answer", answer)])
    }
}

/// Returns the number of the open question as text, or nothing when none is open.
pub(crate) fn number(shell: &FileCommandShell) -> String {
    shell.state(QUESTION).get("id").filter(|id| !id.is_null()).map_or_default(Value::to_string)
}

/// Gives `answer` to the open question, as a person.
pub(crate) fn answer_with(shell: &FileCommandShell, answer: &str) -> CommandOutcome {
    shell.run("window.answer-question", &[("question", &number(shell)), ("answer", answer)])
}

/// Returns the texts of the items of the open question.
fn items(shell: &FileCommandShell) -> Vec<String> {
    let state = shell.state(QUESTION);
    state.get("items").and_then(Value::as_array).into_iter().flatten().filter_map(|item| Some(item.get("text")?.as_str()?.to_owned())).collect()
}

/// Returns the names of the open documents, in tab order.
pub(crate) fn tabs(shell: &FileCommandShell) -> Vec<String> {
    shell.tabs().0.iter().filter_map(|path| Some(path.file_name()?.to_string_lossy().into_owned())).collect()
}

/// Covers RECENTSLN-008 and RECENTSLN-009: when nothing is unsaved, all documents close with the solution without a question, wherever they are.
#[test]
fn close_solution_when_nothing_is_unsaved_should_close_all_documents_without_a_question() {
    // Arrange
    let solutions = Solutions::new().expect("the solutions can be written");
    for name in ["One/a.txt", "Two/b.txt", "c.txt"] {
        solutions.open_document(name);
    }

    // Act
    let outcome = solutions.shell.run(CLOSE, &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!((solutions.open_name(), tabs(&solutions.shell), solutions.shell.tabs().1), (None, Vec::new(), None));
    assert_eq!(number(&solutions.shell), "", "nothing was to be asked");
}

/// Covers RECENTSLN-009 and RECENTSLN-010: one question lists the changed documents and then the changed project files. Cancel leaves everything, Don't Save
/// closes everything and writes nothing, and Save writes everything first.
#[test]
fn close_solution_when_documents_and_project_files_are_unsaved_should_ask_once_about_all_of_them() {
    for answer in ["cancel", "dont-save", "save"] {
        // Arrange
        let solutions = Solutions::new().expect("the solutions can be written");
        let [first, second, _clean] = ["One/a.txt", "b.txt", "One/clean.txt"].map(|name| solutions.open_document(name));
        solutions.shell.change(&first);
        solutions.shell.change(&second);
        let projects = solutions.change_projects(&["One/App.csproj"], Ok(()));

        // Act
        let outcome = solutions.shell.run(CLOSE, &[]);
        let (asked, kind) = (items(&solutions.shell), solutions.shell.state(QUESTION)["kind"].clone());
        let open_while_asked = (solutions.open_name(), tabs(&solutions.shell).len());
        answer_with(&solutions.shell, answer);

        // Assert
        assert!(matches!(outcome, CommandOutcome::Asked { .. }), "{answer}: {outcome:?}");
        assert_eq!((asked, kind), (vec!["b.txt*".to_owned(), "a.txt*".to_owned(), "App.csproj".to_owned()], json!(SAVE_CHANGES)), "{answer}");
        assert_eq!(open_while_asked, (Some("One".to_owned()), 3), "{answer}");
        assert_eq!(number(&solutions.shell), "", "{answer}: one question is enough");
        let expected = if answer == "cancel" { (Some("One".to_owned()), 3) } else { (None, 0) };
        assert_eq!((solutions.open_name(), tabs(&solutions.shell).len()), expected, "{answer}");
        let is_saved = answer == "save";
        assert_eq!(solutions.shell.changes_and_saves(&first), Some((!is_saved, usize::from(is_saved))), "{answer}");
        assert_eq!(solutions.shell.changes_and_saves(&second), Some((!is_saved, usize::from(is_saved))), "{answer}");
        assert_eq!(projects.borrow().is_empty(), is_saved, "{answer}");
    }
}

/// Covers RECENTSLN-010: when a document or a project file cannot be saved, nothing closes, and the status bar says why.
#[test]
fn close_solution_when_something_cannot_be_saved_should_close_nothing_and_say_why() {
    for is_document in [true, false] {
        // Arrange
        let solutions = Solutions::new().expect("the solutions can be written");
        let document = solutions.open_document("One/a.txt");
        solutions.shell.change(&document);
        if is_document {
            solutions.shell.fail_saving(&document, "the disk is full");
        }
        solutions.change_projects(&["One/App.csproj"], if is_document { Ok(()) } else { Err("the disk is full".to_owned()) });
        solutions.shell.run(CLOSE, &[]);

        // Act
        answer_with(&solutions.shell, "save");

        // Assert
        assert_eq!((solutions.open_name().as_deref(), tabs(&solutions.shell)), (Some("One"), vec!["a.txt".to_owned()]), "document: {is_document}");
        assert!(solutions.shell.status().contains("the disk is full"), "document: {is_document}: {}", solutions.shell.status());
        assert_eq!(number(&solutions.shell), "", "document: {is_document}: the question does not come back by itself");
    }
}

/// Covers QUESTION-022 and QUESTION-023 for a solution with documents: what was changed while the question was open, or while the files were written, is asked
/// about before anything closes.
#[test]
fn close_solution_when_another_document_is_changed_meanwhile_should_ask_again() {
    for (answer, is_changed_while_saving) in [("dont-save", false), ("save", false), ("save", true)] {
        // Arrange
        let solutions = Solutions::new().expect("the solutions can be written");
        let [first, second] = ["One/a.txt", "One/b.txt"].map(|name| solutions.open_document(name));
        solutions.shell.change(&first);
        solutions.shell.run(CLOSE, &[]);
        let before = number(&solutions.shell);
        let gate = solutions.shell.hold_saving(&first);

        // Act
        if !is_changed_while_saving {
            solutions.shell.change(&second);
        }
        answer_with(&solutions.shell, answer);
        if is_changed_while_saving {
            solutions.shell.change(&second);
        }
        drop(gate);
        solutions.shell.context.run_until_parked();

        // Assert
        let expected = if is_changed_while_saving { vec!["b.txt*"] } else { vec!["b.txt*", "a.txt*"] };
        assert_eq!(items(&solutions.shell), expected, "{answer}, while saving: {is_changed_while_saving}");
        assert_ne!(number(&solutions.shell), before, "{answer}, while saving: {is_changed_while_saving}: it is a new question");
        assert_eq!((solutions.open_name().as_deref(), tabs(&solutions.shell).len()), (Some("One"), 2), "{answer}, while saving: {is_changed_while_saving}");
    }
}

/// Covers RECENTSLN-010 with OUTSIDE-040: when another program has changed the file of a document, a second question comes, and its Cancel closes nothing.
#[test]
fn close_solution_when_another_program_changed_a_file_should_ask_about_it_before_anything_closes() {
    for (answer, is_closed) in [("cancel", false), ("save-mine", true)] {
        // Arrange
        let solutions = Solutions::new().expect("the solutions can be written");
        let document = solutions.open_document("One/a.txt");
        solutions.shell.change(&document);
        solutions.shell.change_on_disk(&document, "theirs");
        solutions.shell.run(CLOSE, &[]);
        answer_with(&solutions.shell, "save");
        let (kind, open_while_asked) = (solutions.shell.state(QUESTION)["kind"].clone(), solutions.open_name());

        // Act
        answer_with(&solutions.shell, answer);

        // Assert
        assert_eq!((kind, open_while_asked.as_deref()), (json!(SAVE_OVER_CHANGES), Some("One")), "{answer}");
        assert_eq!((solutions.open_name().is_none(), tabs(&solutions.shell).is_empty()), (is_closed, is_closed), "{answer}");
    }
}

/// Covers RECENTSLN-008 to RECENTSLN-010 for another solution: the open one and its documents stay until the question is answered, and Cancel leaves them.
#[test]
fn open_project_solution_when_a_document_is_unsaved_should_ask_before_the_other_one_takes_its_place() {
    for answer in ["cancel", "dont-save", "save"] {
        // Arrange
        let solutions = Solutions::new().expect("the solutions can be written");
        let document = solutions.open_document("One/a.txt");
        solutions.shell.change(&document);

        // Act
        solutions.open_solution("Two");
        let (asked, open_while_asked, status) = (items(&solutions.shell), solutions.open_name(), solutions.shell.status());
        answer_with(&solutions.shell, answer);
        if answer != "cancel" {
            solutions.wait_for("Two");
        }

        // Assert
        assert_eq!((asked, open_while_asked.as_deref()), (vec!["a.txt*".to_owned()], Some("One")), "{answer}");
        let expected = if answer == "cancel" { ("One", 1) } else { ("Two", 0) };
        assert_eq!((solutions.open_name().as_deref(), tabs(&solutions.shell).len()), (Some(expected.0), expected.1), "{answer}");
        assert_eq!(solutions.shell.changes_and_saves(&document).map(|(_, saves)| saves), Some(usize::from(answer == "save")), "{answer}");
        assert_eq!(status, "Ready", "{answer}: nothing is being opened while the question is open");
    }
}

/// Covers RECENTSLN-010: a solution that cannot be opened is noticed before anything is asked or closed.
#[test]
fn open_project_solution_when_the_other_one_cannot_be_read_should_ask_and_close_nothing() {
    for content in [None, Some("<Solution")] {
        // Arrange
        let solutions = Solutions::new().expect("the solutions can be written");
        let [changed, _clean] = ["One/a.txt", "One/b.txt"].map(|name| solutions.open_document(name));
        solutions.shell.change(&changed);
        match content {
            Some(damaged) => fs::write(solutions.path("Two"), damaged).expect("the file can be written"),
            None => fs::remove_file(solutions.path("Two")).expect("the file can be deleted"),
        }

        // Act
        solutions.open_solution("Two");

        // Assert
        assert_eq!((solutions.open_name().as_deref(), tabs(&solutions.shell).len()), (Some("One"), 2), "content: {content:?}");
        assert_eq!(number(&solutions.shell), "", "content: {content:?}: there is nothing to decide");
        assert!(solutions.shell.status().contains("could not be loaded"), "content: {content:?}: {}", solutions.shell.status());
        assert!(solutions.shell.context.read(|app| !solutions.shell.solution.read(app).is_loading()), "content: {content:?}");
    }
}

/// Covers RECENTSLN-008: files that were opened without a solution close with the next opening, after the same question.
#[test]
fn open_project_solution_when_only_files_are_open_should_close_them() {
    for is_changed in [false, true] {
        // Arrange
        let solutions = Solutions::new().expect("the solutions can be written");
        solutions.shell.run(CLOSE, &[]);
        let document = solutions.open_document("c.txt");
        if is_changed {
            solutions.shell.change(&document);
        }

        // Act
        solutions.open_solution("Two");
        let asked = items(&solutions.shell);
        if is_changed {
            answer_with(&solutions.shell, "dont-save");
        }
        solutions.wait_for("Two");

        // Assert
        assert_eq!(asked.len(), usize::from(is_changed));
        assert_eq!(tabs(&solutions.shell), Vec::<String>::new(), "changed: {is_changed}");
    }
}

/// Covers RECENTSLN-008: a tab that shows no file stays, and is the active one when the others are gone.
#[test]
fn close_solution_when_a_tab_shows_no_file_should_leave_that_tab() {
    // Arrange
    let solutions = Solutions::new().expect("the solutions can be written");
    let history = PathBuf::from("rustide:history");
    solutions.shell.context.update(|app| {
        let view = app.new(|context| FakeDocumentView { is_file: false, ..FakeDocumentView::new(Path::new("rustide:history"), context) });
        let entry = DocumentEntry::new(&view, app);
        solutions.shell.documents.update(app, |well, context| well.open(entry, context));
    });
    solutions.open_document("One/a.txt");

    // Act
    solutions.shell.run(CLOSE, &[]);

    // Assert
    assert_eq!(solutions.shell.tabs(), (vec![history.clone()], Some(history)));
}

/// Covers MEMPROF-100 with RECENTSLN-008: a tab that shows no file stays with what it keeps nowhere else, so nothing is asked about that.
#[test]
fn close_solution_when_a_tab_without_a_file_keeps_something_should_leave_it_and_ask_nothing() {
    // Arrange
    let solutions = Solutions::new().expect("the solutions can be written");
    solutions.open_view("rustide:heap", |view| (view.is_file, view.loss_on_closing) = (false, Some("2 snapshots")));
    solutions.open_document("One/a.txt");

    // Act
    let outcome = solutions.shell.run(CLOSE, &[]);

    // Assert
    assert_eq!((outcome, number(&solutions.shell)), (CommandOutcome::Completed, String::new()));
    assert_eq!((solutions.open_name(), tabs(&solutions.shell)), (None, vec!["rustide:heap".to_owned()]));
}

/// Covers MEMPROF-100 with EXITING-005 and RECENTSLN-009: unsaved changes are asked about first and what is kept nowhere else second, before an exit and before
/// the solution closes with a file that keeps something. Cancel in the second leaves everything, the changes that were given up in the first included.
#[test]
fn answer_question_when_changes_and_contents_would_be_lost_should_ask_about_one_after_the_other() {
    for (command, is_file, kinds) in
        [("file.exit", false, ["documents.save-changes-before-exit", "documents.lose-contents-before-exit"]), (CLOSE, true, [SAVE_CHANGES, LOSE_CONTENTS])]
    {
        // Arrange
        let solutions = Solutions::new().expect("the solutions can be written");
        let changed = solutions.open_document("One/a.txt");
        solutions.shell.change(&changed);
        solutions.open_view("heap", |view| (view.is_file, view.loss_on_closing) = (is_file, Some("2 snapshots")));
        let kind = || solutions.shell.state(QUESTION).get("kind").and_then(Value::as_str).map(str::to_owned);

        // Act
        solutions.shell.run(command, &[]);
        let first = (kind(), items(&solutions.shell));
        answer_with(&solutions.shell, "dont-save");
        let second = (kind(), items(&solutions.shell));
        answer_with(&solutions.shell, "cancel");

        // Assert
        assert_eq!([first.0.as_deref(), second.0.as_deref()], kinds.map(Some), "{command}");
        assert_eq!([first.1, second.1], [vec!["a.txt*".to_owned()], vec!["heap".to_owned()]], "{command}");
        assert_eq!((kind(), solutions.open_name().as_deref()), (None, Some("One")), "{command}");
        let is_changed = solutions.shell.context.read(|app| solutions.shell.documents.read(app).find(&changed).is_some_and(|entry| entry.is_dirty(app)));
        assert_eq!((tabs(&solutions.shell).len(), is_changed), (2, true), "{command}");
    }
}

/// Covers RECENTSLN-012 with MEMPROF-142 and QUESTION-062: a person closes the solution with a file that keeps something nowhere else. The answer that gives it
/// up closes the solution, so an agent needs Open Solutions for it beside Delete Files; without it the question stays.
#[test]
fn answer_question_when_an_agent_gives_contents_up_before_the_solution_closes_should_need_open_solutions() {
    // Arrange
    let solutions = Solutions::new().expect("the solutions can be written");
    solutions.open_view("heap", |view| (view.is_file, view.loss_on_closing) = (true, Some("2 snapshots")));
    solutions.shell.run(CLOSE, &[]);
    let asked = number(&solutions.shell);

    // Act
    let without = solutions.answer_as_agent(&[DELETE_FILES], "close");
    let afterwards = (number(&solutions.shell), solutions.open_name(), tabs(&solutions.shell).len());
    let with = solutions.answer_as_agent(&[DELETE_FILES, OPEN_SOLUTIONS], "close");

    // Assert
    assert!(matches!(&without, CommandOutcome::Failed { message } if message.contains(OPEN_SOLUTIONS.name)), "{without:?}");
    assert_eq!(afterwards, (asked, Some("One".to_owned()), 1));
    assert_eq!((with, solutions.open_name(), tabs(&solutions.shell).len()), (CommandOutcome::Completed, None, 0));
}

/// Covers MEMPROF-142, MEMPROF-143 and QUESTION-060: an agent that may not read a guarded title gets the title that stands for it, in the state and in the
/// question about what would be lost, and no detail. A person and an agent with the permission get all of it.
#[test]
fn read_state_when_a_title_is_guarded_should_tell_an_agent_only_what_stands_for_it() {
    // Arrange
    let solutions = Solutions::new().expect("the solutions can be written");
    solutions.open_view("heap", |view| {
        (view.is_file, view.loss_on_closing, view.guarded_title) = (false, Some("2 snapshots"), Some("heap: Payroll"));
    });
    let read = |permissions: &[&'static str]| {
        solutions.shell.context.update(|app| {
            CommandDispatcher::run_with_permissions(app, AGENT, permissions.iter().copied().collect(), |agent_app| {
                let title = solutions.shell.documents.read(agent_app).find(Path::new("heap")).map(|entry| entry.title(agent_app).to_string());
                (title, StateRegistry::read(agent_app, QUESTION).and_then(|state| state.pointer("/items/0").cloned()))
            })
        })
    };

    // Act
    solutions.shell.run("file.exit", &[]);
    let without = read(&[]);
    let with = read(&["Read Program Output"]);

    // Assert
    assert_eq!(without, (Some("heap".to_owned()), Some(json!({ "text": "heap", "detail": null, "path": null }))));
    assert_eq!(with, (Some("heap: Payroll".to_owned()), Some(json!({ "text": "heap: Payroll", "detail": "2 snapshots", "path": null }))));
    assert_eq!(items(&solutions.shell), ["heap: Payroll"]);
}

/// Covers RECENTSLN-010: the answer about a solution that is not open any more closes nothing of the one that is.
#[test]
fn answer_question_when_another_solution_is_open_by_then_should_close_nothing() {
    // Arrange
    let solutions = Solutions::new().expect("the solutions can be written");
    let document = solutions.open_document("One/a.txt");
    solutions.shell.change(&document);
    solutions.shell.run(CLOSE, &[]);
    solutions.shell.context.update(|app| solutions.shell.solution.update(app, |service, context| service.open(solutions.path("Two"), context)));
    solutions.wait_for("Two");

    // Act
    let outcome = answer_with(&solutions.shell, "dont-save");

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!((solutions.open_name().as_deref(), tabs(&solutions.shell)), (Some("Two"), vec!["a.txt".to_owned()]));
}

/// Covers RECENTSLN-011 with DEBUGRUN-080: a debugging session that began while the question was open keeps the solution and its documents.
#[test]
fn answer_question_when_a_debugging_session_began_meanwhile_should_not_open_the_other_solution() {
    // Arrange
    let mut debugged = DebuggedShell::new().expect("the shell can be set up");
    debugged.shell.open_solution().expect("the solution opens");
    let other = tempfile::tempdir().expect("a temporary folder can be created");
    let path = other.path().join("Other.slnx");
    fs::write(&path, "<Solution />").expect("the solution can be written");
    let document = debugged.shell.open("a.txt");
    debugged.shell.change(&document);
    debugged.shell.run(OPEN, &[("path", &path.to_string_lossy())]);
    let was_asked = !number(&debugged.shell).is_empty();
    debugged.begin_running(1).expect("the program starts");
    let before = debugged.session();

    // Act
    answer_with(&debugged.shell, "dont-save");

    // Assert
    assert!(was_asked);
    assert_eq!((debugged.session(), debugged.shell.tabs().0), (before, vec![document]));
    assert!(debugged.shell.status().contains("being debugged"), "{}", debugged.shell.status());
}

/// Covers RECENTSLN-012: an agent closes nothing while a document that it may not use has unsaved changes, and is told which.
#[test]
fn close_solution_when_an_agent_may_not_use_an_unsaved_document_should_fail_and_name_it() {
    for (command, name) in [(CLOSE, None), (OPEN, Some("One"))] {
        // Arrange
        let solutions = Solutions::new().expect("the solutions can be written");
        let document = solutions.open_document("c.txt");
        solutions.shell.change(&document);
        let path = name.map(|name| solutions.path(name).to_string_lossy().into_owned());
        let arguments: Vec<(&str, &str)> = path.iter().map(|path| ("path", path.as_str())).collect();

        // Act
        let outcome = solutions.run_as_agent(&[OPEN_SOLUTIONS, DISCARD_UNSAVED_WORK], command, &arguments);

        // Assert
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains("c.txt")), "{command}: {outcome:?}");
        assert_eq!((number(&solutions.shell).as_str(), solutions.open_name().as_deref()), ("", Some("One")), "{command}");
        assert_eq!(solutions.shell.changes_and_saves(&document), Some((true, 0)), "{command}");
    }
}

/// Covers RECENTSLN-012 with QUESTION-062: an agent throws unsaved changes away only with Discard Unsaved Work, whoever wanted to close the solution.
#[test]
fn answer_question_when_an_agent_does_not_save_should_need_the_permission_for_that() {
    for is_asked_by_agent in [false, true] {
        // Arrange
        let solutions = Solutions::new().expect("the solutions can be written");
        let document = solutions.open_document("One/a.txt");
        solutions.shell.change(&document);
        if is_asked_by_agent {
            solutions.run_as_agent(&[OPEN_SOLUTIONS], CLOSE, &[]);
        } else {
            solutions.shell.run(CLOSE, &[]);
        }

        // Act
        let without = solutions.answer_as_agent(&[OPEN_SOLUTIONS], "dont-save");
        let open_after_it = solutions.open_name();
        let with = solutions.answer_as_agent(&[OPEN_SOLUTIONS, DISCARD_UNSAVED_WORK], "dont-save");

        // Assert
        assert!(matches!(&without, CommandOutcome::Failed { message } if message.contains(DISCARD_UNSAVED_WORK.name)), "{is_asked_by_agent}: {without:?}");
        assert_eq!((open_after_it.as_deref(), with), (Some("One"), CommandOutcome::Completed), "asked by the agent: {is_asked_by_agent}");
        assert_eq!((solutions.open_name(), tabs(&solutions.shell).len()), (None, 0), "asked by the agent: {is_asked_by_agent}");
    }
}

/// Covers RECENTSLN-012 with QUESTION-062 and QUESTION-070: an agent that answers a person's question opens the other solution by that, so its answer is
/// refused without Open Solutions and for a solution that it may not use, and the person can still answer.
#[test]
fn answer_question_when_an_agent_would_open_the_other_solution_should_need_what_opening_needs() {
    for answer in ["save", "dont-save"] {
        // Arrange
        let solutions = Solutions::new().expect("the solutions can be written");
        let document = solutions.open_document("One/a.txt");
        solutions.shell.change(&document);
        solutions.open_solution("Two");
        let asked = number(&solutions.shell);

        // Act
        let without = solutions.answer_as_agent(&[DISCARD_UNSAVED_WORK], answer);
        let outside = solutions.answer_as_agent(&[DISCARD_UNSAVED_WORK, OPEN_SOLUTIONS], answer);

        // Assert
        assert!(matches!(&without, CommandOutcome::Failed { message } if message.contains(OPEN_SOLUTIONS.name)), "{answer}: {without:?}");
        assert!(matches!(&outside, CommandOutcome::Failed { message } if message.contains("outside the folders")), "{answer}: {outside:?}");
        assert_eq!((number(&solutions.shell), solutions.open_name().as_deref()), (asked, Some("One")), "{answer}: the question stays");
        assert_eq!(solutions.shell.changes_and_saves(&document), Some((true, 0)), "{answer}");
        answer_with(&solutions.shell, answer);
        solutions.wait_for("Two");
    }
}

/// Covers RECENTSLN-012: a person wants to open a solution whose path only the disk shows to lead outside the agent's folders. The agent whose answer would
/// open it is told so before anything closes, whether it saves or not.
#[test]
fn answer_question_when_only_the_disk_shows_that_the_other_solution_is_outside_should_close_nothing() {
    for answer in ["save", "dont-save"] {
        // Arrange
        let solutions = Solutions::new().expect("the solutions can be written");
        let files = SolutionOnDisk::new();
        files.write("Outside/Sample.slnx", "<Solution />");
        let document = files.write("Shop/a.txt", "");
        files.link_folder("Shop/Linked", "Outside");
        solutions.shell.open_solution_in(&files.path("Shop")).expect("the solution can be written");
        solutions.shell.open(&document.to_string_lossy());
        solutions.shell.change(&document);
        solutions.shell.run(OPEN, &[("path", &files.path("Shop/Linked/Sample.slnx").to_string_lossy())]);
        let was_asked = !number(&solutions.shell).is_empty();
        solutions.leave_open_solutions_on();

        // Act
        let outcome = solutions.answer_as_agent(&[DISCARD_UNSAVED_WORK, OPEN_SOLUTIONS], answer);

        // Assert
        assert!(was_asked, "{answer}");
        assert_eq!(outcome, CommandOutcome::Completed, "{answer}: its name shows nothing");
        assert_eq!((solutions.open_name().as_deref(), tabs(&solutions.shell)), (Some("Shop"), vec!["a.txt".to_owned()]), "{answer}");
        assert!(solutions.shell.status().contains("outside the folders"), "{answer}: {}", solutions.shell.status());
        assert_eq!(solutions.shell.changes_and_saves(&document).map(|(is_changed, _)| is_changed), Some(answer != "save"), "{answer}");
    }
}

/// Covers RECENTSLN-010 and QUESTION-022: what changes while Rustide looks at the disk for the agent that answered is asked about before anything closes.
#[test]
fn answer_question_when_a_document_is_changed_while_the_disk_is_asked_should_ask_again() {
    // Arrange
    let solutions = Solutions::new().expect("the solutions can be written");
    fs::create_dir_all(solutions.folder.path().join("One/Inner")).expect("the folder can be made");
    fs::write(solutions.path("One/Inner"), "<Solution />").expect("the solution can be written");
    let [first, second] = ["One/a.txt", "One/b.txt"].map(|name| solutions.open_document(name));
    solutions.shell.change(&first);
    solutions.open_solution("One/Inner");
    solutions.leave_open_solutions_on();
    let names = [DISCARD_UNSAVED_WORK.name, OPEN_SOLUTIONS.name].into();
    let arguments = CommandArguments::default().with("question", number(&solutions.shell)).with("answer", "dont-save");
    let answer = |app: &mut gpui::App| CommandDispatcher::run(CommandId::new("window.answer-question"), &arguments, app);

    // Act
    let outcome = solutions.shell.context.update(|app| CommandDispatcher::run_with_permissions(app, AGENT, names, answer));
    solutions.shell.change(&second);
    solutions.shell.context.run_until_parked();

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(items(&solutions.shell), ["b.txt*", "a.txt*"]);
    assert_eq!((solutions.open_name().as_deref(), tabs(&solutions.shell).len()), (Some("One"), 2), "nothing closes before the new answer");
}

/// Covers RECENTSLN-008 and RECENTSLN-012: an agent that may open solutions opens another one of the open solution's folder, whose documents close. The
/// permission stays on, because it is asked about again when the solution is read (MCPOPTIONS-066).
#[test]
fn open_project_solution_when_an_agent_opens_one_of_the_same_folder_should_open_it() {
    for is_changed in [false, true] {
        // Arrange
        let solutions = Solutions::new().expect("the solutions can be written");
        fs::create_dir_all(solutions.folder.path().join("One/Inner")).expect("the folder can be made");
        fs::write(solutions.path("One/Inner"), "<Solution />").expect("the solution can be written");
        let document = solutions.open_document("One/a.txt");
        if is_changed {
            solutions.shell.change(&document);
        }

        solutions.leave_open_solutions_on();

        // Act
        let outcome = solutions.run_as_agent(&[OPEN_SOLUTIONS], OPEN, &[("path", &solutions.path("One/Inner").to_string_lossy())]);
        if is_changed {
            solutions.answer_as_agent(&[OPEN_SOLUTIONS], "save");
        }
        solutions.wait_for("One/Inner");

        // Assert
        assert!(!matches!(outcome, CommandOutcome::Failed { .. }), "changed: {is_changed}: {outcome:?}");
        assert_eq!((solutions.open_name().as_deref(), tabs(&solutions.shell).len()), (Some("Inner"), 0), "changed: {is_changed}");
    }
}

/// Covers RECENTSLN-010: Close Solution gives up what is about to be opened, together with the open solution.
#[test]
fn close_solution_when_another_one_is_being_looked_at_should_open_neither() {
    // Arrange
    let solutions = Solutions::new().expect("the solutions can be written");
    solutions.open_document("One/a.txt");
    let arguments = CommandArguments::default().with("path", solutions.path("Two").to_string_lossy());

    // Act
    solutions.shell.context.update(|app| {
        CommandDispatcher::run(CommandId::new(OPEN), &arguments, app);
        CommandDispatcher::run(CommandId::new(CLOSE), &CommandArguments::default(), app);
    });
    solutions.shell.context.run_until_parked();

    // Assert
    let is_loading = solutions.shell.context.read(|app| SolutionService::is_loading(solutions.shell.solution.read(app)));
    assert_eq!((solutions.open_name(), tabs(&solutions.shell).len(), is_loading), (None, 0, false));
}
