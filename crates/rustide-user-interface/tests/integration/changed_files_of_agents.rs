//! Integration tests for what the shell does for an agent with the changed files of a feature that are not documents, such as project files: what Save All
//! and Save Selected Items answer, and on whose behalf a feature saves (BUILDCONFIG-054, MCPOPTIONS-054, MCPOPTIONS-059); and what the other commands that
//! go on after they return answer (DOCWELL-060).

use std::{
    cell::RefCell,
    fs,
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::Task;
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_testkit::link_folder;
use rustide_user_interface::{ANSWER_QUESTION, ChangedFilesHook, CommandDispatcher, register_changed_files, save_document};

use crate::{
    asked_questions::answer_arguments,
    file_command_shell::{EXPLORER, FileCommandShell, one},
};

/// What an agent is told about a file in none of the folders it may use (MCPOPTIONS-059).
const OUTSIDE_REFUSAL: &str = "This did not run. The file is outside the folders AI agents may use.";

/// An agent with no folders but those of the open solution.
const AGENT: CommandOrigin = CommandOrigin::Agent(None);

/// What a feature was asked to save: the scope of each call, and on whose behalf it came.
type SaveCalls = Rc<RefCell<Vec<(Option<Vec<PathBuf>>, CommandOrigin)>>>;

/// Registers a feature whose changed files are `files` and whose saving ends as `outcome`, and returns what it is asked to save from now on.
fn register_feature(shell: &FileCommandShell, files: &[&Path], outcome: Result<(), String>) -> SaveCalls {
    let calls = SaveCalls::default();
    let recorded = Rc::clone(&calls);
    let listed: Vec<PathBuf> = files.iter().map(|file| file.to_path_buf()).collect();
    shell.context.update(|app| {
        register_changed_files(
            app,
            ChangedFilesHook {
                changed_files: Rc::new(move |_| listed.clone()),
                save: Rc::new(move |save_app, only| {
                    recorded.borrow_mut().push((only.map(<[PathBuf]>::to_vec), CommandDispatcher::origin(save_app)));
                    Some(Task::ready(outcome.clone()))
                }),
            },
        );
    });
    calls
}

/// Runs the command `id` with `arguments` for the agent, with all permissions on, and lets what it started settle.
fn run_as_the_agent(shell: &FileCommandShell, id: CommandId, arguments: &CommandArguments) -> CommandOutcome {
    let outcome = shell.context.update(|app| {
        let all = CommandDispatcher::permissions(app).iter().map(|permission| permission.name).collect();
        CommandDispatcher::run_with_permissions(app, AGENT, all, |agent_app| CommandDispatcher::run(id, arguments, agent_app))
    });
    shell.context.run_until_parked();
    outcome
}

/// Returns the result of a save command that left out the file at `path` because it is in none of the agent's folders.
fn left_out(path: &Path) -> CommandOutcome {
    CommandOutcome::Failed { message: format!("{} could not be saved: {OUTSIDE_REFUSAL}", path.display()) }
}

/// Covers BUILDCONFIG-054 and MCPOPTIONS-054: the result of Save All names each changed file of a feature that is outside the agent's folders, as it does
/// for a document, and no file in them. A person gets no such result. The feature is asked to save each time, on behalf of whoever ran the command.
#[test]
fn save_all_when_a_changed_file_of_a_feature_is_outside_the_folders_of_the_agent_should_fail_and_name_only_that_file() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let [folder, elsewhere] = [(); 2].map(|()| tempfile::tempdir().expect("a temporary folder can be created"));
    shell.open_solution_in(folder.path()).expect("the solution can be written");
    let (inside, outside) = (folder.path().join("App.csproj"), elsewhere.path().join("Tools.csproj"));
    let calls = register_feature(&shell, &[&inside, &outside], Ok(()));

    // Act
    let by_the_agent = run_as_the_agent(&shell, CommandId::new("file.save-all"), &CommandArguments::default());
    let by_a_person = shell.run("file.save-all", &[]);

    // Assert
    assert_eq!(by_the_agent, left_out(&outside));
    assert_eq!(by_a_person, CommandOutcome::Completed);
    assert_eq!(*calls.borrow(), [(None, AGENT), (None, CommandOrigin::User)]);
}

/// Covers BUILDCONFIG-054 and MCPOPTIONS-054 for Save Selected Items: its result names the changed file of a feature that the selected items stand for and
/// that is outside the agent's folders, and no file that they do not stand for. The selected document is saved all the same.
#[test]
fn save_when_a_selected_changed_file_of_a_feature_is_outside_the_folders_of_the_agent_should_fail_and_name_it() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let [folder, elsewhere] = [(); 2].map(|()| tempfile::tempdir().expect("a temporary folder can be created"));
    shell.open_solution_in(folder.path()).expect("the solution can be written");
    let document = shell.open(&folder.path().join("a.txt").to_string_lossy());
    shell.change(&document);
    let (selected, other) = (elsewhere.path().join("Tools.csproj"), elsewhere.path().join("Other.csproj"));
    let calls = register_feature(&shell, &[&selected, &other], Ok(()));
    shell.select(&one("Tools"), &[&document, &selected]);
    shell.show(EXPLORER);

    // Act
    let outcome = run_as_the_agent(&shell, CommandId::new("file.save"), &CommandArguments::default());

    // Assert
    assert_eq!(outcome, left_out(&selected));
    assert_eq!(shell.changes_and_saves(&document), Some((false, 1)));
    assert_eq!(*calls.borrow(), [(Some(vec![selected]), AGENT)]);
}

/// Covers FILECMD-045: a save goes on after its command has returned, so an agent is told that it has started as long as there is something to write, each
/// time with another number, and that all is done only when nothing has to be saved. A person's save is answered as before.
#[test]
fn save_when_an_agent_runs_it_should_say_that_it_is_done_only_when_nothing_has_to_be_saved() {
    for id in ["file.save", "file.save-all"] {
        // Arrange
        let shell = FileCommandShell::new().expect("the shell can be set up");
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        shell.open_solution_in(folder.path()).expect("the solution can be written");
        let document = shell.open(&folder.path().join("a.txt").to_string_lossy());
        let save = || run_as_the_agent(&shell, CommandId::new(id), &CommandArguments::default());

        // Act
        shell.change(&document);
        let first = save();
        let without_changes = save();
        shell.change(&document);
        let second = save();
        shell.change(&document);
        let by_a_person = shell.run(id, &[]);

        // Assert
        let number_of = |outcome: &CommandOutcome| if let CommandOutcome::Started { operation } = outcome { Some(*operation) } else { None };
        assert!(number_of(&first).is_some() && number_of(&second).is_some(), "{id}: {first:?}, {second:?}");
        assert_ne!(number_of(&first), number_of(&second), "{id}");
        assert_eq!((without_changes, by_a_person), (CommandOutcome::Completed, CommandOutcome::Completed), "{id}");
        assert_eq!(shell.changes_and_saves(&document), Some((false, 3)), "{id}");
    }
}

/// Covers FILECMD-045 for the files of a feature that are not documents: Save All of an agent has started when only such a file is written.
#[test]
fn save_all_when_an_agent_saves_only_a_file_of_a_feature_should_say_that_it_has_started() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    shell.open_solution_in(folder.path()).expect("the solution can be written");
    register_feature(&shell, &[&folder.path().join("App.csproj")], Err("App.csproj could not be written".to_owned()));

    // Act
    let outcome = run_as_the_agent(&shell, CommandId::new("file.save-all"), &CommandArguments::default());

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    assert_eq!(shell.status(), "App.csproj could not be written", "the result is read in the status bar");
}

/// Covers FILECMD-045 and PEEK-028: a feature that saves a named document for an agent gets the number of the save while there is something to write, and none
/// afterwards.
#[test]
fn save_document_when_an_agent_asks_for_it_should_give_a_number_only_while_there_is_something_to_write() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    shell.open_solution_in(folder.path()).expect("the solution can be written");
    let document = shell.open(&folder.path().join("a.txt").to_string_lossy());
    shell.change(&document);
    let save = || {
        let started = shell.context.update(|app| CommandDispatcher::run_for(app, AGENT, |agent_app| save_document(&document, agent_app)));
        shell.context.run_until_parked();
        started
    };

    // Act
    let numbers = [save(), save()];

    // Assert
    assert!(matches!(numbers, [Ok(Some(_)), Ok(None)]), "{numbers:?}");
    assert_eq!(shell.changes_and_saves(&document), Some((false, 1)));
}

/// Covers FILECMD-045: the commands say where an agent finds how a save went, by the names of states that exist.
#[test]
fn save_commands_when_described_should_name_the_states_that_tell_how_a_save_went() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");

    for id in ["file.save", "file.save-all"] {
        // Act
        let note = shell.context.read(|app| CommandDispatcher::command(app, CommandId::new(id))).and_then(|command| command.result_note).unwrap_or_default();

        // Assert
        for state in ["shell.documents", "shell.status-bar", "shell.question"] {
            assert!(note.contains(state), "{id}: {note}");
            assert!(!shell.state(state).is_null() || state == "shell.question", "{state} is no state");
        }
    }
}

/// Covers BUILDCONFIG-054 for the answer Save before a solution closes: when an agent gives it to the question of a person, the features save on behalf of
/// that agent, so that they leave out what it may not change. The solution stays open when a file was left out, and the status bar says why.
#[test]
fn answer_question_when_an_agent_answers_save_before_the_solution_closes_should_let_the_features_save_for_the_agent() {
    // Arrange
    let mut shell = FileCommandShell::new().expect("the shell can be set up");
    shell.open_solution().expect("the solution opens");
    let calls = register_feature(&shell, &[Path::new("C:/work/Demo.csproj")], Err("Demo.csproj was left out".to_owned()));
    let closing = shell.run("file.close-solution", &[]);
    let CommandOutcome::Asked { question } = closing else { panic!("closing asks first: {closing:?}") };

    // Act
    run_as_the_agent(&shell, ANSWER_QUESTION, &answer_arguments(&question.to_string(), "save"));

    // Assert
    assert_eq!(*calls.borrow(), [(None, AGENT)]);
    assert!(!shell.state("workspace.solution").is_null(), "the solution was closed with a file that was not saved");
    assert_eq!(shell.status(), "Demo.csproj was left out");
}

/// Covers DOCWELL-060: where a file really is takes a look at the disk, so an agent is told that restoring its tab has started, each time with another number,
/// and never that it is done: a file that a link leads out of its folders stays closed, and the status bar says why. A person's command is done at once.
#[test]
fn restore_closed_tab_when_an_agent_runs_it_should_say_that_it_has_started() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let [folder, elsewhere] = [(); 2].map(|()| tempfile::tempdir().expect("a temporary folder can be created"));
    fs::write(folder.path().join("a.txt"), "inside").expect("the folder is writable");
    fs::write(elsewhere.path().join("b.txt"), "outside").expect("the folder is writable");
    link_folder(elsewhere.path(), &folder.path().join("leads-out")).expect("the folder can be linked");
    shell.open_solution_in(folder.path()).expect("the solution can be written");
    let restore = CommandId::new("window.restore-closed-tab");
    let open_and_close = |path: PathBuf| {
        let opened = shell.open(&path.to_string_lossy());
        shell.run("window.close-document", &[]);
        opened
    };
    let inside = open_and_close(folder.path().join("a.txt"));
    let of_the_inside = run_as_the_agent(&shell, restore, &CommandArguments::default());
    let after_the_inside = shell.tabs().0;
    let linked = open_and_close(folder.path().join("leads-out").join("b.txt"));

    // Act
    let of_the_linked = run_as_the_agent(&shell, restore, &CommandArguments::default());
    let (after_the_linked, status) = (shell.tabs().0, shell.status());
    let by_a_person = shell.run("window.restore-closed-tab", &[]);

    // Assert
    assert_eq!((of_the_inside, of_the_linked), (CommandOutcome::Started { operation: 1 }, CommandOutcome::Started { operation: 2 }));
    assert_eq!((&after_the_inside, &after_the_linked), (&vec![inside.clone()], &vec![inside.clone()]), "status: {status}");
    assert!(status.contains("This did not run."), "status: {status}");
    assert_eq!((by_a_person, shell.tabs().0), (CommandOutcome::Completed, vec![linked, inside]));
}
