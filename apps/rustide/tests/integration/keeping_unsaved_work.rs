//! Integration tests for the copies of unsaved changes that the real program keeps while it runs (specs/shell/recovering-unsaved-work.md, RECOVER-001 to
//! RECOVER-015).

use std::{
    error::Error,
    fs,
    path::{Path, PathBuf},
};

use rustide_automation::{AutomationRequest, AutomationResponse, RunOutcome, answer_request};
use rustide_commands::{AgentConnectionId, CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_user_interface::{AgentFolders, CommandDispatcher, FolderPlace, KEEP_UNSAVED_WORK, SettingsRegistry, exit_rustide, exit_rustide_unasked};
use rustide_workspace::{RecoveryStore, fixtures::SolutionOnDisk};
use serde_json::Value;

use crate::{
    crash_shell::{CrashShell, after_a_crash},
    recovering_unsaved_work::{leave, settle},
};

/// Returns the names and texts that a crash would leave.
///
/// # Panics
///
/// Panics when the copies cannot be read, which makes the test fail.
#[expect(clippy::expect_used, reason = "copies that cannot be read must fail the test")]
fn kept(files: &SolutionOnDisk) -> Vec<(String, String)> {
    after_a_crash(files).expect("the copies can be read").into_iter().map(|(document, text)| (document.name, text)).collect()
}

/// Returns `pairs` as [`kept`] returns them.
fn expected(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs.iter().map(|(name, text)| ((*name).to_owned(), (*text).to_owned())).collect()
}

/// Covers RECOVER-001, RECOVER-002 and RECOVER-005: what is unsaved is copied soon after typing stops, with where it belongs, and what is saved is not.
#[test]
fn keeping_when_typing_stops_should_copy_the_unsaved_documents() {
    // Arrange
    let files = SolutionOnDisk::new();
    let [changed, other, saved] = ["b.txt", "a.txt", "c.txt"].map(|name| files.write(name, "a line\n"));
    let shell = CrashShell::start(&files).expect("the desktop starts");
    shell.run("file.open-file", &[("path", &saved.to_string_lossy())]);

    // Act
    shell.open_and_type(&changed, "mine ");
    shell.open_and_type(&other, "too ");
    shell.pass(1);
    let too_early = kept(&files);
    shell.pass(3);

    // Assert
    assert_eq!(too_early, Vec::new());
    assert_eq!(kept(&files), expected(&[("a.txt", "too a line\n"), ("b.txt", "mine a line\n")]));
    let documents = after_a_crash(&files).expect("the copies can be read");
    let paths: Vec<_> = documents.iter().map(|(document, _)| document.path.clone()).collect();
    assert_eq!(paths, [Some(other), Some(changed.clone())]);
    assert!(documents.iter().all(|(document, _)| document.base.is_some() && document.line_ending.is_some() && document.solution.is_none()));
    assert_eq!(fs::read_to_string(changed).ok().as_deref(), Some("a line\n"), "the file itself stays as it is");
}

/// Starts the desktop app, compares a file with another one and types in the text at its right, which has no tab then. Returns the app and the file.
///
/// # Errors
///
/// Returns why the app could not be started.
fn typing_in_a_comparison(files: &SolutionOnDisk) -> Result<(CrashShell, PathBuf), Box<dyn Error>> {
    let [left, right] = [("left.txt", "one old\n"), ("right.txt", "one new\n")].map(|(name, text)| files.write(name, text));
    let shell = CrashShell::start(files)?;
    shell.run("comparison.compare-files", &[("leftPath", &left.to_string_lossy()), ("rightPath", &right.to_string_lossy())]);
    shell.pass(1);
    shell.run("editor.insert-text", &[("text", "mine ")]);
    Ok((shell, right))
}

/// Covers COMPARE-107 with RECOVER-001: the unsaved text of a document that only a comparison shows is copied, with the file that it belongs to.
#[test]
fn keeping_when_only_a_comparison_shows_the_document_should_copy_it() {
    // Arrange
    let files = SolutionOnDisk::new();
    let (shell, right) = typing_in_a_comparison(&files).expect("the desktop starts");

    // Act
    shell.pass(4);

    // Assert
    let documents = shell.state("shell.documents");
    assert_eq!(kept(&files), expected(&[("right.txt", "mine one new\n")]), "{documents}");
    let copied = after_a_crash(&files).expect("the copies can be read");
    assert_eq!(copied.first().and_then(|(document, _)| document.path.clone()), Some(right));
    assert_eq!(documents.pointer("/withoutTab").and_then(Value::as_array).map(Vec::len), Some(1), "{documents}");
}

/// Covers COMPARE-107 with RECOVER-042: after a crash with only a comparison open, the document comes back in a tab of its own with the unsaved text. A
/// comparison that opens then shows the same document, and closing it asks nothing, because the tab still has the text.
#[test]
fn recover_when_only_a_comparison_showed_the_document_should_open_it_in_a_tab_of_its_own() {
    // Arrange
    let files = SolutionOnDisk::new();
    let (crashed, right) = typing_in_a_comparison(&files).expect("the desktop starts");
    crashed.pass(4);
    let left_behind = after_a_crash(&files).expect("the copies can be read");
    let next = SolutionOnDisk::new();
    leave(&next, &left_behind.iter().map(|(document, text)| (document.clone(), text.as_str())).collect::<Vec<_>>());
    let shell = CrashShell::start(&next).expect("the desktop starts");

    // Act
    shell.run("recovery.recover", &[]);
    settle(&shell);
    let recovered = shell.state("shell.documents");
    let left = right.with_file_name("left.txt");
    shell.run("comparison.compare-files", &[("leftPath", &left.to_string_lossy()), ("rightPath", &right.to_string_lossy())]);
    shell.pass(1);
    let compared = shell.state("comparison.active").to_string();
    let closed = shell.run("window.close-document", &[]);

    // Assert
    let tab = |state: &Value, name: &str| state.pointer(name).cloned().unwrap_or_default();
    assert_eq!(tab(&recovered, "/documents/0/path"), right.to_string_lossy().as_ref(), "{recovered}");
    assert_eq!((tab(&recovered, "/documents/0/state/text"), tab(&recovered, "/documents/0/isDirty")), ("mine one new\n".into(), true.into()), "{recovered}");
    assert_eq!(tab(&recovered, "/withoutTab").as_array().map(Vec::len), Some(0), "{recovered}");
    assert!(compared.contains("mine one new"), "{compared}");
    let left_open = shell.state("shell.documents");
    assert_eq!((closed, tab(&left_open, "/documents/0/state/text")), (CommandOutcome::Completed, "mine one new\n".into()), "{left_open}");
    assert_eq!(fs::read_to_string(&right).ok().as_deref(), Some("one new\n"));
}

/// Covers COMPARE-107 with RECENTSLN-009: closing the solution, and opening another one, asks about a document that only a comparison shows. Cancel keeps its
/// text, Don't Save gives it up, and Save writes it.
#[test]
fn close_solution_when_only_a_comparison_shows_an_unsaved_document_should_ask_about_it() {
    for way in ["file.close-solution", "file.open-project-solution"] {
        for (answer, stays, text) in [("cancel", true, "one new\n"), ("dont-save", false, "one new\n"), ("save", false, "mine one new\n")] {
            // Arrange
            let files = SolutionOnDisk::new();
            let (shell, right) = typing_in_a_comparison(&files).expect("the desktop starts");
            let load = files.load();
            shell.context.update(|app| shell.workbench.solution.update(app, |service, context| service.open_load(load, context)));
            shell.pass(1);
            let other = files.write("Other/Other.sln", "Microsoft Visual Studio Solution File, Format Version 12.00\n");

            // Act
            let arguments = if way == "file.open-project-solution" { vec![("path", other.to_string_lossy().into_owned())] } else { Vec::new() };
            let borrowed: Vec<(&'static str, &str)> = arguments.iter().map(|(name, value)| (*name, value.as_str())).collect();
            shell.run(way, &borrowed);
            let question = shell.state("shell.question");
            let number = question.get("id").map_or_default(Value::to_string);
            shell.run("window.answer-question", &[("question", &number), ("answer", answer)]);

            // Assert
            let has_unsaved = shell.state("shell.documents").to_string().contains("\"isDirty\":true");
            assert_eq!(question.get("kind").and_then(Value::as_str), Some("documents.save-changes-before-closing-solution"), "{way}, {answer}");
            assert!(question.to_string().contains("right.txt"), "{way}, {answer}: {question}");
            assert_eq!((has_unsaved, fs::read_to_string(&right).ok().as_deref()), (stays, Some(text)), "{way}, {answer}");
        }
    }
}

/// Covers RECOVER-002 and RECOVER-004: after a copy the next one waits for half a minute, and then it has the newest text.
#[test]
fn keeping_when_typing_goes_on_should_copy_the_newest_text_later() {
    // Arrange
    let files = SolutionOnDisk::new();
    let path = files.write("a.txt", "end\n");
    let shell = CrashShell::start(&files).expect("the desktop starts");
    shell.open_and_type(&path, "1 ");
    shell.pass(4);

    // Act
    shell.run("editor.insert-text", &[("text", "2 ")]);
    shell.pass(10);
    let soon = kept(&files);
    shell.run("editor.insert-text", &[("text", "3 ")]);
    shell.pass(25);

    // Assert
    assert_eq!(soon, expected(&[("a.txt", "1 end\n")]));
    assert_eq!(kept(&files), expected(&[("a.txt", "1 2 3 end\n")]));
}

/// Covers RECOVER-006: a copy goes when its document is saved, when its changes are given up, and when Undo leads back to the saved text.
#[test]
fn keeping_when_nothing_is_unsaved_any_more_should_remove_the_copy() {
    for case in ["save", "undo", "close"] {
        // Arrange
        let files = SolutionOnDisk::new();
        let path = files.write("a.txt", "a line\n");
        let shell = CrashShell::start(&files).expect("the desktop starts");
        shell.open_and_type(&path, "mine ");
        shell.pass(4);
        let before = kept(&files).len();

        // Act
        match case {
            "save" => drop(shell.run("file.save", &[])),
            "undo" => drop(shell.run("edit.undo", &[])),
            _ => {
                shell.run("window.close-document", &[]);
                let question = shell.state("shell.question").get("id").map_or_default(Value::to_string);
                shell.run("window.answer-question", &[("question", &question), ("answer", "dont-save")]);
            }
        }
        shell.pass(1);

        // Assert
        assert_eq!((before, kept(&files)), (1, Vec::new()), "case: {case}");
    }
}

/// Covers RECOVER-006: a copy that another program holds while its document is saved goes once it is free again, so that a later crash does not bring an old
/// text back. Only Windows lets a program keep a file from being removed like that.
#[cfg(windows)]
#[test]
fn keeping_when_another_program_holds_the_copy_of_a_saved_document_should_remove_it_later() {
    use std::os::windows::fs::OpenOptionsExt as _;

    // Arrange
    let files = SolutionOnDisk::new();
    let path = files.write("a.txt", "a line\n");
    let shell = CrashShell::start(&files).expect("the desktop starts");
    shell.open_and_type(&path, "mine ");
    shell.pass(4);
    let folder = RecoveryStore::new(&files.key_folder()).folder().to_path_buf();
    let own = fs::read_dir(folder).expect("there is a copy").filter_map(Result::ok).map(|entry| entry.path()).next().expect("there is a folder");
    let is_copy = |file: &PathBuf| file.extension().is_some_and(|extension| extension == "copy");
    let copy = fs::read_dir(own).expect("the folder can be read").filter_map(Result::ok).map(|entry| entry.path()).find(is_copy).expect("the copy is there");
    let share_reading_and_writing = 3;
    let holder = fs::File::options().read(true).share_mode(share_reading_and_writing).open(&copy).expect("the copy can be opened");
    // The copy has an older text than the file gets, so the next start could not tell that it is of no use.
    shell.run("editor.insert-text", &[("text", "more ")]);

    // Act
    shell.run("file.save", &[]);
    shell.pass(1);
    let while_held = copy.exists();
    drop(holder);
    shell.pass(120);

    // Assert
    assert_eq!(fs::read_to_string(&path).ok().as_deref(), Some("mine more a line\n"), "the document is saved");
    assert!(while_held, "nobody can remove the copy while it is held");
    assert_eq!(kept(&files), Vec::new(), "a crash would offer the text of a saved document");
}

/// Covers RECOVER-006 and EXITING-014: a normal end leaves nothing, whatever was unsaved. The end of the session, before which nobody was asked, leaves the
/// newest texts.
#[test]
fn keeping_when_rustide_ends_should_leave_copies_only_when_the_system_ends_it() {
    for is_ended_by_system in [false, true] {
        // Arrange
        let files = SolutionOnDisk::new();
        let path = files.write("a.txt", "end\n");
        let shell = CrashShell::start(&files).expect("the desktop starts");
        shell.open_and_type(&path, "1 ");
        shell.pass(4);
        shell.run("editor.insert-text", &[("text", "2 ")]);

        // Act
        if is_ended_by_system {
            shell.context.quit();
        } else {
            shell.context.update(exit_rustide);
            shell.context.run_until_parked();
        }

        // Assert
        let left = if is_ended_by_system { expected(&[("a.txt", "1 2 end\n")]) } else { Vec::new() };
        assert_eq!(kept(&files), left, "ended by the system: {is_ended_by_system}");
    }
}

/// Covers RECOVER-060: switching it off removes the copies at once and keeps no more, and switching it on copies what is unsaved then.
#[test]
fn keeping_when_the_setting_is_switched_should_follow_it() {
    // Arrange
    let files = SolutionOnDisk::new();
    let path = files.write("a.txt", "a line\n");
    let shell = CrashShell::start(&files).expect("the desktop starts");
    shell.open_and_type(&path, "mine ");
    shell.pass(4);
    let before = kept(&files).len();
    let switch = |is_on| {
        shell.context.update(|app| SettingsRegistry::set(app, &KEEP_UNSAVED_WORK, is_on));
        shell.context.run_until_parked();
    };

    // Act
    switch(false);
    let at_once = kept(&files);
    shell.run("editor.insert-text", &[("text", "more ")]);
    shell.pass(40);
    let later = kept(&files);
    switch(true);
    shell.pass(4);

    // Assert
    assert_eq!((before, at_once, later), (1, Vec::new(), Vec::new()));
    assert_eq!(kept(&files), expected(&[("a.txt", "mine more a line\n")]));
}

/// Covers RECOVER-015: what cannot be copied is said in the status bar with the name of the document.
#[test]
fn keeping_when_the_copy_cannot_be_written_should_say_so_in_the_status_bar() {
    // Arrange
    let files = SolutionOnDisk::new();
    let path = files.write("a.txt", "a line\n");
    let folder = RecoveryStore::new(&files.key_folder()).folder().to_path_buf();
    fs::create_dir_all(files.key_folder()).expect("the folder can be made");
    fs::write(&folder, "a file has the name of the folder").expect("the file can be written");
    let shell = CrashShell::start(&files).expect("the desktop starts");

    // Act
    shell.open_and_type(&path, "mine ");
    shell.pass(4);

    // Assert
    let shown = shell.state("shell.status-bar").to_string();
    assert!(shown.contains("Unsaved changes in a.txt cannot be kept for a crash: "), "shown: {shown}");
}

/// Covers RECOVER-011: an agent cannot open a copy. One that was given the folder around is told that the copies are closed, and one that was not is told of
/// them what it is told of every place outside its folders (MCPOPTIONS-062).
#[test]
fn answer_request_when_an_agent_names_a_copy_should_refuse_to_open_it() {
    // Arrange
    let files = SolutionOnDisk::new();
    let path = files.write("a.txt", "a line\n");
    let shell = CrashShell::start(&files).expect("the desktop starts");
    shell.open_and_type(&path, "secret ");
    shell.pass(4);
    let folder = RecoveryStore::new(&files.key_folder()).folder().to_path_buf();
    let held = fs::read_dir(folder).expect("there is a copy").filter_map(Result::ok).map(|entry| entry.path()).next().expect("there is a folder");
    let copies: Vec<_> = fs::read_dir(held).expect("the folder can be read").filter_map(Result::ok).map(|entry| entry.path()).collect();

    let connection = AgentConnectionId::new(1);
    shell.context.update(|app| AgentFolders::give(app, connection, vec![FolderPlace::new(files.key_folder())]));
    let given = CommandOrigin::Agent(Some(connection));
    let open = CommandId::new("file.open-file");
    let by_path = |copy: &Path| CommandArguments::default().with("path", copy.to_string_lossy());

    for copy in &copies {
        // Act
        let arguments = [("path".to_owned(), copy.to_string_lossy().into_owned())].into_iter().collect();
        let request = AutomationRequest::RunCommand { command: "file.open-file".to_owned(), arguments };
        let response = shell.context.update(|app| answer_request(request, app));
        let with_the_folder =
            shell.context.update(|app| CommandDispatcher::run_for(app, given, |agent_app| CommandDispatcher::run(open, &by_path(copy), agent_app)));
        shell.context.run_until_parked();

        // Assert
        let closed = "This did not run. AI agents cannot change Rustide's own settings files.";
        let outside = "This did not run. The file is outside the folders AI agents may use.";
        let is_refused = matches!(&response, AutomationResponse::CommandRun { outcome: RunOutcome::Failed { message } } if message.contains(outside));
        assert!(is_refused, "copy: {copy:?}, response: {response:?}");
        assert!(matches!(&with_the_folder, CommandOutcome::Failed { message } if message.contains(closed)), "copy: {copy:?}: {with_the_folder:?}");
    }
    assert!(copies.len() > 1, "the copy and the locked file are there: {copies:?}");
}

/// Covers RECOVER-006 and EXITING-021: when nobody could be asked, the newest texts of what is unsaved stay, and nothing when all is saved.
#[test]
fn exit_rustide_unasked_when_something_is_unsaved_should_leave_the_newest_texts() {
    for is_saved in [false, true] {
        // Arrange
        let files = SolutionOnDisk::new();
        let path = files.write("a.txt", "end\n");
        let shell = CrashShell::start(&files).expect("the desktop starts");
        shell.open_and_type(&path, "1 ");
        shell.pass(4);
        shell.run("editor.insert-text", &[("text", "2 ")]);
        if is_saved {
            shell.run("file.save", &[]);
        }

        // Act
        shell.context.update(exit_rustide_unasked);
        shell.context.run_until_parked();

        // Assert
        let left = if is_saved { Vec::new() } else { expected(&[("a.txt", "1 2 end\n")]) };
        assert_eq!(kept(&files), left, "saved: {is_saved}");
    }
}
