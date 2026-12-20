//! Integration tests for the change marks of the text editor (EDITOR-007, EDITOR-008, EDITOR-133 to EDITOR-135, GITLINK-030 to GITLINK-034).

use std::{sync::Arc, time::Duration};

use rustide_text::{TextSnapshot, TextVersion};
use rustide_theme::Theme;
use rustide_user_interface::{
    ChangeMarkProvider, ChangeMarks, ChangeMarksReading, MAXIMUM_CHANGE_MARK_BYTES, fixtures::FakeChangeMarkProvider, line_changes, to_color,
};
use serde_json::{Value, json};

use crate::{
    editor_fixture::EditorFixture,
    text_surface_shell::{ColorOf, SurfaceShell},
};

/// Returns the change marks of the active document, as automation reads them.
fn marks(fixture: &EditorFixture) -> Vec<Value> {
    fixture.state().get("changeMarks").and_then(Value::as_array).cloned().unwrap_or_default()
}

/// Returns the field `name` of the active document's state as a string.
fn text_field(fixture: &EditorFixture, name: &str) -> String {
    fixture.state().get(name).and_then(Value::as_str).unwrap_or_default().to_owned()
}

/// Returns the setting of the change tracking mode.
fn mode(fixture: &EditorFixture) -> String {
    text_field(fixture, "changeTrackingMode")
}

/// Returns what the marks are compared with.
fn compared_with(fixture: &EditorFixture) -> String {
    text_field(fixture, "changesComparedWith")
}

/// Registers `provider` as the one that answers for open files, and lets the editors ask it.
fn register(fixture: &EditorFixture, provider: &Arc<FakeChangeMarkProvider>) {
    let fake = Arc::clone(provider);
    let registered: Arc<dyn ChangeMarkProvider> = fake;
    fixture.context.update(|app| ChangeMarks::register_provider(app, registered));
    fixture.settle();
}

/// Registers a fake provider that compares every text with `committed_text` as a real Git provider would, and returns it.
fn register_committed(fixture: &EditorFixture, committed_text: &str) -> Arc<FakeChangeMarkProvider> {
    let provider = Arc::new(FakeChangeMarkProvider::default());
    let committed_text = committed_text.to_owned();
    provider.set_answer(move |_, snapshot| {
        let committed = TextSnapshot::new(&committed_text, TextVersion::default());
        ChangeMarksReading::Marks { version: snapshot.version(), changes: line_changes(&committed, snapshot) }
    });
    register(fixture, &provider);
    provider
}

/// Selects the text from `anchor` to `head` and lets the marks follow.
fn select(fixture: &EditorFixture, anchor: usize, head: usize) {
    fixture.run("editor.set-selection", &[("anchor", &anchor.to_string()), ("head", &head.to_string())]);
}

/// Replaces the selected text with `text` and lets the marks follow.
fn replace(fixture: &EditorFixture, anchor: usize, head: usize, text: &str) {
    select(fixture, anchor, head);
    fixture.run("editor.insert-text", &[("text", text)]);
    fixture.settle();
}

/// Saves the active document and lets the marks follow.
fn save(fixture: &EditorFixture) {
    assert_eq!(fixture.run("file.save", &[]), rustide_commands::CommandOutcome::Completed);
    fixture.settle();
}

/// Covers EDITOR-007, EDITOR-008, EDITOR-134 and EDITOR-135: without a committed version the file is compared with the file as it was opened, the state
/// says so, unsaved changes are hollow and saved ones filled, and a line put back as it was opened has no mark.
#[test]
fn change_marks_when_no_committed_version_should_compare_with_the_opened_file_and_follow_saving() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("Note.txt", "one\ntwo\nthree\n").expect("the file opens");

    // Act
    replace(&fixture, 4, 7, "TWO");
    let while_unsaved = (marks(&fixture), compared_with(&fixture));
    save(&fixture);
    let while_saved = marks(&fixture);
    replace(&fixture, 4, 7, "two");

    // Assert
    assert_eq!(mode(&fixture), "git", "the default stays git (EDITOR-135)");
    assert_eq!(while_unsaved, (vec![changed(2, 2, false)], "file".to_owned()));
    assert_eq!(while_saved, vec![changed(2, 2, true)]);
    assert_eq!(marks(&fixture), Vec::<Value>::new(), "a line put back as it was opened has no mark");
}

/// Covers EDITOR-133 and GITLINK-031: with a committed version the marks compare with the last commit, the state says so, and a line set back to its
/// committed text has no mark, also while unsaved.
#[test]
fn change_marks_when_a_provider_gives_marks_should_compare_with_the_last_commit() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    register_committed(&fixture, "a\nb\nc\n");
    fixture.open("Note.txt", "a\nb\nc\n").expect("the file opens");
    let clean = (marks(&fixture), compared_with(&fixture));

    // Act
    replace(&fixture, 2, 3, "B");
    let while_unsaved = marks(&fixture);
    save(&fixture);
    let while_saved = marks(&fixture);
    replace(&fixture, 2, 3, "b");

    // Assert
    assert_eq!(clean, (Vec::new(), "lastCommit".to_owned()));
    assert_eq!(while_unsaved, vec![changed(2, 2, false)]);
    assert_eq!(while_saved, vec![changed(2, 2, true)]);
    assert_eq!(marks(&fixture), Vec::<Value>::new(), "the line equals the last commit again, also while unsaved");
}

/// Covers EDITOR-133 and GITLINK-031: added lines are their own kind, and lines deleted since the last commit are a deletion before the line that follows.
#[test]
fn change_marks_when_lines_are_added_or_deleted_should_show_their_kinds() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    register_committed(&fixture, "a\nb\nc\n");
    fixture.open("Note.txt", "a\nb\nc\n").expect("the file opens");

    // Act
    replace(&fixture, 0, 0, "new\n");
    let after_add = marks(&fixture);
    fixture.run("edit.undo", &[]);
    fixture.settle();
    select(&fixture, 2, 4);
    fixture.run("edit.delete", &[]);
    fixture.settle();
    let after_delete = marks(&fixture);

    // Assert
    assert_eq!(after_add, vec![added(1, 1, false)]);
    assert_eq!(after_delete, vec![deleted(2, false)]);
}

/// Covers EDITOR-133: where deleted lines meet changed ones, the lines count as changed and no deletion is shown.
#[test]
fn change_marks_when_deleted_lines_meet_changed_ones_should_count_them_as_changed() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    register_committed(&fixture, "a\nb");
    fixture.open("Note.txt", "a\nb").expect("the file opens");

    // Act
    replace(&fixture, 0, 3, "x");
    let found = marks(&fixture);

    // Assert
    assert_eq!(found, vec![changed(1, 1, false)]);
}

/// Covers EDITOR-134: a provider that says the file has no committed version makes the editor show the marks of "File changes" again.
#[test]
fn change_marks_when_the_provider_says_no_committed_version_should_fall_back_to_file_changes() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let provider = Arc::new(FakeChangeMarkProvider::default());
    register(&fixture, &provider);
    fixture.open("Note.txt", "a\nb\n").expect("the file opens");

    // Act
    replace(&fixture, 0, 0, "new\n");

    // Assert
    assert_eq!(compared_with(&fixture), "file");
    assert_eq!(marks(&fixture), vec![changed(1, 1, false)], "an added line of a file with no committed version is a changed line of File changes");
    assert_eq!(provider.calls().len(), 1, "the text did not change since the provider answered, and no committed version can appear without telling");
}

/// Covers EDITOR-134: when the file gets a committed version, or loses it, the marks change by themselves.
#[test]
fn change_marks_when_a_committed_version_appears_or_goes_should_change_by_themselves() {
    // Arrange: the file has no committed version, and an added line is marked as a change of "File changes".
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let provider = Arc::new(FakeChangeMarkProvider::default());
    register(&fixture, &provider);
    fixture.open("Note.txt", "a\nb\n").expect("the file opens");
    replace(&fixture, 0, 0, "new\n");
    let before = (compared_with(&fixture), marks(&fixture));

    // Act: the file gets a committed version without the added line.
    provider.set_answer(|_, snapshot| {
        let committed = TextSnapshot::new("a\nb\n", TextVersion::default());
        ChangeMarksReading::Marks { version: snapshot.version(), changes: line_changes(&committed, snapshot) }
    });
    fixture.context.update(ChangeMarks::mark_changed);
    fixture.settle();
    let with_commit = (compared_with(&fixture), marks(&fixture));

    // Act: the file loses its committed version again.
    provider.set_reading(ChangeMarksReading::NoCommittedVersion);
    fixture.context.update(ChangeMarks::mark_changed);
    fixture.settle();
    let without_commit = (compared_with(&fixture), marks(&fixture));

    // Assert
    assert_eq!(before, ("file".to_owned(), vec![changed(1, 1, false)]));
    assert_eq!(with_commit, ("lastCommit".to_owned(), vec![added(1, 1, false)]));
    assert_eq!(without_commit, ("file".to_owned(), vec![changed(1, 1, false)]));
}

/// Covers EDITOR-007, EDITOR-134 and EDITOR-135: the setting "file" compares every file with the file as it was opened and never asks the provider, and
/// switching back asks the provider and compares with the last commit.
#[test]
fn change_marks_when_the_mode_is_file_should_not_ask_the_provider_and_switch_back_at_once() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let provider = register_committed(&fixture, "a\nb\n");
    fixture.choose_setting("editor.change-tracking-mode", json!("file"));
    fixture.open("Note.txt", "a\nb\n").expect("the file opens");

    // Act
    replace(&fixture, 0, 0, "new\n");
    let in_file_mode = (mode(&fixture), compared_with(&fixture), marks(&fixture), provider.calls().len());
    fixture.choose_setting("editor.change-tracking-mode", json!("git"));
    fixture.settle();

    // Assert
    assert_eq!(in_file_mode, ("file".to_owned(), "file".to_owned(), vec![changed(1, 1, false)], 0));
    assert_eq!((mode(&fixture), compared_with(&fixture), marks(&fixture)), ("git".to_owned(), "lastCommit".to_owned(), vec![added(1, 1, false)]));
    assert_eq!(provider.calls().len(), 1, "switching to git asks the provider once for the current text");
}

/// Covers GITLINK-002 and AGENTS.md rule 25: marks a provider computed for another version are dropped, and an announcement that what it compares with
/// changed makes the editor drop its old marks and ask again.
#[test]
fn change_marks_when_the_version_is_another_or_a_branch_switch_is_announced_should_drop_old_marks() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let provider = register_committed(&fixture, "a\nb\n");
    fixture.open("Note.txt", "a\nb\n").expect("the file opens");
    replace(&fixture, 2, 3, "B");
    let before_switch = marks(&fixture);

    // Act
    let wrong = Arc::new(FakeChangeMarkProvider::default());
    wrong.set_reading(ChangeMarksReading::Marks { version: TextVersion::new(u64::MAX), changes: Vec::new() });
    register(&fixture, &wrong);
    let after_wrong_version = marks(&fixture);
    register(&fixture, &provider);
    fixture.context.update(ChangeMarks::mark_changed);
    fixture.settle();

    // Assert
    assert_eq!(before_switch, vec![changed(2, 2, false)]);
    assert_eq!(after_wrong_version, Vec::<Value>::new(), "another version's marks are not drawn");
    assert_eq!(marks(&fixture), vec![changed(2, 2, false)], "the provider asks again for the current text");
    assert!(provider.calls().len() >= 2);
}

/// Covers GITLINK-034: a file above the size the editor colors has no marks, also after an edit and with a provider that would give some.
#[test]
fn change_marks_when_the_file_is_above_the_size_limit_should_show_none() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    register_committed(&fixture, "a\n");
    let text = format!("a\n{}", "x".repeat(MAXIMUM_CHANGE_MARK_BYTES));
    fixture.open("Big.txt", &text).expect("the file opens");

    // Act
    replace(&fixture, 0, 1, "b");

    // Assert
    assert!(text.len() > MAXIMUM_CHANGE_MARK_BYTES);
    assert_eq!(marks(&fixture), Vec::<Value>::new());
}

/// Returns a mark of changed lines, as automation reads it.
fn changed(start_line: u64, end_line: u64, is_saved: bool) -> Value {
    json!({ "kind": "changed", "startLine": start_line, "endLine": end_line, "isSaved": is_saved })
}

/// Returns a mark of added lines, as automation reads it.
fn added(start_line: u64, end_line: u64, is_saved: bool) -> Value {
    json!({ "kind": "added", "startLine": start_line, "endLine": end_line, "isSaved": is_saved })
}

/// Returns a mark of deleted lines, as automation reads it.
fn deleted(line: u64, is_saved: bool) -> Value {
    json!({ "kind": "deleted", "line": line, "isSaved": is_saved })
}

/// Returns the quads painted in `color`.
fn quads_of_color(shell: &mut SurfaceShell, color: ColorOf) -> Vec<gpui::Quad> {
    let wanted = to_color(color(&Theme::dark().colors));
    shell.window.update(|window, _| window.painted_quads()).into_iter().filter(|quad| quad.background.as_solid() == Some(wanted)).collect()
}

/// Returns the boxes among `quads` that are filled, which show all of their bounds; the strips of an outline are cut to their edges by their content mask.
fn filled_boxes(quads: &[gpui::Quad]) -> Vec<gpui::Bounds<gpui::ScaledPixels>> {
    quads
        .iter()
        .filter(|quad| quad.content_mask.bounds.size.width >= quad.bounds.size.width && quad.content_mask.bounds.size.height >= quad.bounds.size.height)
        .map(|quad| quad.bounds)
        .collect()
}

/// Covers EDITOR-008, EDITOR-133, EDITOR-038 and THEMEDARK-061: a changed line that is not saved has a hollow blue mark in the margin and the scroll bar, and
/// after saving both are filled blue.
#[test]
fn change_marks_when_drawn_should_be_hollow_while_unsaved_and_filled_when_saved() {
    // Arrange
    let mut shell = SurfaceShell::new("Note.txt", "a\nb\n").expect("the document opens");
    let provider = register_committed(&shell.fixture, "a\nb\n");
    shell.draw();

    // Act
    shell.run("editor.set-selection", &[("anchor", "2"), ("head", "3")]);
    shell.run("editor.insert-text", &[("text", "B")]);
    shell.draw();
    let hollow = quads_of_color(&mut shell, |colors| colors.change_mark_changed);
    shell.run("file.save", &[]);
    shell.draw();
    let filled = filled_boxes(&quads_of_color(&mut shell, |colors| colors.change_mark_changed));
    let width = shell.window.update(|window, _| f32::from(window.viewport_size().width));

    // Assert
    assert!(!hollow.is_empty() && filled_boxes(&hollow).is_empty(), "before saving only the strips of the outline are painted: {hollow:?}");
    assert_eq!(filled.len(), 2, "one filled mark in the margin and one in the scroll bar: {filled:?}");
    assert!(filled.iter().any(|bounds| bounds.left().as_f32() < width / 2.0) && filled.iter().any(|bounds| bounds.left().as_f32() > width / 2.0));
    assert_eq!(provider.calls().len(), 2, "the text was asked about when it opened and when it changed");
}

/// Covers THEMEDARK-059 and EDITOR-007: the marks of "File changes" are a yellow outline while unsaved and a filled green box when saved.
#[test]
fn change_marks_when_file_changes_are_drawn_should_be_yellow_hollow_and_green_filled() {
    // Arrange
    let mut shell = SurfaceShell::new("Note.txt", "a\nb\n").expect("the document opens");

    // Act
    shell.run("editor.set-selection", &[("anchor", "2"), ("head", "3")]);
    shell.run("editor.insert-text", &[("text", "B")]);
    shell.draw();
    let unsaved = quads_of_color(&mut shell, |colors| colors.change_mark);
    shell.run("file.save", &[]);
    shell.draw();
    let saved = filled_boxes(&quads_of_color(&mut shell, |colors| colors.change_mark_saved));

    // Assert
    assert!(!unsaved.is_empty() && filled_boxes(&unsaved).is_empty(), "before saving only the strips of the outline are painted: {unsaved:?}");
    assert_eq!(saved.len(), 2, "one filled mark in the margin and one in the scroll bar: {saved:?}");
}

/// Covers EDITOR-038, EDITOR-133, THEMEDARK-291 and THEMEDARK-061: added lines are green boxes and deleted lines have a red mark in the scroll bar, hollow
/// while unsaved and filled when saved.
#[test]
fn change_marks_when_lines_are_added_or_deleted_should_paint_their_colors() {
    // Arrange
    let mut shell = SurfaceShell::new("Note.txt", "a\nb\nc\n").expect("the document opens");
    register_committed(&shell.fixture, "a\nb\nc\n");
    shell.draw();

    // Act: delete line b and add a line at the top.
    shell.run("editor.set-selection", &[("anchor", "2"), ("head", "4")]);
    shell.run("edit.delete", &[]);
    shell.run("editor.set-selection", &[("anchor", "0"), ("head", "0")]);
    shell.run("editor.insert-text", &[("text", "new\n")]);
    shell.draw();
    let unsaved_deleted = quads_of_color(&mut shell, |colors| colors.change_mark_deleted);
    let unsaved_added = quads_of_color(&mut shell, |colors| colors.change_mark_added);
    shell.run("file.save", &[]);
    shell.draw();
    let saved_deleted = filled_boxes(&quads_of_color(&mut shell, |colors| colors.change_mark_deleted));
    let saved_added = filled_boxes(&quads_of_color(&mut shell, |colors| colors.change_mark_added));

    // Assert
    assert!(!unsaved_deleted.is_empty() && filled_boxes(&unsaved_deleted).is_empty(), "the deleted mark is hollow before saving: {unsaved_deleted:?}");
    assert!(!unsaved_added.is_empty() && filled_boxes(&unsaved_added).is_empty(), "the added mark is hollow before saving: {unsaved_added:?}");
    assert_eq!(saved_deleted.len(), 1, "the deletion has its filled box in the scroll bar, and its triangle is a path: {saved_deleted:?}");
    assert_eq!(saved_added.len(), 2, "the added line has its filled box in the margin and the scroll bar: {saved_added:?}");
}

/// Covers EDITOR-038: a change near the bottom of a long text has its mark near the bottom of the vertical scroll bar, inside it.
#[test]
fn change_marks_when_drawn_in_the_scroll_bar_should_lie_at_the_place_of_their_lines() {
    // Arrange
    let mut text = String::new();
    for number in 1..=100 {
        text.push_str("line ");
        text.push_str(&number.to_string());
        text.push('\n');
    }
    let mut shell = SurfaceShell::new("Long.txt", &text).expect("the document opens");
    register_committed(&shell.fixture, &text);
    shell.draw();
    let (width, height, scale) =
        shell.window.update(|window, _| (f32::from(window.viewport_size().width), f32::from(window.viewport_size().height), window.scale_factor()));
    let line_start: usize = text.split_inclusive('\n').take(99).map(str::len).sum();

    // Act: change the last line and save, so that its mark is filled.
    replace(&shell.fixture, line_start.saturating_add(5), line_start.saturating_add(8), "999");
    shell.run("file.save", &[]);
    shell.draw();
    let filled = filled_boxes(&quads_of_color(&mut shell, |colors| colors.change_mark_changed));

    // Assert
    let bar_mark = filled.iter().find(|bounds| bounds.left().as_f32() > width / 2.0).expect("the mark has a filled box in the scroll bar");
    assert!(bar_mark.top().as_f32() > height / 2.0, "the last line's mark lies in the lower half of the scroll bar: {bar_mark:?}");
    assert!(bar_mark.bottom().as_f32() <= height * scale, "the mark stays inside the window: {bar_mark:?}");
}

/// Covers EDITOR-133: resting the pointer on a mark shows what it stands for.
#[test]
fn change_marks_when_the_pointer_rests_on_one_should_show_its_tooltip() {
    // Arrange
    let mut shell = SurfaceShell::new("Note.txt", "a\nb\n").expect("the document opens");
    shell.run("editor.set-selection", &[("anchor", "2"), ("head", "3")]);
    shell.run("editor.insert-text", &[("text", "B")]);
    shell.draw();
    let mark = shell.window.debug_bounds("editor-change-mark-0").expect("the mark has a tooltip target");

    // Act
    shell.window.simulate_mouse_move(mark.center(), None, gpui::Modifiers::none());
    shell.window.executor().advance_clock(Duration::from_secs(1));
    shell.window.run_until_parked();

    // Assert
    assert!(shell.window.debug_bounds("tooltip").is_some(), "a tooltip shows over the mark at {mark:?}");
}
