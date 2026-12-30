//! Behavior tests for the comparison that opens between the lines of a document, below a changed line (COMPARE-087, COMPARE-088, COMPARE-094, GITLINK-033).
//! They run the installed Git in repositories of their own.

use std::{fs, io, sync::Arc};

use gpui::{App, MouseButton, point, px};
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_editor::{NavigationOutline, StructureProvider, StructureRegion};
use rustide_editor_view::{LanguageSupport, register_language, register_text_editor};
use rustide_git::fixtures::TestRepository;
use rustide_testkit::link_folder;
use rustide_text::TextSnapshot;
use rustide_user_interface::{CommandDispatcher, Setting, SettingsRegistry, StateRegistry, StatusMessage, install_key_bindings};
use serde_json::{Value, json};

use crate::{
    agent_folders::{OUTSIDE_REFUSAL, end_of_command, path_in_repository, run_as_agent, window_above_the_solution},
    changes_window::modified,
    repository_window::RepositoryWindow,
};

/// The command.
const PEEK: &str = "git.peek-difference";

/// The file.
const FILE: &str = "Cart.cs";

/// A file in a folder that a link can take the place of.
const FILE_IN_LANE: &str = "Lane/Tapir.cs";

/// The room of the view between the lines of the document.
const VIEW: &str = "editor-embedded-box";

/// The setting, as the settings file has it.
const OPEN_FROM_MARGIN: Setting<String> = Setting { name: "comparison.open-from-margin", default: String::new(), description: "" };

/// The mark of line 10, the first one in the margin.
const MARK: &str = "editor-change-mark-0";

/// Returns the text that the last commit has of the file: forty numbered lines.
pub(crate) fn committed() -> String {
    (1..=40).map(|number| format!("line {number}")).chain([String::new()]).collect::<Vec<_>>().join("\n")
}

/// Returns the text of the file on disk: line 10 is changed, two lines are added after line 20, and line 30, which is line 32 there, is removed.
pub(crate) fn changed() -> String {
    let lines = (1..=40).filter(|number| *number != 30).map(|number| match number {
        10 => "line ten\n".to_owned(),
        20 => "line 20\nadded a\nadded b\n".to_owned(),
        _ => format!("line {number}\n"),
    });
    lines.collect()
}

/// Knows no type in any text, which is enough for an editor to have a navigation bar.
struct NoTypes;

impl StructureProvider for NoTypes {
    fn regions(&self, _snapshot: &TextSnapshot) -> Vec<StructureRegion> {
        Vec::new()
    }

    fn navigation_outline(&self, snapshot: &TextSnapshot) -> Option<NavigationOutline> {
        Some(NavigationOutline::new(Vec::new(), snapshot))
    }
}

/// Registers a language for the files that end in `.cs`, whose editors have a navigation bar.
fn register_language_with_navigation_bar(app: &mut App) {
    let language = LanguageSupport {
        can_handle: |path| path.extension().is_some_and(|extension| extension == "cs"),
        structure_provider: Some(Arc::new(NoTypes)),
        line_comment: None,
        classifier: None,
        language_service: None,
        indentation_provider: None,
        bracket_pairs: None,
        opening_brace_style: None,
        new_file_contents: None,
    };
    register_language(app, language);
}

/// Opens a repository whose last commit has [`committed`] and whose file holds `text`, and opens the file in the text editor.
///
/// # Errors
///
/// Returns why that could not be set up.
pub(crate) fn editing(text: &str) -> Result<RepositoryWindow, String> {
    editing_after(text, |_| {})
}

/// Does what [`editing`] does, after `prepare`.
///
/// # Errors
///
/// Returns why that could not be set up.
fn editing_after(text: &str, prepare: fn(&mut App)) -> Result<RepositoryWindow, String> {
    let set_up = || {
        let repository = TestRepository::new()?;
        repository.commit_file(FILE, &committed())?;
        repository.write(FILE, text)?;
        Ok::<_, io::Error>(repository)
    };
    let mut window = RepositoryWindow::open_changes_only(set_up().map_err(|error| error.to_string())?)?;
    window.git.shell.context.update(register_text_editor).map_err(|error| error.to_string())?;
    window.git.shell.context.update(install_key_bindings);
    window.git.shell.context.update(prepare);
    let path = window.repo.path(FILE).to_string_lossy().into_owned();
    let outcome = window.run("file.open-file", &[("path", path.as_str())]);
    let shown = wait_document(&mut window, |state| value_of(state, "changesComparedWith") == json!("lastCommit"));
    if value_of(&shown, "changesComparedWith") == json!("lastCommit") { Ok(window) } else { Err(format!("{outcome:?}, {shown}")) }
}

/// Returns the field `name` of `state`, or null without it.
fn value_of(state: &Value, name: &str) -> Value {
    state.get(name).cloned().unwrap_or_default()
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
    window.wait_state("comparison.active", |state| value_of(state, "differences").is_array() && value_of(state, "isComputing") == json!(false))
}

/// Opens the view at `line` of the active document and waits for it.
///
/// # Errors
///
/// Returns what the command answered when no view opened.
fn peek(window: &mut RepositoryWindow, line: &str) -> Result<Value, String> {
    let outcome = window.run(PEEK, &[("line", line)]);
    let shown = wait_view(window);
    if value_of(&shown, "differences").is_array() { Ok(shown) } else { Err(format!("{outcome:?}, {}", value_of(&document(window), "peekDifference"))) }
}

/// Returns the line that the view stands below, or null without a view.
fn line_of_view(window: &mut RepositoryWindow) -> Value {
    value_of(&value_of(&document(window), "peekDifference"), "line")
}

/// Returns the titles of the open tabs.
fn titles(window: &mut RepositoryWindow) -> Vec<String> {
    document(window);
    let documents = window.git.state("shell.documents");
    let all = documents.get("documents").and_then(Value::as_array).cloned().unwrap_or_default();
    all.iter().filter_map(|document| document.get("title")?.as_str().map(str::to_owned)).collect()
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

/// Covers COMPARE-092: the view between the lines has no overview margin, and the same comparison has one as a tab.
#[test]
fn peek_promote_when_the_view_shows_a_comparison_should_give_it_an_overview_margin() {
    // Arrange
    let mut window = editing(&changed()).expect("the file opens");
    let told = peek(&mut window, "22").expect("the view opens")["showsOverviewMargin"].clone();
    let is_drawn = window.is_drawn("comparison-overview");

    // Act
    window.run("editor.peek-promote", &[]);

    // Assert
    let in_tab = wait_view(&mut window);
    assert_eq!((told, is_drawn), (json!(false), false));
    assert_eq!((in_tab["showsOverviewMargin"].clone(), window.is_drawn("comparison-overview")), (json!(true), true));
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
    let text = |shown: &mut RepositoryWindow| document(shown)["text"].as_str().unwrap_or_default().to_owned();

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
    assert_eq!(titles(&mut window), Vec::<String>::new());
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

/// Returns the text of the last commit without line 3.
fn without_line_three() -> String {
    committed().replace("line 3\n", "")
}

/// Returns the line of the caret in the active document.
fn caret_line(window: &mut RepositoryWindow) -> Value {
    value_of(&value_of(&document(window), "caret"), "line")
}

/// Covers COMPARE-087 and COMPARE-088: a click on a mark opens the view below the line, and moves no caret in the document.
#[test]
fn click_when_it_is_on_a_change_mark_should_open_the_view_below_the_line() {
    // Arrange
    let mut window = editing(&changed()).expect("the file opens");

    // Act
    window.click_at(MARK);

    // Assert
    assert_eq!(wait_view(&mut window)["currentDifference"], json!(0));
    assert_eq!((line_of_view(&mut window), caret_line(&mut window)), (json!(10), json!(1)));
}

/// Covers COMPARE-087: the view has no navigation bar of its own, in either mode, so the only one is that of the document, and the comparison has one again as
/// a tab.
#[test]
fn peek_difference_when_the_view_is_open_should_draw_no_navigation_bar_in_it() {
    // Arrange
    let mut window = editing_after(&changed(), register_language_with_navigation_bar).expect("the file opens");
    let of_document = window.bounds("navigation-bar");

    // Act
    peek(&mut window, "10").expect("the view opens");
    let in_view = window.bounds("navigation-bar");
    window.run("comparison.set-view-mode", &[("mode", "sideBySide")]);
    wait_view(&mut window);
    let side_by_side = window.bounds("navigation-bar");
    window.run("editor.peek-promote", &[]);
    wait_view(&mut window);
    let in_tab = window.bounds("navigation-bar");

    // Assert
    assert_eq!((in_view, side_by_side), (of_document, of_document));
    assert!(in_tab.top() > of_document.top(), "below the upper line of the comparison: {in_tab:?}, {of_document:?}");
}

/// Covers COMPARE-087: the bar of the mark runs on beside the view, over its whole height, and not below a line without a mark.
#[test]
fn peek_difference_when_the_line_has_a_mark_should_draw_its_bar_beside_the_view() {
    for (line, is_marked) in [("10", true), ("2", false)] {
        // Arrange
        let mut window = editing(&changed()).expect("the file opens");

        // Act
        peek(&mut window, line).expect("the view opens");

        // Assert
        let view = window.bounds(VIEW);
        let marks = ["editor-change-mark-0", "editor-change-mark-1", "editor-change-mark-2", "editor-change-mark-3"];
        let drawn: Vec<_> = marks.into_iter().filter(|mark| window.is_drawn(mark)).collect();
        let is_beside = drawn.into_iter().any(|mark| {
            let bar = window.bounds(mark);
            bar.right() <= view.left() && bar.top() <= view.top() && bar.bottom() >= view.bottom() && bar.size.height >= view.size.height
        });
        assert_eq!(is_beside, is_marked, "line {line}");
    }
}

/// Covers COMPARE-087, COMPARE-100 and COMPARE-108: the buttons that name lines work with the mouse once the view has the keyboard, which the first press gives
/// it, and undoing asks first.
#[test]
fn click_when_it_is_on_a_button_of_the_upper_line_should_undo_the_lines() {
    // Arrange
    let mut window = editing(&changed()).expect("the file opens");
    peek(&mut window, "10").expect("the view opens");
    window.run("editor.peek-switch-focus", &[]);
    window.click_at("comparison-changes");
    let has_keyboard = document(&mut window)["peekDifference"]["hasKeyboard"].clone();
    let buttons = window.bounds("comparison-line-actions");

    // Act
    window.press_at(point(buttons.right() - px(8.0), buttons.center().y), MouseButton::Left, 1);
    let asked = (window.question()["kind"].clone(), window.git.state("comparison.active")["differenceCount"].clone());
    window.answer("undo");

    // Assert
    assert_eq!(has_keyboard, json!(true));
    assert_eq!(asked, (json!("git.undo-difference"), json!(3)));
    let shown = window.wait_state("comparison.active", |state| state["differenceCount"] == json!(2));
    assert_eq!(shown["differenceCount"], json!(2));
    assert_eq!(caret_line(&mut window), json!(1), "the caret of the document stays");
}

/// Covers COMPARE-087: a mark of removed lines lies between two lines, and the view opens below the upper one. Lines removed from the start have only the
/// first line of the text.
#[test]
fn click_when_the_mark_stands_for_removed_lines_should_open_the_view_below_the_line_above() {
    for (text, line) in [(without_line_three(), 2), (committed().replacen("line 1\n", "", 1), 1)] {
        // Arrange
        let mut window = editing(&text).expect("the file opens");

        // Act
        window.click_at(MARK);

        // Assert
        let shown = wait_view(&mut window);
        assert_eq!(shown["differences"][0]["kind"], json!("removed"), "{shown}");
        assert_eq!(line_of_view(&mut window), json!(line));
    }
}

/// Covers COMPARE-088 and COMPARE-094: the setting says whether one click, two or none open the view, and is followed at once.
#[test]
fn click_when_the_setting_wants_two_or_none_should_open_nothing_with_one() {
    // Arrange
    let mut window = editing(&changed()).expect("the file opens");
    let open = |shown: &mut RepositoryWindow, setting: &str, clicks: usize| {
        shown.git.shell.context.update(|app| SettingsRegistry::set(app, &OPEN_FROM_MARGIN, setting.to_owned()));
        let place = shown.bounds(MARK).center();
        for click in 1..=clicks {
            shown.press_at(place, MouseButton::Left, click);
        }
        let is_open = clicks == 2 && setting == "doubleClick" && wait_view(shown)["differences"].is_array();
        is_open || document(shown)["peekDifference"] != Value::Null
    };

    // Act
    let opened = [open(&mut window, "off", 1), open(&mut window, "off", 2), open(&mut window, "doubleClick", 1), open(&mut window, "doubleClick", 2)];

    // Assert
    assert_eq!(opened, [false, false, false, true]);
    assert_eq!(line_of_view(&mut window), json!(10));
}

/// Covers COMPARE-087: a second mark moves the view that is open, with its height, and gives it the keyboard again.
#[test]
fn click_when_the_view_is_open_should_move_it_to_the_other_mark() {
    // Arrange
    let mut window = editing(&changed()).expect("the file opens");
    peek(&mut window, "22").expect("the view opens");
    window.run("editor.peek-set-height", &[("rows", "12")]);
    window.run("editor.peek-switch-focus", &[]);

    // Act
    window.click_at(MARK);

    // Assert
    window.wait_state("comparison.active", |state| state["currentDifference"] == json!(0));
    let view = document(&mut window)["peekDifference"].clone();
    assert_eq!((view["line"].clone(), view["rows"].clone(), view["hasKeyboard"].clone()), (json!(10), json!(12), json!(true)), "{view}");
}

/// Covers COMPARE-087 and GITLINK-034: a mark of "File changes" opens nothing.
#[test]
fn click_when_the_mark_is_of_file_changes_should_open_nothing() {
    // Arrange
    let mut window = editing(&changed()).expect("the file opens");
    window.repo.write("New.cs", "new\n").expect("the file is written");
    window.run("git.refresh", &[]);
    let path = window.repo.path("New.cs").to_string_lossy().into_owned();
    window.run("file.open-file", &[("path", path.as_str())]);
    window.type_text("more ");
    wait_document(&mut window, |state| state["changesComparedWith"] == json!("file") && state["changeMarks"] != json!([]));

    // Act
    window.click_at(MARK);

    // Assert
    assert_eq!(document(&mut window)["peekDifference"], Value::Null);
}

/// Covers COMPARE-087 and EDCTX-001: the context menu of a changed line has the command, and that of another line has not.
#[test]
fn context_menu_when_the_caret_is_in_a_changed_line_should_offer_the_view() {
    // Arrange
    let mut window = editing(&changed()).expect("the file opens");
    let is_offered = |shown: &mut RepositoryWindow, line: &str| {
        shown.run("edit.go-to-line", &[("line", line)]);
        document(shown)["contextMenu"].as_array().is_some_and(|rows| rows.iter().any(|row| row["command"] == json!(PEEK) && row["isEnabled"] == json!(true)))
    };

    // Act
    let offered = ["1", "10", "21", "31"].map(|line| is_offered(&mut window, line));

    // Assert
    assert_eq!(offered, [false, true, true, true]);
}

/// Covers COMPARE-087: the buttons of the upper line name the lines of the difference that F8 goes to.
#[test]
fn next_difference_when_the_view_is_open_should_name_its_lines_in_the_upper_line() {
    // Arrange
    let mut window = editing(&changed()).expect("the file opens");
    peek(&mut window, "10").expect("the view opens");
    let first = document(&mut window)["peekDifference"]["lineActions"].clone();

    // Act
    window.press("f8");

    // Assert
    assert_eq!(first, json!(["Stage Line 10", "Undo Line 10"]));
    assert_eq!(document(&mut window)["peekDifference"]["lineActions"], json!(["Stage Lines 21-22", "Undo Lines 21-22"]));
    assert!(window.is_drawn("comparison-line-actions"));
}

/// Covers COMPARE-087 and COMPARE-108: undoing the difference asks and then puts the lines of the last commit back, in the document, and the next difference
/// is named then.
#[test]
fn undo_difference_when_run_in_the_view_should_change_the_document_and_name_the_next_lines() {
    // Arrange
    let mut window = editing(&changed()).expect("the file opens");
    peek(&mut window, "10").expect("the view opens");

    // Act
    window.run("git.undo-difference", &[]);
    let label = window.question()["answers"][0]["label"].clone();
    window.answer("undo");

    // Assert
    assert_eq!(label, json!("Undo Change"), "the line is all of the difference");
    window.wait_state("comparison.active", |state| state["differenceCount"] == json!(2));
    let state = document(&mut window);
    assert!(!state["text"].as_str().unwrap_or_default().contains("line ten"));
    assert_eq!(state["peekDifference"]["lineActions"], json!(["Stage Lines 21-22", "Undo Lines 21-22"]));
}

/// Covers COMPARE-087: without a difference nothing is offered, and a tab has no buttons that name lines.
#[test]
fn line_actions_when_there_is_no_difference_or_the_comparison_is_in_a_tab_should_not_be_there() {
    // Arrange
    let mut window = editing(&committed()).expect("the file opens");
    peek(&mut window, "10").expect("the view opens");
    let without_changes = document(&mut window)["peekDifference"]["lineActions"].clone();

    // Act
    window.type_text("x");
    let with_one = wait_document(&mut window, |state| state["peekDifference"]["lineActions"] != json!([]))["peekDifference"]["lineActions"].clone();
    window.run("editor.peek-promote", &[]);
    wait_view(&mut window);

    // Assert
    assert_eq!((without_changes, with_one), (json!([]), json!(["Stage Line 10", "Undo Line 10"])));
    assert!(!window.is_drawn("comparison-line-actions"));
}

/// Covers COMPARE-087: a document that is saved under another path has other changes, so its view closes.
#[test]
fn save_as_when_the_view_is_open_should_close_it() {
    // Arrange
    let mut window = editing(&changed()).expect("the file opens");
    peek(&mut window, "10").expect("the view opens");
    let other = window.repo.path("Other.cs").to_string_lossy().into_owned();

    // Act
    let outcome = window.run("file.save-as", &[]);
    window.git.shell.context.simulate_new_path_selection(|_| Some(other.into()));

    // Assert
    let state = wait_document(&mut window, |state| state["peekDifference"].is_null() && state["path"].as_str().is_some_and(|path| path.ends_with("Other.cs")));
    assert_eq!(state["peekDifference"], Value::Null, "{outcome:?}");
    assert!(state["path"].as_str().is_some_and(|path| path.ends_with("Other.cs")), "{outcome:?}");
}

/// Covers COMPARE-087: a document that is closed before the version of the last commit was read gets no view, and the status bar says why.
#[test]
fn close_when_the_version_is_still_being_read_should_open_nothing() {
    // Arrange
    let mut window = editing(&changed()).expect("the file opens");
    let context = window.git.shell.context.clone();
    let arguments = CommandArguments::default().with("line", "10");

    // Act
    let outcomes = window.git.shell.context.update(|app| {
        [CommandDispatcher::run(CommandId::new(PEEK), &arguments, app), CommandDispatcher::run(CommandId::new("file.close"), &CommandArguments::default(), app)]
    });

    // Assert
    let is_said = || context.read(|app| StateRegistry::read(app, "shell.status-bar")).unwrap_or_default().to_string().contains("closed or renamed");
    window.wait_state("comparison.active", |_| is_said());
    assert!(is_said(), "{outcomes:?}, {}", status(&mut window));
    assert_eq!(titles(&mut window), Vec::<String>::new());
}

/// Covers COMPARE-087: a path that is not open and a line that is no number open nothing, and the answer says why.
#[test]
fn peek_difference_when_there_is_no_such_place_should_fail() {
    // Arrange
    let mut window = editing(&changed()).expect("the file opens");
    let other = window.repo.path("Missing.cs").to_string_lossy().into_owned();

    for arguments in [[("path", other.as_str())], [("line", "0")], [("line", "ten")]] {
        // Act
        let outcome = window.run(PEEK, &arguments);

        // Assert
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{arguments:?}: {outcome:?}");
        assert_eq!(document(&mut window)["peekDifference"], Value::Null);
    }
}

/// Covers COMPARE-104 and COMPARE-105: an agent opens, resizes and closes the view of a file in its folders as a person does, and reads that both operations
/// have finished.
#[test]
fn peek_difference_when_an_agent_runs_it_in_its_folders_should_open_the_view() {
    // Arrange
    let mut window = editing(&changed()).expect("the file opens");
    let path = window.repo.path(FILE).to_string_lossy().into_owned();

    // Act
    let outcome = run_as_agent(&window.git.shell, None, &[], PEEK, &[("path", path.as_str()), ("line", "10")]);
    wait_view(&mut window);
    let shown = state_for_agent(&window, "peekDifference");
    let closed = run_as_agent(&window.git.shell, None, &[], "editor.peek-close", &[]);

    // Assert
    let ended = [&outcome, &closed].map(|answer| end_of_command(&window.git.shell, answer));
    assert_eq!(ended, [("finished".to_owned(), None), ("finished".to_owned(), None)], "{outcome:?}, {closed:?}");
    assert_eq!((shown["line"].clone(), shown["lineActions"][0].clone()), (json!(10), json!("Stage Line 10")), "{shown}");
}

/// Covers COMPARE-087 and COMPARE-105: when no view opens, the operation of the agent has failed with the sentence of the status bar. Of a file behind a link
/// that leads outside that is the sentence of a file outside, whether or not it is open or there.
#[test]
fn peek_difference_when_nothing_opens_should_tell_the_agent_why_its_operation_failed() {
    let not_open = "is not open";
    let cases = [
        ("a file that is not open", "Lane/Other.cs", false, not_open),
        ("a file behind a link", FILE_IN_LANE, true, OUTSIDE_REFUSAL),
        ("a file behind a link that is not open", "Lane/Other.cs", true, OUTSIDE_REFUSAL),
        ("a file behind a link that is not there", "Lane/Gone.cs", true, OUTSIDE_REFUSAL),
    ];
    for (case, named, is_led_outside, said) in cases {
        // Arrange
        let mut window = editing(&changed()).expect("the file opens");
        window.repo.commit_file(FILE_IN_LANE, &committed()).expect("the file can be committed");
        window.repo.write(FILE_IN_LANE, &changed()).expect("the file can be written");
        window.git.shell.refresh();
        window.git.shell.finish_reading();
        window.run("file.open-file", &[("path", &window.repo.path(FILE_IN_LANE).to_string_lossy())]);
        wait_document(&mut window, |state| value_of(state, "changesComparedWith") == json!("lastCommit"));
        let outside = tempfile::tempdir().expect("a folder can be made");
        fs::write(outside.path().join("Other.cs"), changed()).expect("the file can be written");
        if is_led_outside {
            fs::remove_dir_all(window.repo.path("Lane")).expect("the folder is there");
            link_folder(outside.path(), &window.repo.path("Lane")).expect("a link can be made");
        }
        let path = window.repo.path(named).to_string_lossy().into_owned();

        // Act
        let outcome = run_as_agent(&window.git.shell, None, &[], PEEK, &[("path", path.as_str()), ("line", "10")]);

        // Assert
        let (status, message) = end_of_command(&window.git.shell, &outcome);
        let shown = window.git.shell.context.read(StatusMessage::text).to_string();
        assert!(shown.contains(said), "{case}: {shown}");
        assert_eq!((status.as_str(), message), ("failed", Some(shown)), "{case}: {outcome:?}");
        assert_eq!(document(&mut window)["peekDifference"], Value::Null, "{case}");
    }
}

/// Covers COMPARE-105 and MCPOPTIONS-062: about a file outside its folders an agent learns only that it is outside, whether it is open or not, and nothing is
/// read.
#[test]
fn peek_difference_when_an_agent_names_a_file_outside_its_folders_should_refuse_and_read_nothing() {
    // Arrange
    let changes = window_above_the_solution(vec![modified("Other/outside.txt")]);

    // Act
    let outcome = run_as_agent(&changes.git.shell, None, &[], PEEK, &[("path", &path_in_repository("Other/outside.txt")), ("line", "0")]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Failed { message: OUTSIDE_REFUSAL.to_owned() });
    assert_eq!(changes.git.shell.reader.committed_file_reads().len(), 0);
}

/// Covers COMPARE-105: a view that a person opened on a file outside the agent's folders is withheld from the agent, and the commands of the view refuse with
/// the sentence for such files.
#[test]
fn peek_commands_when_the_view_is_closed_to_the_agent_should_refuse() {
    // Arrange
    let mut window = editing(&changed()).expect("the file opens");
    peek(&mut window, "10").expect("the view opens");
    let elsewhere = window.repo.path("elsewhere");
    fs::create_dir_all(&elsewhere).expect("the folder is made");
    window.git.shell.open_solution(&elsewhere);
    window.git.shell.finish_reading();
    assert_eq!(line_of_view(&mut window), json!(10), "the view is open for the person");

    for command in ["editor.peek-close", "editor.peek-promote", "editor.peek-switch-focus", "editor.peek-set-height"] {
        // Act
        let outcome = run_as_agent(&window.git.shell, None, &[], command, &[("rows", "12")]);

        // Assert
        assert_eq!(outcome, CommandOutcome::Failed { message: OUTSIDE_REFUSAL.to_owned() }, "{command}");
    }
    assert_eq!(state_for_agent(&window, "peekDifference"), json!({ "withheld": true }));
    assert_eq!(document(&mut window)["peekDifference"]["rows"], json!(28), "nothing changed");
}

/// Returns the field `name` of the state of the active document as an agent reads it.
fn state_for_agent(window: &RepositoryWindow, name: &str) -> Value {
    let read = |app: &mut App| StateRegistry::read(app, "shell.documents").unwrap_or_default();
    let context = window.git.shell.context.clone();
    let documents = context.update(|app| CommandDispatcher::run_for(app, CommandOrigin::Agent(None), read));
    value_of(&active_of(&documents), name)
}
