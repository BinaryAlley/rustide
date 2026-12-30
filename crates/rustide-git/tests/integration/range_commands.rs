//! Behavior tests for staging and reverting the selected lines and for the address of them (GITLINK-046, GITLINK-047, COMPARE-107). They run the installed Git
//! in repositories of their own.

use std::{fs, thread, time::Duration};

use gpui::{App, ClipboardItem};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_editor_view::TextInUse;
use rustide_git::fixtures::TestRepository;
use rustide_user_interface::{CommandDispatcher, DISCARD_UNSAVED_WORK};
use serde_json::{Value, json};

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

/// The kind of the question before lines are reverted, which is that of undoing a difference.
const QUESTION: &str = "git.undo-difference";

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

/// Returns what the index has as the text of the file, without its last line end, which [`TestRepository::git`] leaves out.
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
    let is_staged = wait_until(&mut window, |shown| staged(shown) != committed().trim_end());

    // Assert
    assert!(is_staged, "{outcome:?}, {}", window.repository_message());
    assert_eq!(staged(&window), committed().replace("line 20\n", "line 20\nadded a\n").trim_end());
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
    let is_staged = wait_until(&mut window, |shown| staged(shown) == changed().trim_end());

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
    let question = question_before_reverting(&mut window);
    window.answer("undo");
    let is_reverted = wait_until(&mut window, |shown| text(shown) != changed());
    let reverted = text(&window);
    window.run("edit.undo", &[]);

    // Assert
    assert!(is_reverted, "{question}");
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
    let question = question_before_reverting(&mut window);
    window.answer("undo");
    let is_reverted = wait_until(&mut window, |shown| text(shown) == committed());
    window.run("edit.undo", &[]);

    // Assert
    assert!(is_reverted, "{question}, {}", text(&window));
    assert_eq!(text(&window), changed());
}

/// Runs [`REVERT`] as a person, waits until the question is open, and returns it.
fn question_before_reverting(window: &mut RepositoryWindow) -> Value {
    window.run(REVERT, &[]);
    wait_until(window, |shown| shown.question().get("kind") == Some(&json!(QUESTION)));
    window.question()
}

/// Covers GITLINK-046 and COMPARE-108: reverting asks as undoing a difference does. The question names one difference, some lines of one, or the selected
/// lines when they have several, and nothing changes before the answer or after Cancel.
#[test]
fn revert_selected_range_when_a_person_runs_it_should_ask_and_change_nothing_before_the_answer() {
    let cases = [
        (Some("10"), "This change to Cart.cs will be undone.", "Undo Change"),
        (Some("21"), "The change to line 21 of Cart.cs will be undone.", "Undo Line 21"),
        (None, "The changes in lines 1-41 of Cart.cs will be undone.", "Undo Lines 1-41"),
    ];
    for (line, text_of_question, label) in cases {
        // Arrange
        let mut window = editing(&changed()).expect("the file opens");
        match line {
            Some(number) => go_to(&mut window, number),
            None => drop(window.run("edit.select-all", &[])),
        }

        // Act
        let question = question_before_reverting(&mut window);
        let while_asked = text(&window);
        window.answer("cancel");

        // Assert
        assert_eq!((&question["title"], &question["question"]), (&json!("Undo Change"), &json!(text_of_question)), "{line:?}: {question}");
        assert_eq!((&question["answers"][0]["label"], &question["answers"][1]["isDefault"]), (&json!(label), &json!(true)), "{line:?}: {question}");
        assert!(question["items"].to_string().contains(FILE), "{line:?}: {question}");
        assert_eq!((while_asked, text(&window)), (changed(), changed()), "{line:?}");
    }
}

/// Covers GITLINK-046 and COMPARE-108: once the question is answered the lines come back in one step, which is taken back without a question, and the disk
/// stays as it is.
#[test]
fn revert_selected_range_when_the_question_is_answered_should_revert_in_one_step() {
    for (line, expected) in [(Some("31"), changed().replace("line 29\n", "line 29\nline 30\n")), (None, committed())] {
        // Arrange
        let mut window = editing(&changed()).expect("the file opens");
        match line {
            Some(number) => go_to(&mut window, number),
            None => drop(window.run("edit.select-all", &[])),
        }
        question_before_reverting(&mut window);

        // Act
        window.answer("undo");
        let reverted = text(&window);
        window.run("edit.undo", &[]);

        // Assert
        assert_eq!(reverted, expected, "{line:?}");
        assert_eq!((text(&window), window.question()["kind"].clone()), (changed(), Value::Null), "{line:?}");
        assert_eq!(fs::read_to_string(window.repo.path(FILE)).unwrap_or_default(), changed(), "{line:?}: nothing is written");
    }
}

/// Covers GITLINK-046 and COMPARE-108: when the text has changed, the document was closed or there is a new commit while the question is open, nothing is
/// reverted, that is said, and nobody is asked again.
#[test]
fn revert_selected_range_when_something_changes_while_it_is_asked_should_do_nothing_and_say_why() {
    for (case, said) in [("text", "changed since then"), ("closed", "closed meanwhile"), ("commit", "Another commit")] {
        // Arrange
        let mut window = editing(&changed()).expect("the file opens");
        go_to(&mut window, "10");
        question_before_reverting(&mut window);
        match case {
            "text" => drop(window.run("editor.insert-text", &[("text", "typed ")])),
            "closed" => drop(window.run("file.close", &[])),
            _ => {
                window.repo.git(["commit", "--quiet", "--allow-empty", "--message", "another"]).expect("git works");
                window.run("git.refresh", &[]);
                wait_until(&mut window, |shown| shown.git.shell.repository()["isReading"] == json!(false));
            }
        }
        let before = text(&window);

        // Act
        window.answer("undo");

        // Assert
        let message = window.repository_message().to_string();
        assert!(message.contains(said) && message.contains("Nothing was reverted"), "{case}: {message}");
        assert_eq!((text(&window), window.question()["kind"].clone()), (before, Value::Null), "{case}");
    }
}

/// Covers GITLINK-046 and COMPARE-086: when nothing differs any more, the file is written like that of the last commit, with its encoding and line endings.
#[test]
fn revert_selected_range_when_nothing_differs_afterwards_should_bring_back_how_the_file_was_written() {
    // Arrange
    const WRITTEN: &str = "\u{feff}one\r\ntwo\r\nthree\r\n";
    let prepare = |repository: &TestRepository| {
        repository.commit_file(FILE, WRITTEN)?;
        repository.write(FILE, "one\n2\nthree\n")
    };
    let mut window = changed_window(prepare).expect("the repository opens");
    let path = file_path(&window);
    window.run("file.open-file", &[("path", &path)]);
    window.run("edit.select-all", &[]);
    let is_ready = wait_until(&mut window, |shown| shown.git.shell.is_enabled(REVERT));
    question_before_reverting(&mut window);

    // Act
    window.answer("undo");
    window.run("file.save", &[]);

    // Assert
    let is_written = wait_until(&mut window, |shown| fs::read_to_string(shown.repo.path(FILE)).is_ok_and(|now| now == WRITTEN));
    assert!(is_ready && is_written, "{:?}", fs::read_to_string(window.repo.path(FILE)));
}

/// Covers GITLINK-046 and GITBASE-050: after Don't Save the file on the disk counts, so nothing is staged when the selected line is not the same there.
#[test]
fn stage_selected_range_when_the_line_is_not_saved_should_stage_nothing_after_dont_save() {
    // Arrange
    let mut window = editing(&changed()).expect("the file opens");
    go_to(&mut window, "10");
    window.run("editor.insert-text", &[("text", "typed ")]);
    window.run(STAGE, &[]);
    let is_asked = wait_until(&mut window, |shown| shown.question()["kind"] == json!("git.save-before-staging"));

    // Act
    window.answer("dont-save");
    let is_said = wait_until(&mut window, |shown| shown.repository_message().to_string().contains("Nothing was staged"));

    // Assert
    assert!(is_asked && is_said, "{}", window.repository_message());
    assert_eq!(staged(&window), committed().trim_end());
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
    let question = question_before_reverting(&mut window);
    window.answer("undo");
    let is_reverted = wait_until(&mut window, |shown| text(shown).starts_with("one\ntwo\n"));

    // Assert
    assert_eq!(at_left, [false; 3]);
    assert!(is_file(&window));
    assert!(is_reverted, "{question}, {}", text(&window));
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
    let before_answer = text(&window);
    window.answer("undo");

    // Assert
    assert!(!matches!(refused, CommandOutcome::Completed | CommandOutcome::Started { .. }), "{refused:?}");
    assert_eq!(after_refusal, changed());
    assert_eq!(staged_end.1, None);
    assert!(is_staged, "{staging:?}");
    assert_eq!(reverted_end.1, None);
    assert_eq!(before_answer, changed(), "nothing changes before the answer");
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

/// Covers GITLINK-047: the address is that of the remote as Git really uses it, after `insteadOf` in its settings.
#[test]
fn copy_permalink_when_git_uses_another_address_should_follow_that() {
    // Arrange
    let mut window = editing(&changed()).expect("the file opens");
    go_to(&mut window, "1");
    window.repo.git(["remote", "add", "origin", "https://mirror.example.org/owner/shop.git"]).expect("the remote is added");
    window.repo.git(["config", "url.https://github.com/.insteadOf", "https://mirror.example.org/"]).expect("the setting is written");
    window.run("git.refresh", &[]);
    let is_ready = wait_until(&mut window, |shown| shown.git.shell.is_enabled(PERMALINK));
    let copied = |shown: &RepositoryWindow| shown.git.shell.context.update(|app| app.read_from_clipboard().and_then(|item| item.text())).unwrap_or_default();

    // Act
    window.run(PERMALINK, &[]);
    let is_copied = wait_until(&mut window, |shown| copied(shown).starts_with("https://github.com/owner/shop/blob/"));

    // Assert
    assert!(is_ready && is_copied, "{}", copied(&window));
}
