//! Behavior tests for staging and reverting the selected lines and for the address of them (GITLINK-046, GITLINK-047, COMPARE-107). They run the installed Git
//! in repositories of their own.

use std::{fs, thread, time::Duration};

use gpui::{App, ClipboardItem};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_editor_view::TextInUse;
use rustide_user_interface::{CommandDispatcher, DISCARD_UNSAVED_WORK};

use crate::{
    agent_folders::{end_of_command, run_as_agent},
    editor_git_menu::{changed_window, file_path, wait_comparison},
    peek_difference::{changed, committed, editing},
    repository_window::RepositoryWindow,
};

/// Stages the selected lines.
const STAGE: &str = "git.stage-selected-range";

/// Reverts the selected lines.
const REVERT: &str = "git.revert-selected-range";

/// Copies the address of the selected lines.
const PERMALINK: &str = "git.copy-permalink";

/// The file.
const FILE: &str = "Cart.cs";

/// Lets everything go on, for as long as the installed Git takes, until `is_met` holds, and returns whether it does.
fn wait_until(window: &mut RepositoryWindow, is_met: impl Fn(&RepositoryWindow) -> bool) -> bool {
    for _ in 0..2000 {
        window.git.shell.finish_reading();
        window.git.window.run_until_parked();
        if is_met(window) {
            return true;
        }
        thread::park_timeout(Duration::from_millis(5));
    }
    false
}

/// Returns what the index has as the text of the file.
fn staged(window: &RepositoryWindow) -> String {
    window.repo.git(["show", ":Cart.cs"]).unwrap_or_default()
}

/// Returns the text that has the keyboard.
fn text(window: &RepositoryWindow) -> String {
    window.git.shell.context.read(|app| TextInUse::find(app).and_then(|shown| shown.snapshot(app))).map_or_default(|shown| shown.to_text())
}

/// Puts the caret into `line`, counted from 1.
fn go_to(window: &mut RepositoryWindow, line: &str) {
    window.run("edit.go-to-line", &[("line", line)]);
}

/// Covers GITLINK-046 and COMPARE-083: of two added lines only the one with the caret is staged, and nothing else of the file.
#[test]
fn stage_selected_range_when_the_caret_is_in_an_added_line_should_stage_only_that_line() {
    // Arrange
    let mut window = editing(&changed()).expect("the file opens");
    go_to(&mut window, "21");

    // Act
    let outcome = window.run(STAGE, &[]);
    let is_staged = wait_until(&mut window, |shown| staged(shown) != committed());

    // Assert
    assert!(is_staged, "{outcome:?}, {}", window.repository_message());
    assert_eq!(staged(&window), committed().replace("line 20\n", "line 20\nadded a\n"));
    assert_eq!(fs::read_to_string(window.repo.path(FILE)).unwrap_or_default(), changed(), "the file on disk stays");
}

/// Covers GITLINK-046: all differences in the selection are staged together, also when one of them is staged already.
#[test]
fn stage_selected_range_when_several_differences_are_selected_should_stage_all_of_them() {
    // Arrange
    let mut window = editing(&changed()).expect("the file opens");
    go_to(&mut window, "10");
    window.run(STAGE, &[]);
    let is_first_staged = wait_until(&mut window, |shown| staged(shown).contains("line ten"));
    window.run("edit.select-all", &[]);

    // Act
    let outcome = window.run(STAGE, &[]);
    let is_staged = wait_until(&mut window, |shown| staged(shown) == changed());

    // Assert
    assert!(is_first_staged);
    assert!(is_staged, "{outcome:?}, {}, staged: {}", window.repository_message(), staged(&window));
}

/// Covers GITLINK-046: a line that was removed below the caret's comes back in the document, as one step that can be undone, and the disk stays as it is.
#[test]
fn revert_selected_range_when_a_line_was_removed_beside_the_caret_should_bring_it_back() {
    // Arrange
    let mut window = editing(&changed()).expect("the file opens");
    go_to(&mut window, "31");

    // Act
    let outcome = window.run(REVERT, &[]);
    let is_reverted = wait_until(&mut window, |shown| text(shown) != changed());
    let reverted = text(&window);
    window.run("edit.undo", &[]);

    // Assert
    assert!(is_reverted, "{outcome:?}");
    assert_eq!(reverted, changed().replace("line 29\n", "line 29\nline 30\n"));
    assert_eq!(text(&window), changed(), "one step back brings the text back");
    assert_eq!(fs::read_to_string(window.repo.path(FILE)).unwrap_or_default(), changed(), "nothing is written");
}

/// Covers GITLINK-046: all differences in the selection are reverted in one step.
#[test]
fn revert_selected_range_when_everything_is_selected_should_give_the_text_of_the_commit_in_one_step() {
    // Arrange
    let mut window = editing(&changed()).expect("the file opens");
    window.run("edit.select-all", &[]);

    // Act
    let outcome = window.run(REVERT, &[]);
    let is_reverted = wait_until(&mut window, |shown| text(shown) == committed());
    window.run("edit.undo", &[]);

    // Assert
    assert!(is_reverted, "{outcome:?}, {}", text(&window));
    assert_eq!(text(&window), changed());
}

/// Covers GITLINK-046: where nothing has changed in the lines, neither command can run.
#[test]
fn range_commands_when_nothing_has_changed_in_the_line_should_be_disabled() {
    // Arrange
    let mut window = editing(&changed()).expect("the file opens");
    let mut found = Vec::new();

    // Act
    for line in ["5", "10"] {
        go_to(&mut window, line);
        found.push([STAGE, REVERT].map(|command| window.git.shell.is_enabled(command)));
    }

    // Assert
    assert_eq!(found, [[false, false], [true, true]]);
}

/// Covers GITLINK-046: when the text changes while the version of the commit is read, nothing is reverted.
#[test]
fn revert_selected_range_when_the_text_changes_meanwhile_should_do_nothing() {
    // Arrange
    let mut window = editing(&changed()).expect("the file opens");
    go_to(&mut window, "10");
    let shell = &window.git.shell;

    // Act
    let typed = shell.context.update(|app| {
        let run = |id: &'static str, arguments: &CommandArguments, run_app: &mut App| CommandDispatcher::run(CommandId::new(id), arguments, run_app);
        drop(run(REVERT, &CommandArguments::default(), app));
        run("editor.insert-text", &CommandArguments::default().with("text", "typed "), app)
    });
    let is_said = wait_until(&mut window, |shown| shown.git.state("shell.status-bar").to_string().contains("changed since then"));

    // Assert
    assert!(is_said, "{typed:?}, {}", window.git.state("shell.status-bar"));
    assert!(text(&window).contains("typed ") && text(&window).contains("line ten"));
}

/// Covers GITLINK-046 and COMPARE-107: in a comparison with the last commit the lines of the working file are reverted as in the editor, and at the left
/// nothing can be done.
#[test]
fn range_commands_when_the_file_is_compared_should_act_on_the_side_of_the_working_file() {
    // Arrange
    let mut window = changed_window(|_| Ok(())).expect("the repository opens");
    let path = file_path(&window);
    window.run("git.compare-with-unmodified", &[("path", &path)]);
    wait_comparison(&mut window);
    let is_file = |shown: &RepositoryWindow| shown.git.shell.context.read(|app| TextInUse::find(app).is_some_and(|found| found.is_document(app)));
    if is_file(&window) {
        window.run("comparison.switch-side", &[]);
    }
    window.run("edit.select-all", &[]);
    let at_left = [STAGE, REVERT, PERMALINK].map(|command| window.git.shell.is_enabled(command));
    window.run("comparison.switch-side", &[]);
    go_to(&mut window, "2");

    // Act
    let outcome = window.run(REVERT, &[]);
    let is_reverted = wait_until(&mut window, |shown| text(shown).starts_with("one\ntwo\n"));

    // Assert
    assert_eq!(at_left, [false; 3]);
    assert!(is_file(&window));
    assert!(is_reverted, "{outcome:?}, {}", text(&window));
    assert!(text(&window).ends_with("six\n"), "the other difference stays");
}

/// Covers GITLINK-046: an agent reverts lines only with the permission Discard Unsaved Work, stages them without one, and is told how each ended.
#[test]
fn range_commands_when_an_agent_runs_them_should_need_the_permission_only_for_reverting() {
    // Arrange
    let mut window = editing(&changed()).expect("the file opens");
    go_to(&mut window, "10");

    // Act
    let refused = run_as_agent(&window.git.shell, None, &[], REVERT, &[]);
    let after_refusal = text(&window);
    let staging = run_as_agent(&window.git.shell, None, &[], STAGE, &[]);
    let staged_end = end_of_command(&window.git.shell, &staging);
    let is_staged = wait_until(&mut window, |shown| staged(shown).contains("line ten"));
    let reverting = run_as_agent(&window.git.shell, None, &[DISCARD_UNSAVED_WORK.name], REVERT, &[]);
    let reverted_end = end_of_command(&window.git.shell, &reverting);

    // Assert
    assert!(!matches!(refused, CommandOutcome::Completed | CommandOutcome::Started { .. }), "{refused:?}");
    assert_eq!(after_refusal, changed());
    assert_eq!(staged_end.1, None);
    assert!(is_staged, "{staging:?}");
    assert_eq!(reverted_end.1, None);
    assert!(text(&window).contains("line 10\n"));
}

/// Covers GITLINK-047: the address of the lines is copied for the commit that is checked out, without the password in the remote's address. Without a remote
/// the command is disabled.
#[test]
fn copy_permalink_when_the_remote_is_known_should_copy_the_address_of_the_line_in_the_commit() {
    // Arrange
    let mut window = editing(&changed()).expect("the file opens");
    go_to(&mut window, "25");
    let without_remote = window.git.shell.is_enabled(PERMALINK);
    window.repo.git(["remote", "add", "origin", "https://ada:s3cret@github.com/owner/shop.git"]).expect("the remote is added");
    window.run("git.refresh", &[]);
    let is_ready = wait_until(&mut window, |shown| shown.git.shell.is_enabled(PERMALINK));
    window.git.shell.context.update(|app| app.write_to_clipboard(ClipboardItem::new_string("before".to_owned())));
    let copied = |shown: &RepositoryWindow| shown.git.shell.context.update(|app| app.read_from_clipboard().and_then(|item| item.text())).unwrap_or_default();

    // Act
    let outcome = window.run(PERMALINK, &[]);
    let is_copied = wait_until(&mut window, |shown| copied(shown) != "before");

    // Assert
    assert!(!without_remote);
    assert!(is_ready && is_copied, "{outcome:?}");
    let commit = window.repo.git(["rev-parse", "HEAD"]).unwrap_or_default();
    // Two lines were added above it, so it is line 23 of the commit.
    assert_eq!(copied(&window), format!("https://github.com/owner/shop/blob/{}/Cart.cs#L23", commit.trim()));
}
