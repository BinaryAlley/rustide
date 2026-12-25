//! Integration tests for offering unsaved work after a crash and opening it again (specs/shell/recovering-unsaved-work.md, RECOVER-022, RECOVER-040 to
//! RECOVER-047, RECOVER-061 and RECOVER-062).

use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use gpui::VisualTestContext;
use rustide_automation::{AutomationRequest, AutomationResponse, RunOutcome, answer_request};
use rustide_commands::{AgentConnectionId, CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_text::{LineEnding, TextEncoding};
use rustide_user_interface::{
    AgentFolders, CommandDispatcher, ExitProgress, FolderPlace, KEEP_UNSAVED_WORK, SettingsRegistry, StateRegistry, StatusMessage, exit_progress, exit_rustide,
    silence_drive,
};
use rustide_workspace::{CopiedDocument, FileFingerprint, RecoveryStore, fixtures::SolutionOnDisk};
use serde_json::{Value, json};

use crate::crash_shell::{CrashShell, after_a_crash};

/// When the oldest copy of [`leave`] was written, in seconds after 1970 began.
const WRITTEN_AT: u64 = 1_700_000_000;

/// The state with the copies.
pub(crate) const STATE: &str = "files.unsaved-work";

/// Returns a document at `path` whose changes were made to a file that held `base`.
pub(crate) fn changed_file(path: &Path, base: &str) -> CopiedDocument {
    CopiedDocument {
        path: Some(path.to_path_buf()),
        name: path.file_name().unwrap_or_default().to_string_lossy().into_owned(),
        encoding: TextEncoding::Utf8,
        line_ending: Some(LineEnding::LineFeed),
        base: Some(FileFingerprint::of(base.as_bytes())),
        solution: None,
    }
}

/// Returns a document called `name` that was never saved.
pub(crate) fn new_document(name: &str) -> CopiedDocument {
    CopiedDocument { path: None, name: name.to_owned(), encoding: TextEncoding::Utf8, line_ending: Some(LineEnding::LineFeed), base: None, solution: None }
}

/// Lets a Rustide write a copy of each of `documents` with its text, each a minute after the one before it, and returns what runs until it is dropped, which is
/// the crash.
///
/// # Panics
///
/// Panics when a copy cannot be written, which makes the test fail.
#[expect(clippy::expect_used, reason = "copies that cannot be written must fail the test")]
fn run_with_copies(files: &SolutionOnDisk, documents: &[(CopiedDocument, &str)]) -> RecoveryStore {
    let mut store = RecoveryStore::new(&files.key_folder());
    for ((document, text), minutes) in documents.iter().zip(0_u64..) {
        let id = store.open_copy();
        let written_at = SystemTime::UNIX_EPOCH + Duration::from_secs(WRITTEN_AT) + Duration::from_mins(minutes);
        store.write(id, document, text, written_at).expect("the copy is written");
    }
    store
}

/// Leaves a copy of each of `documents` behind, as a crash does.
pub(crate) fn leave(files: &SolutionOnDisk, documents: &[(CopiedDocument, &str)]) {
    drop(run_with_copies(files, documents));
}

/// Returns the names of the copies that `shell` shows, each with whether it is ticked and its remark.
fn offered(shell: &CrashShell) -> Vec<(String, bool, String)> {
    let state = shell.state(STATE);
    let copies = state.get("copies").and_then(Value::as_array).cloned().unwrap_or_default();
    let text = |copy: &Value, name: &str| copy.get(name).and_then(Value::as_str).unwrap_or_default().to_owned();
    copies.iter().map(|copy| (text(copy, "name"), copy.get("isTicked") == Some(&json!(true)), text(copy, "remark"))).collect()
}

/// Returns whether the dialog of `shell` is open.
fn is_offering(shell: &CrashShell) -> bool {
    shell.state(STATE).get("isOpen") == Some(&json!(true))
}

/// Returns the name, the text and whether there are unsaved changes of each open document of `shell`.
fn documents(shell: &CrashShell) -> Vec<(String, String, bool)> {
    let state = shell.state("shell.documents");
    let all = state.get("documents").and_then(Value::as_array).cloned().unwrap_or_default();
    let text = |document: &Value, name: &str| document.pointer(name).and_then(Value::as_str).unwrap_or_default().to_owned();
    let name = |path: String| PathBuf::from(path).file_name().unwrap_or_default().to_string_lossy().into_owned();
    all.iter().map(|document| (name(text(document, "/path")), text(document, "/state/text"), document.get("isDirty") == Some(&json!(true)))).collect()
}

/// Lets the real files be read and the copies be written.
pub(crate) fn settle(shell: &CrashShell) {
    shell.pass(5);
}

/// Covers RECOVER-040, RECOVER-041 and RECOVER-045: the next start offers all copies with their remarks, the newest first, with a dialog over the main window.
#[test]
fn start_desktop_when_copies_were_left_behind_should_offer_them() {
    // Arrange
    let files = SolutionOnDisk::new();
    let [same, changed] = ["same.txt", "changed.txt"].map(|name| files.write(name, "a line\n"));
    let gone = files.write("Shop/gone.txt", "a line\n");
    fs::remove_file(&gone).expect("the file can be deleted");
    let with_solution = CopiedDocument { solution: Some(files.solution_path()), ..changed_file(&same, "a line\n") };
    leave(
        &files,
        &[
            (with_solution, "older\n"),
            (changed_file(&changed, "another line\n"), "mine\n"),
            (changed_file(&gone, "a line\n"), "mine\n"),
            (new_document("New 1"), "mine\n"),
            (changed_file(&same, "a line\n"), "newer\n"),
        ],
    );

    // Act
    let shell = CrashShell::start(&files).expect("the desktop starts");

    // Assert
    let expected = [
        ("same.txt", true, ""),
        ("New 1", true, ""),
        ("gone.txt", true, "no longer on disk"),
        ("changed.txt", true, "changed on disk since"),
        ("same.txt", false, ""),
    ];
    assert_eq!(offered(&shell), expected.map(|(name, is_ticked, remark)| (name.to_owned(), is_ticked, remark.to_owned())));
    assert!(is_offering(&shell));
    assert_eq!(shell.state(STATE).pointer("/solution/isTicked"), Some(&json!(true)));
    assert_eq!(shell.context.windows().len(), 2, "the dialog has a window of its own");
    assert_eq!(documents(&shell), Vec::new(), "nothing is opened before the user says so");
}

/// Covers RECOVER-041: ticking another copy of a file takes the tick of the first one away.
#[test]
fn toggle_copy_when_another_copy_of_the_file_is_ticked_should_take_its_tick_away() {
    // Arrange
    let files = SolutionOnDisk::new();
    let path = files.write("a.txt", "a line\n");
    leave(&files, &[(changed_file(&path, "a line\n"), "older\n"), (changed_file(&path, "a line\n"), "newer\n")]);
    let shell = CrashShell::start(&files).expect("the desktop starts");
    let ticks = || offered(&shell).into_iter().map(|(_, is_ticked, _)| is_ticked).collect::<Vec<_>>();
    let before = ticks();

    // Act
    shell.run("recovery.toggle-copy", &[("row", "2")]);

    // Assert
    assert_eq!((before, ticks()), (vec![true, false], vec![false, true]));
    assert!(matches!(shell.run("recovery.toggle-copy", &[("row", "3")]), CommandOutcome::Failed { .. }));
}

/// Covers RECOVER-040: without copies nothing is asked, and the menu has no entry for it (RECOVER-047).
#[test]
fn start_desktop_when_nothing_was_left_behind_should_ask_nothing() {
    // Arrange
    let files = SolutionOnDisk::new();

    // Act
    let shell = CrashShell::start(&files).expect("the desktop starts");

    // Assert
    assert_eq!((is_offering(&shell), shell.context.windows().len()), (false, 1));
    assert!(!shell.context.read(|app| CommandDispatcher::is_visible(app, CommandId::new("file.recover-unsaved-work"))));
}

/// Covers RECOVER-042 for a file that is as it was: the document has the text of the copy as an unsaved change that Undo takes back, it is written with the
/// copy's encoding, and the old copy makes way for one of this Rustide.
#[test]
fn recover_when_the_file_is_as_it_was_should_open_the_text_as_an_unsaved_change() {
    // Arrange
    let files = SolutionOnDisk::new();
    let path = files.write("a.txt", "one\ntwo\n");
    let document = CopiedDocument { encoding: TextEncoding::Utf8WithByteOrderMark, ..changed_file(&path, "one\ntwo\n") };
    leave(&files, &[(document, "one\nmine\ntwo\n")]);
    let shell = CrashShell::start(&files).expect("the desktop starts");
    let encoding = || shell.state("shell.documents").pointer("/documents/0/state/encoding").cloned().unwrap_or_default();

    // Act
    shell.run("recovery.recover", &[]);
    settle(&shell);

    // Assert
    let recovered = (documents(&shell), encoding());
    assert_eq!(recovered, (vec![("a.txt".to_owned(), "one\nmine\ntwo\n".to_owned(), true)], json!("UTF-8 with BOM")));
    assert_eq!(fs::read_to_string(&path).ok().as_deref(), Some("one\ntwo\n"), "nothing on the disk is changed");
    let kept = after_a_crash(&files).expect("the copies can be read");
    assert_eq!(kept.iter().map(|(_, text)| text.as_str()).collect::<Vec<_>>(), ["one\nmine\ntwo\n"]);
    assert_eq!((is_offering(&shell), offered(&shell)), (false, Vec::new()));
    shell.run("edit.undo", &[]);
    assert_eq!((documents(&shell), encoding()), (vec![("a.txt".to_owned(), "one\ntwo\n".to_owned(), false)], json!("UTF-8")));
    shell.run("edit.redo", &[]);
    shell.run("file.save", &[]);
    settle(&shell);
    assert_eq!(fs::read(&path).ok(), Some(b"\xEF\xBB\xBFone\nmine\ntwo\n".to_vec()), "saving asks nothing");
}

/// Covers RECOVER-042 and OUTSIDE-040: when another program has changed the file since, saving asks and writes nothing.
#[test]
fn recover_when_the_file_has_changed_should_ask_before_it_is_saved() {
    // Arrange
    let files = SolutionOnDisk::new();
    let path = files.write("a.txt", "theirs\n");
    leave(&files, &[(changed_file(&path, "a line\n"), "mine\n")]);
    let shell = CrashShell::start(&files).expect("the desktop starts");

    // Act
    shell.run("recovery.recover", &[]);
    settle(&shell);
    let state = shell.state("shell.documents").pointer("/documents/0/diskState").cloned();
    shell.run("file.save", &[]);
    settle(&shell);

    // Assert
    assert_eq!(documents(&shell), [("a.txt".to_owned(), "mine\n".to_owned(), true)]);
    assert_eq!(state, Some(json!("differs")));
    let question = shell.state("shell.question");
    assert!(question.to_string().contains("documents.save-over-changes"), "question: {question}");
    assert_eq!(fs::read_to_string(&path).ok().as_deref(), Some("theirs\n"));
}

/// Covers RECOVER-042 and OUTSIDE-030: a file that is gone comes back when the document is saved, and not before.
#[test]
fn recover_when_the_file_is_gone_should_open_it_and_write_it_again_only_when_it_is_saved() {
    // Arrange
    let files = SolutionOnDisk::new();
    let path = files.write("a.txt", "a line\n");
    fs::remove_file(&path).expect("the file can be deleted");
    leave(&files, &[(changed_file(&path, "a line\n"), "mine\n")]);
    let shell = CrashShell::start(&files).expect("the desktop starts");

    // Act
    shell.run("recovery.recover", &[]);
    settle(&shell);
    let is_there = path.exists();
    let recovered = documents(&shell);
    shell.run("file.save", &[]);
    settle(&shell);

    // Assert
    assert_eq!((is_there, recovered), (false, vec![("a.txt".to_owned(), "mine\n".to_owned(), true)]));
    assert_eq!(fs::read_to_string(&path).ok().as_deref(), Some("mine\n"));
}

/// Covers RECOVER-042 for documents that were never saved: each comes back under its name, and saving asks for a file (FILECMD-051), without which it
/// is copied again. Two with the same name are two documents, and an empty one comes back too.
#[test]
fn recover_when_the_documents_were_never_saved_should_open_new_ones() {
    // Arrange
    let files = SolutionOnDisk::new();
    leave(&files, &[(new_document("New 1.txt"), "first\n"), (new_document("New 1.txt"), "second\n"), (new_document("a/b:c"), "")]);
    let shell = CrashShell::start(&files).expect("the desktop starts");
    let named = files.key_folder().join("named.txt");

    // Act
    shell.run("recovery.recover", &[]);
    settle(&shell);
    let opened = documents(&shell);
    shell.run("file.save-all", &[]);
    for chosen in [Some(named.clone()), None, None] {
        shell.context.simulate_new_path_selection(|_| chosen);
        settle(&shell);
    }

    // Assert
    let mut texts: Vec<(String, bool)> = opened.into_iter().map(|(_, text, is_dirty)| (text, is_dirty)).collect();
    texts.sort();
    assert_eq!(texts, [(String::new(), true), ("first\n".to_owned(), true), ("second\n".to_owned(), true)]);
    let after = documents(&shell);
    let saved: Vec<_> = after.iter().filter(|(_, _, is_dirty)| !is_dirty).cloned().collect();
    let written = fs::read_to_string(&named).expect("the chosen file is written");
    assert_eq!((after.len(), saved), (3, vec![("named.txt".to_owned(), written, false)]));
    let shown = shell.state("shell.status-bar").to_string();
    assert!(!shown.contains("recovery"), "the identifier means nothing to the user: {shown}");
    let kept = after_a_crash(&files).expect("the copies can be read");
    assert_eq!((kept.len(), kept.iter().all(|(document, _)| document.path.is_none())), (2, true), "those that stay unsaved keep their copies: {kept:?}");
}

/// Covers RECOVER-043 and RECOVER-047: what the user does not recover is kept, is not offered at the next start, and comes back from the menu.
#[test]
fn decline_when_rustide_starts_again_should_offer_the_copies_only_from_the_menu() {
    // Arrange
    let files = SolutionOnDisk::new();
    let path = files.write("a.txt", "a line\n");
    leave(&files, &[(changed_file(&path, "a line\n"), "mine\n")]);
    let first = CrashShell::start(&files).expect("the desktop starts");

    // Act
    first.run("recovery.decline", &[]);
    settle(&first);
    let second = CrashShell::start(&files).expect("the desktop starts");
    let is_asked_again = is_offering(&second);
    let is_in_menu = second.context.read(|app| CommandDispatcher::is_visible(app, CommandId::new("file.recover-unsaved-work")));
    second.run("file.recover-unsaved-work", &[]);
    settle(&second);

    // Assert
    assert_eq!((is_offering(&first), documents(&first)), (false, Vec::new()));
    assert_eq!((is_asked_again, is_in_menu), (false, true));
    assert_eq!((is_offering(&second), offered(&second)), (true, vec![("a.txt".to_owned(), true, String::new())]));
}

/// Covers RECOVER-043 for a row without a tick: it is kept, and the others are opened.
#[test]
fn recover_when_a_row_has_no_tick_should_keep_its_copy() {
    // Arrange
    let files = SolutionOnDisk::new();
    let [one, other] = ["a.txt", "b.txt"].map(|name| files.write(name, "a line\n"));
    leave(&files, &[(changed_file(&one, "a line\n"), "mine\n"), (changed_file(&other, "a line\n"), "too\n")]);
    let shell = CrashShell::start(&files).expect("the desktop starts");

    // Act
    shell.run("recovery.toggle-copy", &[("row", "1")]);
    shell.run("recovery.recover", &[]);
    settle(&shell);

    // Assert
    assert_eq!(documents(&shell), [("a.txt".to_owned(), "mine\n".to_owned(), true)]);
    assert_eq!(offered(&shell), [("b.txt".to_owned(), false, String::new())]);
    assert_eq!(shell.state(STATE).pointer("/copies/0/isDeclined"), Some(&json!(true)));
}

/// Covers RECOVER-044: closing the dialog with Esc decides nothing, so the next start asks again.
#[test]
fn simulate_keystrokes_when_the_dialog_is_closed_with_escape_should_ask_again_at_the_next_start() {
    // Arrange
    let files = SolutionOnDisk::new();
    let path = files.write("a.txt", "a line\n");
    leave(&files, &[(changed_file(&path, "a line\n"), "mine\n")]);
    let first = CrashShell::start(&files).expect("the desktop starts");
    let mut dialog = dialog_of(&first).expect("the dialog is open");

    // Act
    dialog.simulate_keystrokes("escape");
    settle(&first);
    let second = CrashShell::start(&files).expect("the desktop starts");

    // Assert
    assert_eq!((is_offering(&first), first.context.windows().len(), documents(&first)), (false, 1, Vec::new()));
    assert_eq!((is_offering(&second), offered(&second)), (true, vec![("a.txt".to_owned(), true, String::new())]));
}

/// Returns the window of the dialog of `shell`.
fn dialog_of(shell: &CrashShell) -> Option<VisualTestContext> {
    let window = *shell.context.windows().last()?;
    Some(VisualTestContext::from_window(window, &shell.context))
}

/// Covers RECOVER-040, "its keys": Tab goes from the default button around to the list, Space takes the tick of the selected row away, and Enter recovers.
#[test]
fn simulate_keystrokes_when_the_dialog_is_open_should_work_without_a_mouse() {
    // Arrange
    let files = SolutionOnDisk::new();
    let [one, other] = ["a.txt", "b.txt"].map(|name| files.write(name, "a line\n"));
    let with_solution = CopiedDocument { solution: Some(files.solution_path()), ..changed_file(&one, "a line\n") };
    leave(&files, &[(with_solution, "mine\n"), (changed_file(&other, "a line\n"), "too\n")]);
    let shell = CrashShell::start(&files).expect("the desktop starts");
    let mut dialog = dialog_of(&shell).expect("the dialog is open");
    let ticks = || offered(&shell).into_iter().map(|(_, is_ticked, _)| is_ticked).collect::<Vec<_>>();
    let solution = || shell.state(STATE).pointer("/solution/isTicked").cloned();

    // Act
    dialog.simulate_keystrokes("shift-tab space");
    let solution_after = solution();
    dialog.simulate_keystrokes("shift-tab down space");
    let ticks_after = ticks();
    dialog.simulate_keystrokes("up space down space enter");
    settle(&shell);

    // Assert
    assert_eq!((solution_after, ticks_after), (Some(json!(false)), vec![true, false]));
    assert_eq!(documents(&shell), [("a.txt".to_owned(), "mine\n".to_owned(), true)]);
    assert_eq!(shell.state("solution-explorer.tree").pointer("/rows/0"), None, "the solution was not ticked any more");
}

/// Covers the look of RECOVER-040: the list, the check box of the solution, the texts and the buttons are there and below each other, inside the window.
#[test]
fn render_when_the_dialog_is_open_should_place_its_parts_below_each_other() {
    // Arrange
    let files = SolutionOnDisk::new();
    let path = files.write("a.txt", "a line\n");
    let document = CopiedDocument { solution: Some(files.solution_path()), ..changed_file(&path, "a line\n") };
    leave(&files, &[(document, "mine\n")]);
    let shell = CrashShell::start(&files).expect("the desktop starts");
    let mut dialog = dialog_of(&shell).expect("the dialog is open");
    dialog.run_until_parked();

    // Act
    let parts = ["recovery-text", "recovery-list", "recovery-solution", "recovery-note"].map(|name| dialog.debug_bounds(name));
    let size = dialog.update(|window, _| window.viewport_size());

    // Assert
    let [Some(text), Some(list), Some(solution), Some(note)] = parts else { panic!("a part is missing: {parts:?}") };
    for (above, below) in [(text, list), (list, solution), (solution, note)] {
        assert!(above.bottom() <= below.top(), "{above:?} is above {below:?}");
        assert!(above.size.height > gpui::px(0.0) && below.right() <= size.width);
    }
    assert!(note.bottom() < size.height, "the buttons are below the note");
}

/// Covers RECOVER-045 and RECOVER-046: the solution opens too, its documents come back, and the document that also has a copy is one with the text of the copy.
#[test]
fn recover_when_the_solution_is_ticked_should_open_it_and_keep_the_text_of_the_copy() {
    // Arrange
    let files = SolutionOnDisk::new();
    let [recovered, other] = ["Shop/a.txt", "Shop/b.txt"].map(|name| files.write(name, "a line\n"));
    drop(files.load());
    let solution = files.solution_path();
    let first = CrashShell::start(&files).expect("the desktop starts");
    first.run("file.open-project-solution", &[("path", &solution.to_string_lossy())]);
    settle(&first);
    for path in [&recovered, &other] {
        first.run("file.open-file", &[("path", &path.to_string_lossy())]);
    }
    settle(&first);
    first.run("file.exit", &[]);
    settle(&first);
    let document = CopiedDocument { solution: Some(solution), ..changed_file(&recovered, "a line\n") };
    leave(&files, &[(document, "mine\n")]);
    let second = CrashShell::start(&files).expect("the desktop starts");

    // Act
    second.run("recovery.recover", &[]);
    settle(&second);

    // Assert
    let mut open = documents(&second);
    open.sort();
    assert_eq!(open, [("a.txt".to_owned(), "mine\n".to_owned(), true), ("b.txt".to_owned(), "a line\n".to_owned(), false)]);
    assert!(second.state("solution-explorer.tree").pointer("/rows/0").is_some(), "the solution is open");
}

/// Covers RECOVER-042 and RECENTSLN-008 with the real editor: when a file was open before, the solution of the copies opens beside it and the recovered
/// documents, asks nothing, and all of them stay open with their texts.
#[test]
fn recover_when_a_file_was_open_before_the_solution_should_keep_every_document() {
    // Arrange
    let files = SolutionOnDisk::new();
    let [recovered, before] = ["Shop/a.txt", "started-with.txt"].map(|name| files.write(name, "a line\n"));
    drop(files.load());
    let document = CopiedDocument { solution: Some(files.solution_path()), ..changed_file(&recovered, "a line\n") };
    leave(&files, &[(document, "mine\n"), (new_document("New 1.txt"), "new\n")]);
    let shell = CrashShell::start(&files).expect("the desktop starts");
    shell.run("file.open-file", &[("path", &before.to_string_lossy())]);
    settle(&shell);

    // Act
    shell.run("recovery.recover", &[]);
    settle(&shell);

    // Assert
    let mut open: Vec<(String, bool)> = documents(&shell).into_iter().map(|(_, text, is_dirty)| (text, is_dirty)).collect();
    open.sort();
    assert_eq!(open, [("a line\n".to_owned(), false), ("mine\n".to_owned(), true), ("new\n".to_owned(), true)]);
    assert_eq!(shell.state("shell.question").get("id").filter(|id| !id.is_null()), None, "nothing is asked");
    assert!(shell.state("solution-explorer.tree").pointer("/rows/0").is_some(), "the solution is open");
}

/// Covers RECOVER-022: a crashed Rustide that was not gone yet at the start is noticed when the main window becomes active again, but not at once.
#[test]
fn window_activation_when_the_other_rustide_is_gone_should_offer_its_copies() {
    // Arrange
    let files = SolutionOnDisk::new();
    let path = files.write("a.txt", "a line\n");
    let running = run_with_copies(&files, &[(changed_file(&path, "a line\n"), "mine\n")]);
    let shell = CrashShell::start(&files).expect("the desktop starts");
    let at_the_start = is_offering(&shell);
    drop(running);
    let mut main_window = dialog_of(&shell).expect("the main window is open");
    let activate = |window: &mut VisualTestContext| {
        window.deactivate_window();
        window.update(|main, _| main.activate_window());
        window.run_until_parked();
    };

    // Act
    activate(&mut main_window);
    let too_early = is_offering(&shell);
    shell.pass(61);
    let without_activation = is_offering(&shell);
    activate(&mut main_window);
    settle(&shell);

    // Assert
    assert_eq!((at_the_start, too_early, without_activation), (false, false, false));
    assert_eq!((is_offering(&shell), offered(&shell).len()), (true, 1));
}

/// Covers RECOVER-022 and RECOVER-044: what was offered already is not offered again before the next start, also while another Rustide runs, for which this one
/// goes on looking.
#[test]
fn window_activation_when_the_offer_was_closed_and_another_rustide_runs_should_not_offer_again() {
    // Arrange
    let files = SolutionOnDisk::new();
    let [left, theirs] = ["a.txt", "b.txt"].map(|name| files.write(name, "a line\n"));
    leave(&files, &[(changed_file(&left, "a line\n"), "mine\n")]);
    let running = run_with_copies(&files, &[(changed_file(&theirs, "a line\n"), "theirs\n")]);
    let shell = CrashShell::start(&files).expect("the desktop starts");
    let at_the_start = is_offering(&shell);
    shell.run("recovery.close", &[]);
    let after_closing = is_offering(&shell);
    let mut main_window = dialog_of(&shell).expect("the main window is open");
    shell.pass(61);

    // Act
    main_window.deactivate_window();
    main_window.update(|main, _| main.activate_window());
    main_window.run_until_parked();
    settle(&shell);

    // Assert
    assert_eq!((at_the_start, after_closing), (true, false));
    assert!(!is_offering(&shell), "the user has closed the dialog, and it is there again: {:?}", offered(&shell));
    drop(running);
}

/// Covers RECOVER-042 and OUTSIDE-040: another program changes the file after Rustide has compared it with the copy and before the editor has read it. Saving
/// asks all the same, because the unsaved changes were made to what the file held before.
#[test]
fn recover_when_the_file_changes_before_it_is_read_should_ask_before_it_is_saved() {
    // Arrange
    let files = SolutionOnDisk::new();
    let path = files.write("a.txt", "a line\n");
    leave(&files, &[(changed_file(&path, "a line\n"), "mine\n")]);
    let shell = CrashShell::start(&files).expect("the desktop starts");
    shell.context.update(|app| CommandDispatcher::run(CommandId::new("recovery.recover"), &CommandArguments::default(), app));
    while documents(&shell).is_empty() && shell.context.executor().tick() {}
    let when_it_opens = documents(&shell);

    // Act
    fs::write(&path, "theirs\n").expect("the file can be written");
    settle(&shell);
    let recovered = documents(&shell);
    shell.run("file.save", &[]);
    settle(&shell);

    // Assert
    assert_eq!(when_it_opens, [("a.txt".to_owned(), String::new(), false)], "the file is not read yet");
    assert_eq!(recovered, [("a.txt".to_owned(), "mine\n".to_owned(), true)]);
    assert_eq!(fs::read_to_string(&path).ok().as_deref(), Some("theirs\n"), "the other program's version was replaced without a question");
}

/// Covers RECOVER-061 with MCPOPTIONS-059: what the status bar says about copies that could not be recovered tells an agent no name that the state of the
/// copies withholds.
#[test]
fn answer_request_when_copies_could_not_be_recovered_should_not_name_them_to_an_agent() {
    // Arrange
    let files = SolutionOnDisk::new();
    let path = files.write("private-notes.txt", "a line\n");
    leave(&files, &[(changed_file(&path, "a line\n"), "mine\n"), (new_document("My plans"), "mine\n")]);
    let shell = CrashShell::start(&files).expect("the desktop starts");
    for folder in fs::read_dir(RecoveryStore::new(&files.key_folder()).folder()).expect("there are copies").filter_map(Result::ok) {
        for file in fs::read_dir(folder.path()).expect("the folder can be read").filter_map(Result::ok) {
            if file.path().extension().is_some_and(|extension| extension == "copy") {
                fs::write(file.path(), "damaged").expect("the copy can be damaged");
            }
        }
    }
    shell.run("recovery.recover", &[]);
    settle(&shell);
    let shown = shell.state("shell.status-bar").to_string();

    // Act
    let request = AutomationRequest::ReadState { state: "shell.status-bar".to_owned(), start: None, count: None };
    let told = format!("{:?}", shell.context.update(|app| answer_request(request, app)));

    // Assert
    for name in ["private-notes.txt", "My plans"] {
        assert!(shown.contains(name), "the user is told of {name}: {shown}");
        assert!(!told.contains(name), "an agent is told of {name}: {told}");
    }
}

/// Covers RECOVER-041: copies that are all damaged open no dialog, and the status bar says how many there are.
#[test]
fn start_desktop_when_the_copies_are_damaged_should_only_say_so() {
    // Arrange
    let files = SolutionOnDisk::new();
    let path = files.write("a.txt", "a line\n");
    leave(&files, &[(changed_file(&path, "a line\n"), "mine\n"), (new_document("New 1"), "mine\n")]);
    for folder in fs::read_dir(RecoveryStore::new(&files.key_folder()).folder()).expect("there are copies").filter_map(Result::ok) {
        for file in fs::read_dir(folder.path()).expect("the folder can be read").filter_map(Result::ok) {
            let length = file.metadata().expect("the file is there").len();
            if length > 0 {
                fs::write(file.path(), vec![0; usize::try_from(length).unwrap_or_default()]).expect("the copy can be damaged");
            }
        }
    }

    // Act
    let shell = CrashShell::start(&files).expect("the desktop starts");

    // Assert
    assert_eq!((is_offering(&shell), shell.context.windows().len()), (false, 1));
    let shown = shell.state("shell.status-bar").to_string();
    assert!(shown.contains("none of the 2 copies"), "shown: {shown}");
}

/// Covers RECOVER-060: while copies are switched off, what is left behind is still offered, and its copy goes on being kept for some days.
#[test]
fn recover_when_copies_are_switched_off_should_keep_the_old_copy() {
    // Arrange
    let files = SolutionOnDisk::new();
    let path = files.write("a.txt", "a line\n");
    leave(&files, &[(changed_file(&path, "a line\n"), "mine\n")]);
    let shell = CrashShell::start(&files).expect("the desktop starts");
    shell.context.update(|app| SettingsRegistry::set(app, &KEEP_UNSAVED_WORK, false));

    // Act
    shell.run("recovery.recover", &[]);
    settle(&shell);

    // Assert
    assert_eq!(documents(&shell), [("a.txt".to_owned(), "mine\n".to_owned(), true)]);
    assert_eq!(shell.state(STATE).pointer("/copies/0/isDeclined"), Some(&json!(true)));
}

/// Covers RECOVER-061 and RECOVER-062: an agent is told of no file outside its folders and of no text, only counts documents without a file, and runs none of
/// the commands.
#[test]
fn answer_request_when_an_agent_asks_about_unsaved_work_should_tell_only_what_it_may_know() {
    // Arrange
    let files = SolutionOnDisk::new();
    let path = files.write("private-notes.txt", "a line\n");
    leave(&files, &[(changed_file(&path, "a line\n"), "secret text\n"), (new_document("My plans"), "secret text\n")]);
    let shell = CrashShell::start(&files).expect("the desktop starts");
    let ask = |request: AutomationRequest| {
        let response = shell.context.update(|app| answer_request(request, app));
        shell.context.run_until_parked();
        response
    };

    // Act
    let state = ask(AutomationRequest::ReadState { state: STATE.to_owned(), start: None, count: None });
    let commands = [
        "file.recover-unsaved-work",
        "recovery.select-copy",
        "recovery.toggle-copy",
        "recovery.toggle-solution",
        "recovery.recover",
        "recovery.decline",
        "recovery.close",
    ];
    let outcomes = commands.map(|command| {
        let arguments = [("row".to_owned(), "1".to_owned())].into_iter().filter(|_| command.ends_with("-copy")).collect();
        ask(AutomationRequest::RunCommand { command: command.to_owned(), arguments })
    });

    // Assert
    let told = format!("{state:?}");
    for hidden in ["private-notes", "My plans", "secret text"] {
        assert!(!told.contains(hidden), "{hidden} is in {told}");
    }
    let AutomationResponse::State { value, .. } = &state else { panic!("the state can be read: {state:?}") };
    assert_eq!(value.get("withoutFile"), Some(&json!(1)), "value: {value}");
    for outcome in outcomes {
        let is_refused = matches!(&outcome, AutomationResponse::CommandRun { outcome: RunOutcome::Failed { message } } if message.contains("Only the user"));
        assert!(is_refused, "outcome: {outcome:?}");
    }
    assert!(is_offering(&shell));
}

/// Damages every copy that was left behind in `files`.
///
/// # Panics
///
/// Panics when that is not possible, which makes the test fail.
#[expect(clippy::expect_used, reason = "copies that cannot be damaged must fail the test that needs them")]
pub(crate) fn damage_copies(files: &SolutionOnDisk) {
    for folder in fs::read_dir(RecoveryStore::new(&files.key_folder()).folder()).expect("there are copies").filter_map(Result::ok) {
        let entries = fs::read_dir(folder.path()).expect("the folder can be read").filter_map(Result::ok).map(|entry| entry.path());
        for copy in entries.filter(|path| path.extension().is_some_and(|extension| extension == "copy")) {
            fs::write(copy, "damaged").expect("the copy can be damaged");
        }
    }
}

/// Covers RECOVER-061 and MCPOPTIONS-059: an agent is told of the copies of files in its own folder, in the state and in the status bar, and nothing tells it
/// that there are others: no name, and no number of a row that is missing before.
#[test]
fn read_when_an_agent_may_use_one_of_the_files_should_tell_only_of_that_one() {
    // Arrange
    let files = SolutionOnDisk::new();
    let [own, other] = ["shared/own.txt", "private/other.txt"].map(|name| files.write(name, "a line\n"));
    leave(&files, &[(changed_file(&own, "a line\n"), "mine\n"), (changed_file(&other, "a line\n"), "mine\n"), (new_document("My plans"), "mine\n")]);
    let shell = CrashShell::start(&files).expect("the desktop starts");
    let agent = AgentConnectionId::new(7);
    let read = |state: &str| {
        shell.context.update(|app| CommandDispatcher::run_for(app, CommandOrigin::Agent(Some(agent)), |agent_app| StateRegistry::read(agent_app, state)))
    };
    let own_folder = own.parent().expect("the file is in a folder").to_path_buf();
    shell.context.update(|app| AgentFolders::give(app, agent, vec![FolderPlace::new(&own_folder)]));

    // Act
    let copies = read(STATE).and_then(|state| state.get("copies").cloned()).unwrap_or_default();
    damage_copies(&files);
    shell.run("recovery.recover", &[]);
    settle(&shell);
    let status = read("shell.status-bar").unwrap_or_default().to_string();

    // Assert
    let told = copies.as_array().cloned().unwrap_or_default();
    assert_eq!(told.len(), 1, "copies: {copies}");
    assert_eq!((told[0].get("name"), told[0].get("row")), (Some(&json!("own.txt")), Some(&Value::Null)));
    assert!(status.contains("own.txt") && !status.contains("other.txt") && !status.contains("My plans"), "status: {status}");
}

/// Covers RECOVER-041 and RECOVER-022: what cannot be used is told once, also while Rustide goes on looking because another one runs.
#[test]
fn window_activation_when_the_copies_are_damaged_and_another_rustide_runs_should_say_so_only_once() {
    // Arrange
    let files = SolutionOnDisk::new();
    let [left, theirs] = ["a.txt", "b.txt"].map(|name| files.write(name, "a line\n"));
    leave(&files, &[(changed_file(&left, "a line\n"), "mine\n")]);
    damage_copies(&files);
    let running = run_with_copies(&files, &[(changed_file(&theirs, "a line\n"), "theirs\n")]);
    let shell = CrashShell::start(&files).expect("the desktop starts");
    let at_the_start = shell.context.read(|app| StatusMessage::text(app).to_string());
    shell.context.update(|app| StatusMessage::set(app, "something else"));
    let mut main_window = dialog_of(&shell).expect("the main window is open");
    shell.pass(61);

    // Act
    main_window.deactivate_window();
    main_window.update(|main, _| main.activate_window());
    main_window.run_until_parked();
    settle(&shell);

    // Assert
    assert!(at_the_start.contains("cannot be used"), "status: {at_the_start}");
    assert_eq!(shell.context.read(|app| StatusMessage::text(app).to_string()), "something else");
    drop(running);
}

/// Covers RECOVER-004 and RECOVER-033: while a drive that never answers is waited for, this Rustide goes on copying its own documents. Then the dialog opens
/// and says that the file cannot be read, and nothing keeps Rustide from ending.
#[test]
fn recover_unsaved_work_when_the_drive_of_a_file_never_answers_should_offer_its_copy_and_go_on_copying() {
    // Arrange
    let files = SolutionOnDisk::new();
    let [far, own] = ["far/away.txt", "own.txt"].map(|name| files.write(name, "a line\n"));
    leave(&files, &[(changed_file(&far, "a line\n"), "theirs\n")]);
    let shell = CrashShell::start(&files).expect("the desktop starts");
    shell.run("recovery.decline", &[]);
    settle(&shell);
    shell.open_and_type(&own, "mine ");
    shell.context.update(|app| silence_drive(app, files.path("far")));

    // Act
    shell.run("file.recover-unsaved-work", &[]);
    shell.pass(4);
    let is_waiting = !is_offering(&shell);
    let kept: Vec<String> = after_a_crash(&files).expect("the copies can be read").into_iter().map(|(document, _)| document.name).collect();
    shell.pass(4);

    // Assert
    assert!(is_waiting, "the drive gets a time to answer");
    assert_eq!(kept, ["away.txt", "own.txt"], "the own copy is there while the drive is waited for");
    assert_eq!((is_offering(&shell), offered(&shell)), (true, vec![("away.txt".to_owned(), true, "cannot be read on disk".to_owned())]));
    shell.context.update(exit_rustide);
    shell.context.run_until_parked();
    assert_eq!(shell.context.read(exit_progress), ExitProgress::Ended);
}

/// Covers RECOVER-042 and RECOVER-033: a drive that stops answering while its document is recovered holds up no other document.
#[test]
fn recover_when_the_drive_of_one_file_stops_answering_should_recover_the_others() {
    // Arrange
    let files = SolutionOnDisk::new();
    let [far, own] = ["far/away.txt", "own.txt"].map(|name| files.write(name, "a line\n"));
    leave(&files, &[(changed_file(&far, "a line\n"), "theirs\n"), (changed_file(&own, "a line\n"), "mine\n")]);
    let shell = CrashShell::start(&files).expect("the desktop starts");
    settle(&shell);
    shell.context.update(|app| silence_drive(app, files.path("far")));

    // Act
    shell.run("recovery.recover", &[]);
    shell.pass(8);

    // Assert
    assert!(documents(&shell).contains(&("own.txt".to_owned(), "mine\n".to_owned(), true)), "{:?}", documents(&shell));
}
