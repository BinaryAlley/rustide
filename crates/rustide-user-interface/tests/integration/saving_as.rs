//! Integration tests for File > Close, for Save As, and for saving new documents that have no file (specs/shell/file-commands.md, FILECMD-046 to FILECMD-052).
//! gpui's test platform answers the save dialog, so none opens.

use std::{
    collections::BTreeSet,
    env, fs,
    path::{Path, PathBuf},
};

use gpui::App;
use rustide_commands::{AgentConnectionId, CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_host_protocol::MessageToHost;
use rustide_text::{ByteOffset, LineIndex, TextPosition};
use rustide_user_interface::{
    AgentFolders, BreakpointService, CommandDispatcher, DELETE_FILES, Evaluations, FolderPlace, LanguageHost, SavePurpose, SolutionState, StateRegistry,
    fail_path_dialogs,
    fixtures::{expect_other_threads, switch_mcp},
    save_changed_documents,
};
use rustide_workspace::{
    EvaluationWork, SourcePosition,
    fixtures::{FakeLanguageHost, one_project_load},
};
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::{
    fake_document_view::report_insertion,
    file_command_shell::{FileCommandShell, UNTOUCHED},
};

/// File > Close.
const CLOSE: &str = "file.close";

/// File > Save As.
const SAVE_AS: &str = "file.save-as";

/// Save All.
const SAVE_ALL: &str = "file.save-all";

/// The state that shows the open question.
const QUESTION: &str = "shell.question";

/// What the status bar says when something was saved.
const SAVED: &str = "Item(s) Saved";

/// The agent of these tests.
const AGENT: AgentConnectionId = AgentConnectionId::new(7);

/// Returns the shell with the changed document `a.txt`, which has a text, a folder for new files, and the path of the document.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn shell_with_a_document() -> Result<(FileCommandShell, TempDir, PathBuf), String> {
    let shell = FileCommandShell::new()?;
    let folder = tempfile::tempdir().map_err(|error| error.to_string())?;
    let path = folder.path().join("a.txt");
    fs::write(&path, "old").map_err(|error| error.to_string())?;
    shell.run("file.open-file", &[("path", &path.to_string_lossy())]);
    shell.give_text(&path, "mine");
    shell.change(&path);
    shell.set_status(UNTOUCHED);
    Ok((shell, folder, path))
}

/// Answers the save dialog that was opened first with `chosen`, and returns the folder that it started in.
fn answer_dialog(shell: &FileCommandShell, chosen: Option<&Path>) -> PathBuf {
    let mut started_in = PathBuf::new();
    shell.context.simulate_new_path_selection(|folder| {
        started_in = folder.to_path_buf();
        chosen.map(Path::to_path_buf)
    });
    shell.context.run_until_parked();
    started_in
}

/// Gives `answer` to the open question.
fn answer_question(shell: &FileCommandShell, answer: &str) {
    let number = shell.state(QUESTION).get("id").map_or_default(Value::to_string);
    shell.run("window.answer-question", &[("question", &number), ("answer", answer)]);
}

/// Runs the command `id` for the agent, which may use `folder` and for which the permissions `permitted` are on. MCP is on, also for what goes on later.
fn run_as_agent(shell: &FileCommandShell, folder: &Path, permitted: &[&'static str], id: &'static str, path: Option<&Path>) -> CommandOutcome {
    let arguments = path.map_or_else(CommandArguments::default, |given| CommandArguments::default().with("path", given.to_string_lossy()));
    let permitted: BTreeSet<&'static str> = permitted.iter().copied().collect();
    let outcome = shell.context.update(|app| {
        switch_mcp(app, true);
        AgentFolders::give(app, AGENT, vec![FolderPlace::new(folder).follow()]);
        CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(Some(AGENT)), permitted, |agent_app| {
            CommandDispatcher::run(CommandId::new(id), &arguments, agent_app)
        })
    });
    shell.context.run_until_parked();
    outcome
}

/// Covers FILECMD-046: the row closes the active document alone, and asks when it has unsaved changes. Its shortcut stays with the other command.
#[test]
fn close_when_a_document_is_active_should_do_what_its_close_button_does() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let is_enabled_without = shell.is_enabled(CLOSE);
    let [first, second] = ["close-a.txt", "close-b.txt"].map(|name| shell.open(name));
    let is_enabled = shell.is_enabled(CLOSE);

    // Act
    let closed = shell.run(CLOSE, &[]);
    let after_closing = shell.tabs();
    shell.change(&first);
    let asked = shell.run(CLOSE, &[]);
    let while_asking = (shell.tabs().0, shell.state(QUESTION)["kind"].clone());
    answer_question(&shell, "dont-save");

    // Assert
    assert_eq!((is_enabled_without, is_enabled), (false, true));
    assert_eq!(closed, CommandOutcome::Completed);
    assert_eq!(after_closing, (vec![first.clone()], Some(first.clone())), "{second:?} was the active one");
    assert!(matches!(asked, CommandOutcome::Asked { .. }), "{asked:?}");
    assert_eq!(while_asking, (vec![first], json!("documents.save-changes")));
    assert_eq!(shell.tabs().0, Vec::<PathBuf>::new());
    let shortcut = shell.context.read(|app| CommandDispatcher::command(app, CommandId::new(CLOSE))).and_then(|command| command.shortcut);
    assert_eq!(shortcut, None);
}

/// Covers FILECMD-047, FILECMD-048 and FILECMD-049: the dialog starts in the folder of the file, and the same tab is that of the new file then.
#[test]
fn save_as_when_a_file_is_chosen_should_make_the_document_that_of_the_new_file() {
    // Arrange
    let (shell, folder, path) = shell_with_a_document().expect("the shell can be set up");
    let other = shell.open("save-as-other.txt");
    shell.run("window.activate-document", &[("path", &path.to_string_lossy())]);
    shell.run("window.pin-tab", &[]);
    let chosen = folder.path().join("b.txt");

    // Act
    let outcome = shell.run(SAVE_AS, &[]);
    let started_in = answer_dialog(&shell, Some(&chosen));

    // Assert
    assert_eq!((outcome, started_in.as_path()), (CommandOutcome::Completed, folder.path()));
    assert_eq!(shell.tabs(), (vec![chosen.clone(), other], Some(chosen.clone())));
    assert_eq!(shell.changes_and_saves(&chosen), Some((false, 1)));
    assert_eq!(shell.status(), SAVED);
    let document = shell.state("shell.documents").pointer("/documents/0").cloned().unwrap_or_default();
    assert_eq!((&document["title"], &document["isPinned"], &document["isDirty"]), (&json!("b.txt"), &json!(true), &json!(false)));
    assert_eq!(fs::read_to_string(&path).expect("the old file is there"), "old");
}

/// Covers FILECMD-047: nothing changes and nothing is said when the dialog is canceled, and the reason is said when there is none.
#[test]
fn save_as_when_no_file_is_chosen_should_change_nothing() {
    for fails in [false, true] {
        // Arrange
        let (shell, _folder, path) = shell_with_a_document().expect("the shell can be set up");
        if fails {
            shell.context.update(|app| fail_path_dialogs(app, "no portal"));
        }

        // Act
        shell.run(SAVE_AS, &[]);
        if !fails {
            answer_dialog(&shell, None);
        }

        // Assert
        assert_eq!((shell.tabs().0, shell.changes_and_saves(&path)), (vec![path], Some((true, 0))), "fails: {fails}");
        let shown = shell.status();
        assert!(if fails { shown.contains("no portal") } else { shown == UNTOUCHED }, "fails: {fails}, shown: {shown}");
    }
}

/// Covers FILECMD-047: a document without a text, such as a window in a tab, cannot be saved, and no dialog opens for it.
#[test]
fn save_as_when_the_document_has_no_text_should_fail_and_say_so() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    shell.open("save-as-no-text.txt");

    // Act
    let outcome = shell.run(SAVE_AS, &[]);

    // Assert
    assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains("no text")), "{outcome:?}");
    assert!(!shell.context.did_prompt_for_new_path());
}

/// Covers FILECMD-047 and FILECMD-050: there is never more than one dialog, a path has to say where it is, and a document that was closed while the dialog was
/// open is not written.
#[test]
fn save_as_when_nothing_can_be_written_should_write_nothing() {
    // Arrange
    let (shell, folder, path) = shell_with_a_document().expect("the shell can be set up");
    let chosen = folder.path().join("b.txt");

    // Act
    let relative = shell.run(SAVE_AS, &[("path", "b.txt")]);
    shell.run(SAVE_AS, &[]);
    let second = shell.run(SAVE_AS, &[]);
    shell.documents.update(&mut shell.context.to_async(), |well, context| well.close(&path, context)).expect("the document is open");
    answer_dialog(&shell, Some(&chosen));

    // Assert
    assert!(matches!(&relative, CommandOutcome::Failed { message } if message.contains("absolute")), "{relative:?}");
    assert!(matches!(&second, CommandOutcome::Failed { message } if message.contains("open already")), "{second:?}");
    assert!(!shell.context.did_prompt_for_new_path() && !chosen.exists());
    assert!(shell.status().contains("its document was closed"), "shown: {}", shell.status());
}

/// Covers FILECMD-048: the document's own file is saved as always, so that the version of another program is not lost.
#[test]
fn save_as_when_the_own_file_is_chosen_should_save_as_always() {
    // Arrange
    let (shell, _folder, path) = shell_with_a_document().expect("the shell can be set up");
    shell.change_on_disk(&path, "theirs");

    // Act
    shell.run(SAVE_AS, &[]);
    answer_dialog(&shell, Some(&path));
    let asked = shell.state(QUESTION)["kind"].clone();
    answer_question(&shell, "save-mine");

    // Assert
    assert_eq!(asked, json!("documents.save-over-changes"));
    assert_eq!(shell.changes_and_saves(&path), Some((false, 1)));
}

/// Covers FILECMD-050 and FILECMD-052: what cannot be done changes nothing, and the status bar names the file and says why.
#[test]
fn save_as_when_it_cannot_be_done_should_change_nothing_and_say_why() {
    for case in ["open", "failing", "exists"] {
        // Arrange
        let (shell, folder, path) = shell_with_a_document().expect("the shell can be set up");
        let chosen = folder.path().join("b.txt");
        let (expected, open) = match case {
            "open" => {
                shell.run("file.open-file", &[("path", &chosen.to_string_lossy())]);
                shell.run("window.activate-document", &[("path", &path.to_string_lossy())]);
                ("open in another tab", vec![chosen.clone(), path.clone()])
            }
            "failing" => {
                shell.fail_saving(&path, "the disk is full");
                ("the disk is full", vec![path.clone()])
            }
            _ => {
                fs::write(&chosen, "theirs").expect("the file can be written");
                ("exists already", vec![path.clone()])
            }
        };

        // Act
        if case == "exists" {
            shell.run(SAVE_AS, &[("path", &chosen.to_string_lossy())]);
        } else {
            shell.run(SAVE_AS, &[]);
            answer_dialog(&shell, Some(&chosen));
        }

        // Assert
        assert_eq!((shell.tabs().0, shell.changes_and_saves(&path)), (open, Some((true, 0))), "case: {case}");
        let shown = shell.status();
        assert!(shown.contains(&*chosen.to_string_lossy()) && shown.contains(expected), "case: {case}, shown: {shown}");
    }
}

/// Covers FILECMD-049: the breakpoints of the document are in the new file, in place of those of a file that was replaced, and none is left in the old one.
#[test]
fn save_as_when_the_document_has_breakpoints_should_move_them_to_the_new_file() {
    // Arrange
    let (shell, folder, path) = shell_with_a_document().expect("the shell can be set up");
    let chosen = folder.path().join("b.txt");
    let place = |line| SourcePosition { line, column: Some(1) }..SourcePosition { line, column: Some(5) };
    let service = shell.context.update(|app| {
        let service = BreakpointService::register(app, &shell.solution, None).expect("nobody has registered it");
        service.update(app, |breakpoints, context| {
            breakpoints.set(&path, place(3), context);
            breakpoints.set(&chosen, place(9), context);
        });
        service
    });

    // Act
    shell.run(SAVE_AS, &[]);
    answer_dialog(&shell, Some(&chosen));

    // Assert
    let lines = |file: &Path| shell.context.read(|app| service.read(app).in_file(file).map(|listed| listed.breakpoint.line()).collect::<Vec<_>>());
    assert_eq!((lines(&path), lines(&chosen)), (Vec::new(), vec![3]));
}

/// Covers FILECMD-049: going back leads to where the user was in the document, which has another name now.
#[test]
fn save_as_when_the_history_has_places_in_the_document_should_keep_them_in_it() {
    // Arrange
    let (shell, folder, path) = shell_with_a_document().expect("the shell can be set up");
    let chosen = folder.path().join("b.txt");
    let other = shell.open("save-as-history.txt");
    shell.run("window.activate-document", &[("path", &path.to_string_lossy())]);
    shell.run(SAVE_AS, &[]);
    answer_dialog(&shell, Some(&chosen));
    shell.run("window.activate-document", &[("path", &other.to_string_lossy())]);

    // Act
    shell.run("view.navigate-backward", &[]);

    // Assert
    assert_eq!(shell.tabs().1, Some(chosen));
    assert_eq!(shell.caret(&shell.tabs().1.unwrap_or_default()), Some((LineIndex::new(0).get(), ByteOffset::new(0).get())));
}

/// Covers FILECMD-047 and FILECMD-051: a document without a file gets one through the dialog, which starts in the folder of the solution, or in the user's own.
#[test]
fn save_when_the_document_has_no_file_should_ask_for_one() {
    for has_solution in [false, true] {
        // Arrange
        let shell = FileCommandShell::new().expect("the shell can be set up");
        let folder = tempfile::tempdir().expect("a folder can be made");
        if has_solution {
            shell.start_with_solution_in(folder.path()).expect("the solution opens");
        }
        shell.open_new("New 1.txt");
        let chosen = folder.path().join("named.txt");

        // Act
        shell.run("file.save", &[]);
        let started_in = answer_dialog(&shell, Some(&chosen));

        // Assert
        let expected = if has_solution { Some(folder.path().to_path_buf()) } else { env::home_dir() };
        assert_eq!(Some(started_in), expected, "has a solution: {has_solution}");
        assert_eq!((shell.tabs().0, shell.status().as_str()), (vec![chosen.clone()], SAVED));
        assert_eq!(shell.changes_and_saves(&chosen), Some((false, 1)));
        assert_eq!(shell.state("shell.documents").pointer("/documents/0/isFile"), Some(&json!(true)));
    }
}

/// Covers FILECMD-051: Save All asks for one document after the other, after those that have a file, and goes on after a canceled dialog.
#[test]
fn save_all_when_several_documents_have_no_file_should_ask_one_after_the_other() {
    // Arrange
    let (shell, folder, path) = shell_with_a_document().expect("the shell can be set up");
    let names = ["New 1.txt", "New 2.txt"].map(|name| shell.open_new(name));
    let chosen = folder.path().join("named.txt");

    // Act
    shell.run(SAVE_ALL, &[]);
    let saved_first = shell.changes_and_saves(&path);
    let before = shell.tabs().0;
    answer_dialog(&shell, None);
    let is_asked_again = shell.context.did_prompt_for_new_path();
    answer_dialog(&shell, Some(&chosen));

    // Assert
    assert_eq!((saved_first, before.len(), is_asked_again), (Some((false, 1)), 3, true));
    assert!(!shell.context.did_prompt_for_new_path());
    let tabs = shell.tabs().0;
    assert!(tabs.contains(&chosen) && names.iter().filter(|name| tabs.contains(name)).count() == 1, "{tabs:?}");
}

/// Covers FILECMD-051: "Save" in the question before a document closes asks for the file, and canceling that keeps the document.
#[test]
fn answer_question_when_the_document_has_no_file_should_close_it_only_once_it_is_saved() {
    for is_saved in [true, false] {
        // Arrange
        let shell = FileCommandShell::new().expect("the shell can be set up");
        let folder = tempfile::tempdir().expect("a folder can be made");
        let identifier = shell.open_new("New 1.txt");
        shell.run(CLOSE, &[]);

        // Act
        answer_question(&shell, "save");
        answer_dialog(&shell, is_saved.then_some(folder.path().join("named.txt").as_path()));

        // Assert
        let expected = if is_saved { Vec::new() } else { vec![identifier] };
        assert_eq!(shell.tabs().0, expected, "saved: {is_saved}");
        assert_eq!(shell.state(QUESTION)["id"], Value::Null, "saved: {is_saved}");
    }
}

/// Covers FILECMD-051: a canceled dialog cancels the closing of the solution at once. What was saved before stays saved.
#[test]
fn close_solution_when_a_dialog_is_canceled_should_keep_everything_open() {
    // Arrange
    let (shell, _folder, path) = shell_with_a_document().expect("the shell can be set up");
    let solution = tempfile::tempdir().expect("a folder can be made");
    shell.start_with_solution_in(solution.path()).expect("the solution opens");
    for name in ["New 1.txt", "New 2.txt"] {
        shell.open_new(name);
    }
    shell.run("file.close-solution", &[]);

    // Act
    answer_question(&shell, "save");
    answer_dialog(&shell, None);

    // Assert
    assert!(!shell.context.did_prompt_for_new_path(), "nothing more is asked");
    assert_eq!((shell.tabs().0.len(), shell.changes_and_saves(&path)), (3, Some((false, 1))));
    assert!(shell.context.read(|app| shell.solution.read(app).session().is_some()), "the solution stays");
}

/// Covers BUILD-020 and FILECMD-051: what saves before it works with the files on the disk leaves a document alone that has none.
#[test]
fn save_changed_documents_when_a_document_has_no_file_should_leave_it_alone() {
    // Arrange
    let (shell, _folder, path) = shell_with_a_document().expect("the shell can be set up");
    let identifier = shell.open_new("New 1.txt");

    // Act
    let saving = shell.context.update(|app| save_changed_documents(&shell.documents, SavePurpose::SAVING, app));
    let saved = shell.context.foreground_executor().block_test(saving);
    shell.context.run_until_parked();

    // Assert
    assert_eq!((saved, shell.context.did_prompt_for_new_path()), (Ok(()), false));
    assert_eq!((shell.changes_and_saves(&path), shell.changes_and_saves(&identifier)), (Some((false, 1)), Some((true, 0))));
}

/// Covers FILECMD-049, FILECMD-051 and MCPOPTIONS-065: a file that comes into the folder of a project is in the tree at once, and the language services hear
/// of a source file, whoever saves and whether the document had a file before. The project is read again, unless an agent wrote what it is built from.
#[test]
fn save_as_when_the_new_file_is_in_the_folder_of_a_project_should_bring_it_into_the_project() {
    for (case, name, is_source, is_read_again) in [
        ("another file", "made.cs", true, true),
        ("a new document", "made.cs", true, true),
        ("an agent", "made.cs", true, true),
        ("an agent", "Directory.Build.props", false, false),
    ] {
        // Arrange
        let (shell, folder, _path) = shell_with_a_document().expect("the shell can be set up");
        let fake_host = FakeLanguageHost::default();
        expect_other_threads(&shell.context);
        let client = fake_host.client();
        let mut host = fake_host.start_with_workspace(&client).expect("the host starts");
        shell.context.update(|app| LanguageHost::set(app, client.clone()));
        let load = one_project_load(folder.path(), &["a.cs"]);
        shell.context.update(|app| shell.solution.update(app, |service, context| service.open_load(load, context)));
        shell.context.run_until_parked();
        let chosen = folder.path().join(name);

        // Act
        match case {
            "an agent" => {
                run_as_agent(&shell, folder.path(), &[], SAVE_AS, Some(&chosen));
            }
            "a new document" => {
                shell.open_new("New 1.txt");
                shell.run("file.save", &[]);
                answer_dialog(&shell, Some(&chosen));
            }
            _ => {
                shell.run(SAVE_AS, &[]);
                answer_dialog(&shell, Some(&chosen));
            }
        }

        // Assert
        let tree = shell.context.read(|app| shell.solution.read(app).tree()).expect("the solution is open");
        assert!(shell.tabs().0.contains(&chosen), "case: {case}, {name}, {}", shell.status());
        assert!(tree.project_of(&chosen).is_some(), "case: {case}, {name}");
        shell.close_solution();
        host.receive_until(|message| matches!(message, MessageToHost::WorkspaceClosedNotification(_))).expect("closing the solution closes the workspace");
        let messages = host.received().iter();
        let told =
            messages.filter_map(|message| if let MessageToHost::SourceFilesAddedNotification(added) = message { Some(added.paths.clone()) } else { None });
        let [source, project] = [chosen, folder.path().join("Shop.csproj")].map(|path| path.to_string_lossy().into_owned());
        assert_eq!(told.flatten().collect::<Vec<_>>(), if is_source { vec![source] } else { Vec::new() }, "case: {case}, {name}");
        assert_eq!(host.asked_evaluations(), if is_read_again { vec![project] } else { Vec::new() }, "case: {case}, {name}");
    }
}

/// Covers FILECMD-052: an agent saves to a path in its folders, writes over a file only with the permission for that, and never gets the dialog.
#[test]
fn save_as_when_an_agent_runs_it_should_stay_within_what_the_agent_may_do() {
    let cases: [(&str, bool, &[&'static str], bool); 5] = [
        ("new.txt", false, &[], true),
        ("there.txt", true, &[], false),
        ("there.txt", true, &[DELETE_FILES.name], true),
        ("outside", false, &[DELETE_FILES.name], false),
        ("", false, &[DELETE_FILES.name], false),
    ];
    for (name, exists, permitted, is_saved) in cases {
        // Arrange
        let case = format!("{name}, {permitted:?}");
        let (shell, folder, path) = shell_with_a_document().expect("the shell can be set up");
        let elsewhere = tempfile::tempdir().expect("a folder can be made");
        let target = if name == "outside" { elsewhere.path().join("b.txt") } else { folder.path().join(name) };
        if exists {
            fs::write(&target, "theirs").expect("the file can be written");
        }

        // Act
        let outcome = run_as_agent(&shell, folder.path(), permitted, SAVE_AS, (!name.is_empty()).then_some(target.as_path()));

        // Assert
        let expected = if is_saved { target } else { path };
        assert_eq!(shell.tabs().0, [expected], "case: {case}, {outcome:?}");
        assert!(!shell.context.did_prompt_for_new_path(), "case: {case}");
        let is_started = matches!(outcome, CommandOutcome::Started { .. });
        assert_eq!(is_started, is_saved || exists, "case: {case}, {outcome:?}");
        if exists && !is_saved {
            assert!(shell.status().contains(DELETE_FILES.name), "case: {case}, shown: {}", shell.status());
        }
    }
}

/// Covers FILECMD-052 for the document's own file, which is an ordinary save: when MCP is off by the time it begins, nothing is written and the status bar says
/// why. A person's save goes on.
#[test]
fn save_as_when_the_own_file_is_chosen_and_mcp_is_switched_off_should_save_for_a_person_only() {
    for (origin, is_saved) in [(CommandOrigin::Agent(Some(AGENT)), false), (CommandOrigin::User, true)] {
        // Arrange
        let (shell, folder, path) = shell_with_a_document().expect("the shell can be set up");
        let arguments = CommandArguments::default().with("path", path.to_string_lossy());

        // Act
        let outcome = shell.context.update(|app| {
            switch_mcp(app, true);
            AgentFolders::give(app, AGENT, vec![FolderPlace::new(folder.path()).follow()]);
            let given = CommandDispatcher::run_for(app, origin, |origin_app| CommandDispatcher::run(CommandId::new(SAVE_AS), &arguments, origin_app));
            switch_mcp(app, false);
            given
        });
        shell.context.run_until_parked();

        // Assert
        assert!(!matches!(outcome, CommandOutcome::Failed { .. }), "{origin:?}: {outcome:?}");
        assert_eq!(shell.changes_and_saves(&path), Some((!is_saved, usize::from(is_saved))), "{origin:?}, shown: {}", shell.status());
        assert_eq!(shell.status().contains("MCP was switched off"), !is_saved, "{origin:?}, shown: {}", shell.status());
    }
}

/// Covers FILECMD-052: an agent cannot save the user's new document, whichever command it runs, and is told so without a dialog.
#[test]
fn save_when_an_agent_wants_a_document_without_a_file_should_leave_it_unsaved() {
    for command in ["file.save", SAVE_ALL, SAVE_AS] {
        // Arrange
        let shell = FileCommandShell::new().expect("the shell can be set up");
        let folder = tempfile::tempdir().expect("a folder can be made");
        let identifier = shell.open_new("New 1.txt");
        let target = folder.path().join("named.txt");

        // Act
        let outcome = run_as_agent(&shell, folder.path(), &[DELETE_FILES.name], command, (command == SAVE_AS).then_some(target.as_path()));

        // Assert
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{command}: {outcome:?}");
        assert!(!shell.context.did_prompt_for_new_path(), "{command}");
        assert_eq!(shell.changes_and_saves(&identifier), Some((true, 0)), "{command}");
    }
}

/// Covers MCPOPTIONS-061, "since it was opened": once the document was closed, what an agent had put into it does not count for it any more, and a person who
/// opens the file again and saves it as one that the build reads writes nothing of an agent.
#[test]
fn save_as_when_the_text_of_an_agent_was_put_in_before_the_document_was_closed_should_not_count() {
    for is_closed in [false, true] {
        // Arrange
        let shell = FileCommandShell::new().expect("the shell can be set up");
        let folder = tempfile::tempdir().expect("a folder can be made");
        shell.open_solution_in(folder.path()).expect("the solution opens");
        let path = shell.open("agent-text.txt");
        shell.give_text(&path, "<Project />");
        shell.context.update(|app| {
            switch_mcp(app, true);
            Evaluations::clear_for(app, CommandOrigin::User, EvaluationWork::Build).map(drop).expect("a person may always");
            CommandDispatcher::run_for(app, CommandOrigin::Agent(None), |agent_app| {
                report_insertion(agent_app, &path, TextPosition::new(LineIndex::new(0), ByteOffset::new(0)), "text");
            });
        });
        if is_closed {
            shell.run(CLOSE, &[]);
            shell.open("agent-text.txt");
            shell.give_text(&path, "<Project />");
        }
        let target = folder.path().join("Directory.Build.props");

        // Act
        let outcome = shell.run(SAVE_AS, &[("path", &target.to_string_lossy())]);

        // Assert
        assert_eq!(shell.tabs().1, Some(target), "closed: {is_closed}, {outcome:?}");
        let is_waiting = shell.context.update(|app| Evaluations::clear_for_rustide(app, EvaluationWork::Load).is_err());
        assert_eq!(is_waiting, !is_closed, "closed: {is_closed}");
    }
}

/// Covers MCPOPTIONS-061 and MCPOPTIONS-067 with FILECMD-049: Save As can make a file that the build reads because of its name, so an agent's is noted on the
/// disk before it is written. When it cannot be noted, there is no such file. A person's needs no note.
#[test]
fn save_as_when_it_cannot_be_noted_should_make_no_file_of_the_build_for_an_agent() {
    for (is_agent, name, is_made) in [(true, "Directory.Build.props", false), (true, "notes.txt", true), (false, "Directory.Build.props", true)] {
        // Arrange
        let (shell, folder, _) = shell_with_a_document().expect("the shell can be set up");
        shell.start_with_solution_in(folder.path()).expect("the solution can be opened");
        let blocked = folder.path().join("Computer");
        fs::write(&blocked, "a file where the folder should be").expect("the file can be written");
        shell.context.update(|app| SolutionState::start(app, Some(blocked.join("Rustide"))));
        let chosen = folder.path().join(name);

        // Act
        if is_agent {
            run_as_agent(&shell, folder.path(), &[], SAVE_AS, Some(&chosen));
        } else {
            shell.run(SAVE_AS, &[]);
            answer_dialog(&shell, Some(&chosen));
        }

        // Assert
        let (documents, status) = (shell.tabs().0, shell.status());
        assert_eq!(documents.contains(&chosen), is_made, "agent: {is_agent}, {name}: {documents:?}, {status}");
        assert_eq!((status.contains("could not note"), status == SAVED), (!is_made, is_made), "agent: {is_agent}, {name}: {status}");
    }
}

/// Covers FILECMD-053: a person's Save As, or Save, fails after a look at the disk. The status bar names the file to the person, and to an agent only when it
/// is in the agent's folders.
#[test]
fn save_when_it_fails_for_a_person_outside_the_folders_of_an_agent_should_not_name_the_file_to_the_agent() {
    for (is_outside, is_save_as) in [(true, true), (true, false), (false, true), (false, false)] {
        // Arrange
        let (shell, folder, path) = shell_with_a_document().expect("the shell can be set up");
        let given = tempfile::tempdir().expect("a temporary folder can be created");
        let of_the_agent = if is_outside { given.path() } else { folder.path() };
        let taken = folder.path().join("Zanzibar.txt");
        fs::write(&taken, "theirs").expect("the folder is writable");
        shell.context.update(|app| {
            switch_mcp(app, true);
            AgentFolders::give(app, AGENT, vec![FolderPlace::new(of_the_agent).follow()]);
        });
        shell.fail_saving(&path, "Quagga holds it");

        // Act
        if is_save_as {
            shell.run(SAVE_AS, &[("path", &taken.to_string_lossy())]);
        } else {
            shell.run("file.save", &[]);
        }
        shell.settle();

        // Assert
        let case = format!("outside: {is_outside}, Save As: {is_save_as}");
        let name = if is_save_as { "Zanzibar" } else { "a.txt" };
        let status = shell.status();
        let read = |app: &mut App| StateRegistry::read(app, "shell.status-bar").unwrap_or_default().to_string();
        let told = shell.context.update(|app| CommandDispatcher::run_for(app, CommandOrigin::Agent(Some(AGENT)), read));
        assert!(status.contains(name), "{case}: the person reads which file: {status}");
        assert_eq!(told.contains(name), !is_outside, "{case}: {told}");
        assert_eq!(told.contains("The file could not be saved."), is_outside, "{case}: {told}");
    }
}

/// Covers FILECMD-053 with FILECMD-030 and QUESTION-023: a person saves two documents with Save All, or on the way to closing the solution or its document, and
/// one of them fails. An agent reads which one when it may use that file, whatever other files were saved, and else a text that names none.
#[test]
fn save_all_or_closing_when_one_file_fails_for_a_person_should_name_it_only_to_an_agent_that_may_use_it() {
    for (is_closing, does_outside_fail) in [(false, true), (false, false), (true, true), (true, false)] {
        // Arrange
        let (shell, folder, inside) = shell_with_a_document().expect("the shell can be set up");
        let other_folder = tempfile::tempdir().expect("a temporary folder can be created");
        let outside = other_folder.path().join("Zanzibar.txt");
        fs::write(&outside, "old").expect("the folder is writable");
        shell.run("file.open-file", &[("path", &outside.to_string_lossy())]);
        shell.change(&outside);
        shell.context.update(|app| {
            switch_mcp(app, true);
            AgentFolders::give(app, AGENT, vec![FolderPlace::new(folder.path()).follow()]);
        });
        let failing = if does_outside_fail { &outside } else { &inside };
        shell.fail_saving(failing, "Quagga holds it");

        // Act
        if is_closing {
            shell.run("window.close-document", &[("path", &failing.to_string_lossy())]);
            answer_question(&shell, "save");
        } else {
            shell.run(SAVE_ALL, &[]);
        }
        shell.settle();

        // Assert
        let case = format!("closing: {is_closing}, outside fails: {does_outside_fail}");
        let read = |app: &mut App| StateRegistry::read(app, "shell.status-bar").unwrap_or_default().to_string();
        let told = shell.context.update(|app| CommandDispatcher::run_for(app, CommandOrigin::Agent(Some(AGENT)), read));
        assert!(shell.status().contains("Quagga"), "{case}: the person reads why: {}", shell.status());
        assert_eq!(told.contains("Quagga"), !does_outside_fail, "{case}: {told}");
        assert_eq!(told.contains("The file could not be saved."), does_outside_fail, "{case}: {told}");
        assert!(!told.contains("Zanzibar"), "{case}: {told}");
    }
}
