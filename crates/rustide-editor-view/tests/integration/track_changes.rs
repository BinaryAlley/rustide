//! Integration tests for the setting that switches the marks of changed lines (EDITOR-007, OPTEDITOR-001).

use std::sync::Arc;

use rustide_text::{TextSnapshot, TextVersion};
use rustide_user_interface::{ChangeMarkProvider, ChangeMarks, ChangeMarksReading, fixtures::FakeChangeMarkProvider, line_changes};
use serde_json::{Value, json};

use crate::{editor_fixture::EditorFixture, text_surface_shell::SurfaceShell};

/// Whether changed lines are marked.
const TRACK_CHANGES: &str = "editor.track-changes";

/// Returns the change marks of the active document, as automation reads them.
fn marks(fixture: &EditorFixture) -> Vec<Value> {
    fixture.state().get("changeMarks").and_then(Value::as_array).cloned().unwrap_or_default()
}

/// Replaces the text from `anchor` to `head` with `text`, and lets the marks follow.
pub(crate) fn replace(shell: &mut SurfaceShell, anchor: usize, head: usize, text: &str) {
    shell.run("editor.set-selection", &[("anchor", &anchor.to_string()), ("head", &head.to_string())]);
    shell.run("editor.insert-text", &[("text", text)]);
    shell.fixture.settle();
    shell.draw();
}

/// Gives the setting `name` the value `value`, lets the marks follow, and draws what came of it.
pub(crate) fn choose(shell: &mut SurfaceShell, name: &'static str, value: bool) {
    shell.fixture.choose_setting(name, json!(value));
    shell.fixture.settle();
    shell.draw();
}

/// Returns how many change marks are painted left and right of the middle of the window: in the margin, and in the scroll bar.
pub(crate) fn painted_marks(shell: &mut SurfaceShell) -> (usize, usize) {
    let middle = shell.window.update(|window, _| f32::from(window.viewport_size().width) * window.scale_factor()) / 2.0;
    let mut marks = shell.painted(|colors| colors.change_mark);
    marks.extend(shell.painted(|colors| colors.change_mark_saved));
    let in_margin = marks.iter().filter(|quad| quad.bounds.left().as_f32() < middle).count();
    (in_margin, marks.len() - in_margin)
}

/// Covers EDITOR-007: without the setting there are no marks, in the margin, in the scroll bar and in the state, and with it there are those of the same
/// comparison as before, with what was saved in between.
#[test]
fn track_changes_when_changed_should_take_the_marks_away_and_bring_them_back_as_if_it_had_been_on() {
    // Arrange
    let mut shell = SurfaceShell::new("Note.txt", "one\ntwo\nthree\n").expect("the document opens");
    replace(&mut shell, 0, 3, "ONE");
    let before = (marks(&shell.fixture), painted_marks(&mut shell));

    // Act
    choose(&mut shell, TRACK_CHANGES, false);
    let without = (marks(&shell.fixture), painted_marks(&mut shell));
    shell.run("file.save", &[]);
    replace(&mut shell, 8, 13, "THREE");
    let edited_without = (marks(&shell.fixture), painted_marks(&mut shell));
    choose(&mut shell, TRACK_CHANGES, true);

    // Assert
    let mark = |line: u64, is_saved: bool| json!({ "kind": "changed", "startLine": line, "endLine": line, "isSaved": is_saved });
    assert_eq!(before.0, [mark(1, false)]);
    assert!(before.1.0 > 0 && before.1.1 > 0, "{before:?}");
    assert_eq!([without, edited_without], [(Vec::new(), (0, 0)), (Vec::new(), (0, 0))]);
    assert_eq!(marks(&shell.fixture), [mark(1, true), mark(3, false)], "the first change was saved while nothing was marked");
}

/// Covers EDITOR-007 and EDITOR-135: without the setting nothing is asked of what knows the last commit, whatever changes, and the tracking mode still holds
/// when the setting is back on.
#[test]
fn track_changes_when_off_should_ask_no_provider() {
    // Arrange
    let mut shell = SurfaceShell::new("Note.txt", "a\nb\n").expect("the document opens");
    choose(&mut shell, TRACK_CHANGES, false);
    let provider = Arc::new(FakeChangeMarkProvider::default());
    provider.set_answer(|_, snapshot| {
        let committed = TextSnapshot::new("a\n", TextVersion::default());
        ChangeMarksReading::Marks { version: snapshot.version(), changes: line_changes(&committed, snapshot) }
    });
    let fake = Arc::clone(&provider);
    let registered: Arc<dyn ChangeMarkProvider> = fake;

    // Act
    shell.fixture.context.update(|app| ChangeMarks::register_provider(app, registered));
    shell.fixture.settle();
    replace(&mut shell, 0, 0, "x");
    shell.fixture.context.update(ChangeMarks::mark_changed);
    shell.run("file.save", &[]);
    shell.fixture.choose_setting("editor.change-tracking-mode", json!("file"));
    shell.fixture.settle();
    let calls_without = provider.calls().len();
    let marks_without = marks(&shell.fixture);
    shell.fixture.choose_setting("editor.change-tracking-mode", json!("git"));
    choose(&mut shell, TRACK_CHANGES, true);

    // Assert
    assert_eq!((calls_without, marks_without), (0, Vec::new()));
    assert!(!provider.calls().is_empty() && !marks(&shell.fixture).is_empty());
    assert_eq!(shell.fixture.state().get("changesComparedWith"), Some(&json!("lastCommit")));
}
