//! Behavior tests for the comparison that opens between the lines of a document, below a changed line (COMPARE-087, COMPARE-088, COMPARE-094, GITLINK-033).
//! They run the installed Git in repositories of their own.

use std::{fs, io};

use rustide_commands::CommandOutcome;
use rustide_editor_view::register_text_editor;
use rustide_git::fixtures::TestRepository;
use rustide_user_interface::{StateRegistry, install_key_bindings};
use serde_json::{Value, json};

use crate::repository_window::RepositoryWindow;

/// The command.
const PEEK: &str = "git.peek-difference";

/// The file.
const FILE: &str = "Cart.cs";

/// The room of the view between the lines of the document.
const VIEW: &str = "editor-embedded-box";

/// Returns the text that the last commit has of the file: forty numbered lines.
fn committed() -> String {
    (1..=40).map(|number| format!("line {number}\n")).collect()
}

/// Returns the text of the file on disk: line 10 is changed, two lines are added after line 20, and line 30, which is line 32 there, is removed.
fn changed() -> String {
    let lines = (1..=40).filter(|number| *number != 30).map(|number| match number {
        10 => "line ten\n".to_owned(),
        20 => "line 20\nadded a\nadded b\n".to_owned(),
        _ => format!("line {number}\n"),
    });
    lines.collect()
}

/// Opens a repository whose last commit has [`committed`] and whose file holds `text`, and opens the file in the text editor.
///
/// # Errors
///
/// Returns why that could not be set up.
pub(crate) fn editing(text: &str) -> Result<RepositoryWindow, String> {
    let set_up = || {
        let repository = TestRepository::new()?;
        repository.commit_file(FILE, &committed())?;
        repository.write(FILE, text)?;
        Ok::<_, io::Error>(repository)
    };
    let mut window = RepositoryWindow::open_changes_only(set_up().map_err(|error| error.to_string())?)?;
    window.git.shell.context.update(register_text_editor).map_err(|error| error.to_string())?;
    window.git.shell.context.update(install_key_bindings);
    let path = window.repo.path(FILE).to_string_lossy().into_owned();
    let outcome = window.run("file.open-file", &[("path", path.as_str())]);
    let shown = wait_document(&mut window, |state| state["changesComparedWith"] == json!("lastCommit"));
    if shown["changesComparedWith"] == json!("lastCommit") { Ok(window) } else { Err(format!("{outcome:?}, {shown}")) }
}

/// Returns the state of the active document among `documents`.
fn active_of(documents: &Value) -> Value {
    let all = documents.get("documents").and_then(Value::as_array);
    let active = all.and_then(|list| list.iter().find(|document| document.get("path") == documents.get("active")));
    active.and_then(|document| document.get("state")).cloned().unwrap_or_default()
}

/// Waits until the state of the active document satisfies `done`, and returns it.
fn wait_document(window: &mut RepositoryWindow, done: impl Fn(&Value) -> bool) -> Value {
    let context = window.git.shell.context.clone();
    let read = || active_of(&context.read(|app| StateRegistry::read(app, "shell.documents")).unwrap_or_default());
    window.wait_state("comparison.active", |_| done(&read()));
    read()
}

/// Returns the state of the active document.
fn document(window: &mut RepositoryWindow) -> Value {
    wait_document(window, |_| true)
}

/// Waits until the view is there and has its differences, and returns the state of the comparison in it.
fn wait_view(window: &mut RepositoryWindow) -> Value {
    window.wait_state("comparison.active", |state| state["differences"].is_array() && state["isComputing"] == json!(false))
}

/// Opens the view at `line` of the active document and waits for it.
///
/// # Errors
///
/// Returns what the command answered when no view opened.
fn peek(window: &mut RepositoryWindow, line: &str) -> Result<Value, String> {
    let outcome = window.run(PEEK, &[("line", line)]);
    let shown = wait_view(window);
    if shown["differences"].is_array() { Ok(shown) } else { Err(format!("{outcome:?}, {}", document(window)["peekDifference"])) }
}

/// Returns the line that the view stands below, or null without a view.
fn line_of_view(window: &mut RepositoryWindow) -> Value {
    document(window)["peekDifference"]["line"].clone()
}

/// Returns the titles of the open tabs.
fn titles(window: &mut RepositoryWindow) -> Vec<String> {
    document(window);
    let documents = window.git.state("shell.documents");
    let all = documents.get("documents").and_then(Value::as_array).cloned().unwrap_or_default();
    all.iter().filter_map(|document| document["title"].as_str().map(str::to_owned)).collect()
}

/// Returns the text of the status bar.
fn status(window: &mut RepositoryWindow) -> String {
    document(window);
    window.git.state("shell.status-bar").to_string()
}

/// Covers COMPARE-087, COMPARE-088 and COMPARE-100: Alt+F8 opens the comparison with the last commit below the line of the caret, at the change there, and the
/// commands of comparisons act on it.
#[test]
fn peek_difference_when_the_caret_is_in_a_changed_line_should_open_the_comparison_below_it() {
    // Arrange
    let mut window = editing(&changed()).expect("the file opens");
    window.run("edit.go-to-line", &[("line", "10")]);

    // Act
    window.press("alt-f8");

    // Assert
    let shown = wait_view(&mut window);
    let view = document(&mut window)["peekDifference"].clone();
    assert_eq!((view["line"].clone(), view["hasKeyboard"].clone(), view["title"].clone()), (json!(10), json!(true), json!("Diff - Cart.cs")), "{view}");
    assert_eq!((shown["differenceCount"].clone(), shown["currentDifference"].clone()), (json!(3), json!(0)));
    assert_eq!(shown["actions"], json!(["git.stage-difference", "git.undo-difference"]));
    assert!(window.is_drawn(VIEW) && window.is_drawn("comparison-upper-line"));
    assert!(!window.is_drawn("comparison-name-right") && !window.is_drawn("comparison-name-left"), "the names of the texts are left out");
    window.press("f8");
    assert_eq!(wait_view(&mut window)["currentDifference"], json!(1), "F8 goes on in the view");
}

/// Covers COMPARE-087: with a line the view opens there, also at a removed line, which lies between two lines, and at a line without a change it shows the next
/// one, or the last one when none follows.
#[test]
fn peek_difference_when_a_line_is_given_should_show_the_change_there_or_the_nearest_one() {
    for (line, difference) in [("10", 0), ("22", 1), ("31", 2), ("32", 2), ("1", 0), ("12", 1), ("40", 2)] {
        // Arrange
        let mut window = editing(&changed()).expect("the file opens");

        // Act
        let shown = peek(&mut window, line).expect("the view opens");

        // Assert
        assert_eq!(shown["currentDifference"], json!(difference), "line {line}");
        assert_eq!(line_of_view(&mut window).to_string(), line, "it stands below the line that was given");
    }
}

/// Covers COMPARE-087: Esc closes the view and gives the keyboard back to the document.
#[test]
fn peek_close_when_the_view_shows_a_comparison_should_give_the_keyboard_back() {
    // Arrange
    let mut window = editing(&changed()).expect("the file opens");
    peek(&mut window, "10").expect("the view opens");

    // Act
    window.press("escape");

    // Assert
    assert_eq!(document(&mut window)["peekDifference"], Value::Null);
    assert_eq!(window.wait_state("comparison.active", Value::is_null), Value::Null);
    assert!(!window.is_drawn(VIEW));
    window.type_text("x");
    assert_eq!(document(&mut window)["isModified"], json!(true), "typing goes to the document");
    assert!(!window.git.shell.is_enabled("editor.peek-close"));
}

/// Covers COMPARE-087 and COMPARE-100: the commands of comparisons act on the view only while it has the keyboard, which Shift+Esc moves.
#[test]
fn peek_switch_focus_when_the_view_shows_a_comparison_should_decide_what_comparison_commands_act_on() {
    // Arrange
    let mut window = editing(&changed()).expect("the file opens");
    peek(&mut window, "10").expect("the view opens");

    // Act
    window.run("editor.peek-switch-focus", &[]);

    // Assert
    assert_eq!(document(&mut window)["peekDifference"]["hasKeyboard"], json!(false));
    assert!(!window.git.shell.is_enabled("comparison.next-difference"));
    window.run("editor.peek-switch-focus", &[]);
    assert!(window.git.shell.is_enabled("comparison.next-difference"));
}

/// Covers COMPARE-087: Promote to Document puts the same comparison into a tab, with its caret, and closes the view.
#[test]
fn peek_promote_when_the_view_shows_a_comparison_should_put_it_into_a_tab() {
    // Arrange
    let mut window = editing(&changed()).expect("the file opens");
    peek(&mut window, "22").expect("the view opens");

    // Act
    window.press("ctrl-alt-home");

    // Assert
    let shown = wait_view(&mut window);
    assert_eq!(shown["currentDifference"], json!(1));
    assert_eq!(shown["actions"], json!(["git.stage-difference", "git.undo-difference"]));
    let titles = titles(&mut window);
    assert!(titles.iter().any(|title| title == "Diff - Cart.cs") && titles.len() == 2, "{titles:?}");
    assert!(window.is_drawn("comparison-name-right"), "a tab has the names of the texts");
    let path = window.repo.path(FILE).to_string_lossy().into_owned();
    window.run("window.activate-document", &[("path", path.as_str())]);
    window.run("file.open-file", &[("path", path.as_str())]);
    assert_eq!(document(&mut window)["peekDifference"], Value::Null, "the view is gone from the document");
}

/// Covers COMPARE-087: when the comparison is open in a tab already, promoting shows that one at the change of the view.
#[test]
fn peek_promote_when_the_comparison_has_a_tab_should_show_that_one() {
    // Arrange
    let mut window = editing(&changed()).expect("the file opens");
    let path = window.repo.path(FILE).to_string_lossy().into_owned();
    window.run("git.compare-with-unmodified", &[("path", path.as_str())]);
    wait_view(&mut window);
    window.run("file.open-file", &[("path", path.as_str())]);
    peek(&mut window, "22").expect("the view opens");

    // Act
    window.run("editor.peek-promote", &[]);

    // Assert
    assert_eq!(wait_view(&mut window)["currentDifference"], json!(1));
    assert_eq!(titles(&mut window).len(), 2);
}

/// Covers COMPARE-087 and PEEK-027: the view is 28 rows high at first and gets another height by command or with the mouse at its lower edge.
#[test]
fn peek_set_height_when_the_view_shows_a_comparison_should_change_its_rows() {
    // Arrange
    let mut window = editing(&changed()).expect("the file opens");
    peek(&mut window, "10").expect("the view opens");
    let first = document(&mut window)["peekDifference"]["rows"].clone();

    // Act
    window.run("editor.peek-set-height", &[("rows", "20")]);

    // Assert
    assert_eq!((first, document(&mut window)["peekDifference"]["rows"].clone()), (json!(28), json!(20)));
    window.run("editor.peek-set-height", &[("rows", "0")]);
    let least = document(&mut window)["peekDifference"]["rows"].as_u64().unwrap_or_default();
    assert!((4..20).contains(&least), "the least height leaves room for some rows of the texts: {least}");
    assert!(window.is_drawn("editor-embedded-edge") && window.is_drawn("editor-embedded-top-edge"));
}

/// Covers COMPARE-087 and COMPARE-047: the text at the right of the view is the document, so typing there edits it, and undoing in the document takes it back.
#[test]
fn typing_when_the_view_has_the_keyboard_should_edit_the_document() {
    // Arrange
    let mut window = editing(&changed()).expect("the file opens");
    peek(&mut window, "10").expect("the view opens");
    let text = |window: &mut RepositoryWindow| document(window)["text"].as_str().unwrap_or_default().to_owned();

    // Act
    window.type_text("new ");

    // Assert
    assert!(text(&mut window).contains("new line ten"), "{}", text(&mut window));
    window.run("editor.peek-switch-focus", &[]);
    window.run("edit.undo", &[]);
    assert!(!text(&mut window).contains("new line ten"));
    assert_eq!(line_of_view(&mut window), json!(10), "the view stays below its line");
}

/// Covers COMPARE-087: closing the document closes its view, and nothing keeps the document open.
#[test]
fn close_when_the_document_has_the_view_should_let_go_of_both() {
    // Arrange
    let mut window = editing(&changed()).expect("the file opens");
    peek(&mut window, "10").expect("the view opens");
    let documents = window.git.shell.documents.clone();
    let host = window.git.shell.context.read(|app| documents.read(app).active().map(|entry| entry.view().downgrade())).expect("the document is open");

    // Act
    window.run("file.close", &[]);

    // Assert
    window.wait_state("comparison.active", Value::is_null);
    assert!(titles(&mut window).is_empty());
    assert!(host.upgrade().is_none(), "the comparison held the document open");
}

/// Covers COMPARE-087 and COMPARE-051: the view follows the last commit, and says that there are no changes once none are left, without closing.
#[test]
fn commit_when_the_view_is_open_should_leave_it_open_without_changes() {
    // Arrange
    let mut window = editing(&changed()).expect("the file opens");
    peek(&mut window, "10").expect("the view opens");

    // Act
    window.repo.git(["commit", "--all", "--quiet", "--message", "All of it"]).expect("the changes are committed");
    window.run("git.refresh", &[]);

    // Assert
    let shown = window.wait_state("comparison.active", |state| state["differenceCount"] == json!(0));
    assert_eq!(shown["differenceCount"], json!(0));
    assert_eq!(document(&mut window)["peekDifference"]["changes"], json!("No changes"));
}

/// Covers COMPARE-087 and GITLINK-034: a file that is not in the last commit has no such view, and the status bar says why.
#[test]
fn peek_difference_when_the_file_has_the_marks_of_file_changes_should_say_why_not() {
    // Arrange
    let mut window = editing(&changed()).expect("the file opens");
    window.repo.write("New.cs", "new\n").expect("the file is written");
    window.run("git.refresh", &[]);
    let path = window.repo.path("New.cs").to_string_lossy().into_owned();
    window.run("file.open-file", &[("path", path.as_str())]);
    wait_document(&mut window, |state| state["changesComparedWith"] == json!("file"));

    // Act
    let outcome = window.run(PEEK, &[]);

    // Assert
    let CommandOutcome::Failed { message } = outcome else { panic!("no view can open: {outcome:?}") };
    assert!(message.contains("last commit"), "{message}");
    assert!(status(&mut window).contains(&message));
    assert_eq!(document(&mut window)["peekDifference"], Value::Null);
}

/// Covers COMPARE-087: the comparison is with the text as it is in the document, which can be unsaved, and closing the view leaves the file as it was.
#[test]
fn peek_difference_when_the_document_is_unsaved_should_compare_what_it_shows() {
    // Arrange
    let mut window = editing(&committed()).expect("the file opens");
    window.run("edit.go-to-line", &[("line", "5")]);
    window.type_text("more ");

    // Act
    window.press("alt-f8");

    // Assert
    let shown = wait_view(&mut window);
    assert_eq!(shown["differenceCount"], json!(1), "{shown}");
    assert_eq!(fs::read_to_string(window.repo.path(FILE)).unwrap_or_default(), committed());
}
