//! Integration tests for the L3 sweep of the change marks of the text editor (EDITOR-007, EDITOR-008, EDITOR-009, EDITOR-038, EDITOR-133 to
//! EDITOR-135, GITLINK-030 to GITLINK-034).

use std::sync::Arc;

use gpui::{Bounds, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, Point, Quad, ScaledPixels, point, px};
use rustide_commands::CommandOutcome;
use rustide_text::{ByteOffset, TextSnapshot, TextVersion};
use rustide_theme::Theme;
use rustide_user_interface::{
    ChangeMarkKind, ChangeMarkProvider, ChangeMarks, ChangeMarksReading, LineChange, StateRegistry, fixtures::FakeChangeMarkProvider, line_changes,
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
    assert_eq!(fixture.run("file.save", &[]), CommandOutcome::Completed);
    fixture.settle();
}

/// Returns a mark of changed lines, as automation reads it.
fn changed(start_line: u64, end_line: u64, is_saved: bool) -> Value {
    json!({ "kind": "changed", "startLine": start_line, "endLine": end_line, "isSaved": is_saved })
}

/// Returns a mark of added lines, as automation reads it.
fn added(start_line: u64, end_line: u64, is_saved: bool) -> Value {
    json!({ "kind": "added", "startLine": start_line, "endLine": end_line, "isSaved": is_saved })
}

/// Returns the filled boxes among `quads`, which show all of their bounds; the strips of an outline are cut to their edges by their content mask.
fn filled_boxes(quads: &[Quad]) -> Vec<Bounds<ScaledPixels>> {
    quads
        .iter()
        .filter(|quad| quad.content_mask.bounds.size.width >= quad.bounds.size.width && quad.content_mask.bounds.size.height >= quad.bounds.size.height)
        .map(|quad| quad.bounds)
        .collect()
}

/// Returns the filled boxes painted in `color` that lie in the left half of `shell`, before its scroll bar, at the scale `scale`.
fn filled_boxes_in_margin(shell: &mut SurfaceShell, color: ColorOf, scale: f32) -> Vec<Bounds<ScaledPixels>> {
    let width = shell.window.update(|window, _| f32::from(window.viewport_size().width));
    let quads = shell.painted(color);
    filled_boxes(&quads).into_iter().filter(|bounds| bounds.left().as_f32() < width * scale / 2.0).collect()
}

/// Returns the filled boxes painted in `color` that lie at the right of `shell`, in its scroll bar, at the scale `scale`.
fn filled_boxes_in_scroll_bar(shell: &mut SurfaceShell, color: ColorOf, scale: f32) -> Vec<Bounds<ScaledPixels>> {
    let width = shell.window.update(|window, _| f32::from(window.viewport_size().width));
    let quads = shell.painted(color);
    filled_boxes(&quads).into_iter().filter(|bounds| bounds.left().as_f32() >= width * scale / 2.0).collect()
}

/// Covers EDITOR-008 and EDITOR-133: a run of changed lines that is saved in part has a filled box over the saved lines and a hollow one over the line
/// that changed since the save.
#[test]
fn change_marks_when_part_of_a_changed_run_is_saved_should_mark_each_line_with_its_own_state() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    register_committed(&fixture, "a\nb\nc\nd\n");
    fixture.open("Note.txt", "a\nb\nc\nd\n").expect("the file opens");

    // Act
    replace(&fixture, 2, 3, "B");
    replace(&fixture, 4, 5, "C");
    save(&fixture);
    replace(&fixture, 4, 5, "X");
    let found = marks(&fixture);

    // Assert
    assert_eq!(found, vec![changed(2, 2, true), changed(3, 3, false)], "the saved line and the unsaved line have separate marks");
}

/// Covers EDITOR-008 and EDITOR-133: changed lines with an unchanged line between them get a box each, never one box that also covers the unchanged
/// line.
#[test]
fn change_marks_when_changed_lines_are_apart_should_paint_a_box_for_each() {
    // Arrange
    let mut shell = SurfaceShell::new("Note.txt", "a\nb\nc\nd\n").expect("the document opens");
    register_committed(&shell.fixture, "a\nb\nc\nd\n");
    shell.draw();
    shell.run("editor.set-selection", &[("anchor", "0"), ("head", "1")]);
    shell.run("editor.insert-text", &[("text", "A")]);
    shell.run("editor.set-selection", &[("anchor", "4"), ("head", "5")]);
    shell.run("editor.insert-text", &[("text", "C")]);
    shell.run("file.save", &[]);
    shell.draw();
    let scale = shell.window.update(|window, _| window.scale_factor());
    let line_height = Theme::dark().metrics.editor_line_height.get() * scale;

    // Act
    let margin = filled_boxes_in_margin(&mut shell, |colors| colors.change_mark_changed, scale);

    // Assert
    assert_eq!(margin.len(), 2, "one box for each changed line, none over the unchanged one: {margin:?}");
    assert!(margin.iter().all(|bounds| bounds.size.height.as_f32() < 2.0 * line_height), "no box is taller than its line: {margin:?}");
    let first = margin.first().copied().expect("there are two boxes");
    let second = margin.get(1).copied().expect("there are two boxes");
    assert!(second.top() >= first.bottom(), "the boxes stay apart: {margin:?}");
}

/// Covers EDITOR-007, EDITOR-038 and THEMEDARK-291: the margin marks scale with the zoom and are as tall as their lines, while the marks in the scroll
/// bar keep their width and are no shorter than the least height.
#[test]
fn change_marks_when_the_zoom_changes_should_scale_the_margin_marks_only() {
    // Arrange
    let mut shell = SurfaceShell::new("Note.txt", "a\nb\n").expect("the document opens");
    register_committed(&shell.fixture, "a\nb\n");
    shell.draw();
    shell.run("editor.set-selection", &[("anchor", "2"), ("head", "3")]);
    shell.run("editor.insert-text", &[("text", "B")]);
    shell.run("file.save", &[]);
    shell.draw();
    let scale = shell.window.update(|window, _| window.scale_factor());
    let metrics = Theme::dark().metrics;
    let margin_at_100 = filled_boxes_in_margin(&mut shell, |colors| colors.change_mark_changed, scale);
    let bar_at_100 = filled_boxes_in_scroll_bar(&mut shell, |colors| colors.change_mark_changed, scale);

    // Act
    shell.run("editor.set-zoom", &[("percent", "90")]);
    shell.draw();
    let margin_at_90 = filled_boxes_in_margin(&mut shell, |colors| colors.change_mark_changed, scale);
    let bar_at_90 = filled_boxes_in_scroll_bar(&mut shell, |colors| colors.change_mark_changed, scale);

    // Assert
    let only = |boxes: &[Bounds<ScaledPixels>]| boxes.first().copied().expect("one filled mark");
    let size = |bounds: Bounds<ScaledPixels>| (bounds.size.width.as_f32() / scale, bounds.size.height.as_f32() / scale);
    let (width_100, height_100) = size(only(&margin_at_100));
    let (width_90, height_90) = size(only(&margin_at_90));
    let (bar_width_100, bar_height_100) = size(only(&bar_at_100));
    let (bar_width_90, bar_height_90) = size(only(&bar_at_90));
    let is_near = |actual: f32, expected: f32| (actual - expected).abs() <= 1.0 / scale + 0.01;
    assert_eq!((margin_at_100.len(), margin_at_90.len()), (1, 1));
    assert!(is_near(width_100, metrics.editor_change_mark_width.get()), "about 6 px wide at 100%: {width_100}");
    assert!(width_90 < width_100 && is_near(width_90, metrics.editor_change_mark_width.get() * 0.9), "about 5 px wide at 90%: {width_90}");
    assert!(is_near(height_100, metrics.editor_line_height.get()), "as tall as its line: {height_100}");
    assert!(height_90 < height_100 && is_near(height_90, metrics.editor_line_height.get() * 0.9), "as tall as its line at 90%: {height_90}");
    assert_eq!(bar_width_100, bar_width_90, "the scroll bar marks do not scale with the zoom");
    assert!(is_near(bar_width_90, metrics.editor_change_mark_scroll_width.get()), "6 px wide: {bar_width_90}");
    assert!(bar_height_100 >= metrics.editor_change_mark_scroll_min_height.get(), "at least 3 px tall: {bar_height_100}");
    assert!(bar_height_90 >= metrics.editor_change_mark_scroll_min_height.get(), "at least 3 px tall at 90%: {bar_height_90}");
}

/// Covers GITLINK-030 and EDITOR-133: a file opened with saved changes that were never committed shows them as saved Git changes.
#[test]
fn change_marks_when_the_opened_file_already_differs_from_the_commit_should_mark_saved_changes() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    register_committed(&fixture, "a\nb\nc\n");

    // Act
    fixture.open("Note.txt", "a\nB\nc\n").expect("the file opens");
    fixture.settle();
    let found = (marks(&fixture), text_field(&fixture, "changesComparedWith"));

    // Assert
    assert_eq!(found, (vec![changed(2, 2, true)], "lastCommit".to_owned()));
}

/// Covers EDITOR-007 and EDITOR-134: switching the mode from "git" to "file" at run time replaces the Git marks with the File changes marks for the
/// same text.
#[test]
fn change_marks_when_the_mode_changes_to_file_should_swap_the_git_marks_for_file_changes() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    register_committed(&fixture, "a\nb\n");
    fixture.open("Note.txt", "a\nb\n").expect("the file opens");
    replace(&fixture, 0, 0, "new\n");
    let in_git = (text_field(&fixture, "changesComparedWith"), marks(&fixture));

    // Act
    fixture.choose_setting("editor.change-tracking-mode", json!("file"));
    fixture.settle();
    let in_file = (text_field(&fixture, "changesComparedWith"), marks(&fixture));

    // Assert
    assert_eq!(in_git, ("lastCommit".to_owned(), vec![added(1, 1, false)]));
    assert_eq!(in_file, ("file".to_owned(), vec![changed(1, 1, false)]));
}

/// Covers EDITOR-008 and EDITOR-133: edits undone across a save leave each line marked with the state it has relative to the file on disk.
#[test]
fn change_marks_when_edits_are_undone_across_a_save_should_follow_the_text_and_the_saved_state() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    register_committed(&fixture, "a\nb\n");
    fixture.open("Note.txt", "a\nb\n").expect("the file opens");
    replace(&fixture, 2, 3, "B");
    save(&fixture);
    replace(&fixture, 2, 3, "X");
    let before_undo = (marks(&fixture), text_field(&fixture, "changesComparedWith"));

    // Act
    fixture.run("edit.undo", &[]);
    fixture.settle();
    let after_one_undo = marks(&fixture);
    fixture.run("edit.undo", &[]);
    fixture.settle();

    // Assert
    assert_eq!(before_undo, (vec![changed(2, 2, false)], "lastCommit".to_owned()));
    assert_eq!(after_one_undo, vec![changed(2, 2, true)], "back at the saved text, the change is saved");
    assert_eq!(marks(&fixture), Vec::<Value>::new(), "back at the committed text, there is no mark");
}

/// Covers EDITOR-009 and EDITOR-133: the invisible target of a change mark's tooltip does not take the click from the selection margin, which still
/// selects its line.
#[test]
fn pointer_down_when_a_change_mark_is_clicked_should_select_its_line() {
    // Arrange
    let mut shell = SurfaceShell::new("Note.txt", "a\nb\nc\n").expect("the document opens");
    register_committed(&shell.fixture, "a\nb\nc\n");
    shell.draw();
    shell.run("editor.set-selection", &[("anchor", "2"), ("head", "3")]);
    shell.run("editor.insert-text", &[("text", "B")]);
    shell.run("file.save", &[]);
    shell.draw();
    let scale = shell.window.update(|window, _| window.scale_factor());
    let margin = filled_boxes_in_margin(&mut shell, |colors| colors.change_mark_changed, scale);
    let mark = margin.first().copied().expect("the mark is painted");
    let center = mark.center();
    let position: Point<Pixels> = point(px(center.x.as_f32() / scale), px(center.y.as_f32() / scale));
    let modifiers = Modifiers::none();

    // Act
    shell.window.simulate_event(MouseDownEvent { button: MouseButton::Left, position, modifiers, click_count: 1, first_mouse: false });
    shell.window.simulate_event(MouseUpEvent { button: MouseButton::Left, position, modifiers, click_count: 1 });
    shell.draw();

    // Assert
    assert_eq!(shell.fixture.selection(), (2, 4), "the click selects the whole second line");
}

/// Covers GITLINK-002 and EDITOR-134: an announcement after the document closed asks the provider nothing and changes nothing.
#[test]
fn change_marks_when_the_provider_announces_after_the_document_closed_should_not_be_asked_again() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let provider = register_committed(&fixture, "a\nb\n");
    fixture.open("Note.txt", "a\nb\n").expect("the file opens");
    fixture.settle();
    let calls_before = provider.calls().len();
    assert_eq!(fixture.run("window.close-document", &[]), CommandOutcome::Completed);
    fixture.settle();

    // Act
    fixture.context.update(ChangeMarks::mark_changed);
    fixture.settle();

    // Assert
    assert!(calls_before >= 1, "the provider answered the open document");
    assert_eq!(provider.calls().len(), calls_before, "a closed editor has no marks to ask for");
}

/// Covers EDITOR-007 and EDITOR-135: the setting `editor.change-tracking-mode` is registered with its description.
#[test]
fn register_text_editor_when_called_should_register_the_change_tracking_mode_setting() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");

    // Act
    let names = fixture.setting_names();

    // Assert
    assert!(names.contains(&"editor.change-tracking-mode"), "the setting is registered: {names:?}");
}

/// Covers EDITOR-007, EDITOR-135 and AGENTS.md rules 61 and 62: agents read the tracking mode setting, its value, its default and its choices from the
/// state `options.settings`.
#[test]
fn options_settings_when_read_should_list_the_change_tracking_mode_with_its_choices() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");

    // Act
    let settings = fixture.context.read(|app| StateRegistry::read(app, "options.settings")).unwrap_or(Value::Null);
    let found = settings.as_array().and_then(|all| all.iter().find(|setting| setting.get("name") == Some(&json!("editor.change-tracking-mode")))).cloned();

    // Assert
    let found = found.expect("the setting is listed for agents");
    assert_eq!(found.get("value"), Some(&json!("git")));
    assert_eq!(found.get("default"), Some(&json!("git")));
    assert_eq!(found.get("allowed"), Some(&json!({ "kind": "choice", "values": ["git", "file"] })), "{found}");
}

/// Covers GITLINK-031 and AGENTS.md rule 25: the provider is asked for the open file's path and for the version of the text after each edit.
#[test]
fn change_marks_when_the_text_is_edited_should_ask_the_provider_for_its_path_and_version() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let provider = register_committed(&fixture, "a\nb\n");
    let path = fixture.open("Note.txt", "a\nb\n").expect("the file opens");
    fixture.settle();

    // Act
    replace(&fixture, 0, 1, "A");
    let version = fixture.state().get("version").and_then(Value::as_u64).unwrap_or_default();
    let calls = provider.calls();

    // Assert
    let last = calls.last().cloned().expect("the provider was asked");
    assert_eq!(last.0, path);
    assert_eq!(last.1, TextVersion::new(version));
    assert_eq!(calls.len(), 2, "once when the file opened and once after the edit");
}

/// Covers GITLINK-031 and EDITOR-133: ranges from the provider for the current version that lie outside the text or go backwards are clamped or
/// dropped, without a panic and without touching the text.
#[test]
fn change_marks_when_provider_ranges_do_not_fit_the_text_should_clamp_or_drop_them() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let provider = Arc::new(FakeChangeMarkProvider::default());
    provider.set_answer(|_, snapshot| ChangeMarksReading::Marks {
        version: snapshot.version(),
        changes: vec![
            LineChange { kind: ChangeMarkKind::Added, range: ByteOffset::new(50)..ByteOffset::new(10) },
            LineChange { kind: ChangeMarkKind::Changed, range: ByteOffset::new(usize::MAX - 1)..ByteOffset::new(usize::MAX) },
            LineChange { kind: ChangeMarkKind::Deleted, range: ByteOffset::new(usize::MAX)..ByteOffset::new(usize::MAX) },
        ],
    });
    register(&fixture, &provider);

    // Act
    fixture.open("Note.txt", "a\nb\n").expect("the file opens");
    fixture.settle();
    let found = marks(&fixture);

    // Assert
    let line_count = fixture.state().get("lineCount").and_then(Value::as_u64).unwrap_or_default();
    assert_eq!(fixture.text(), "a\nb\n", "the text is unchanged");
    assert!(found.iter().all(|mark| mark.get("kind") != Some(&json!("added"))), "a backwards range is dropped: {found:?}");
    assert!(
        found.iter().all(|mark| match mark.get("kind").and_then(Value::as_str) {
            Some("deleted") => mark.get("line").and_then(Value::as_u64).is_some_and(|line| line <= line_count.saturating_add(1)),
            _ =>
                mark.get("startLine").and_then(Value::as_u64).is_some_and(|start| start <= line_count)
                    && mark.get("endLine").and_then(Value::as_u64).is_some_and(|end| end <= line_count),
        }),
        "every mark stays at or just after the last line: {found:?}"
    );
}

/// Covers GITLINK-031 and EDITOR-134: with a committed version the marks painted are those of Git changes only, and none of File changes are painted
/// beside them.
#[test]
fn change_marks_when_a_provider_gives_marks_should_paint_only_the_git_changes_colors() {
    // Arrange
    let mut shell = SurfaceShell::new("Note.txt", "a\nb\n").expect("the document opens");
    register_committed(&shell.fixture, "a\nb\n");
    shell.draw();
    shell.run("editor.set-selection", &[("anchor", "0"), ("head", "1")]);
    shell.run("editor.insert-text", &[("text", "A")]);
    shell.run("file.save", &[]);
    shell.draw();
    let scale = shell.window.update(|window, _| window.scale_factor());

    // Act
    let file_changes_unsaved = shell.painted(|colors| colors.change_mark);
    let file_changes_saved = shell.painted(|colors| colors.change_mark_saved);
    let git_changes = filled_boxes_in_margin(&mut shell, |colors| colors.change_mark_changed, scale);

    // Assert
    assert!(file_changes_unsaved.is_empty() && file_changes_saved.is_empty(), "no marks of File changes beside those of Git changes");
    assert_eq!(git_changes.len(), 1, "the changed line is marked with the Git changes color");
}

/// Covers EDITOR-007 and GITLINK-002: in "File changes" mode an announcement from the provider changes nothing and the provider is not asked.
#[test]
fn change_marks_when_the_mode_is_file_and_the_provider_announces_should_keep_file_changes_and_ask_nothing() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let provider = register_committed(&fixture, "a\nb\n");
    fixture.choose_setting("editor.change-tracking-mode", json!("file"));
    fixture.open("Note.txt", "a\nb\n").expect("the file opens");
    replace(&fixture, 0, 1, "A");

    // Act
    fixture.context.update(ChangeMarks::mark_changed);
    fixture.settle();
    let after = (text_field(&fixture, "changesComparedWith"), marks(&fixture), provider.calls().len());

    // Assert
    assert_eq!(after, ("file".to_owned(), vec![changed(1, 1, false)], 0));
}

/// Covers EDITOR-008: a collapsed row that hides only added lines keeps the mark of added lines.
#[test]
fn change_marks_when_a_collapsed_row_hides_only_added_lines_should_mark_it_added() {
    // Arrange
    let mut shell = SurfaceShell::new("Note.cs", "class C\n{\n}\n").expect("the document opens");
    register_committed(&shell.fixture, "class C\n{\n}\n");
    shell.draw();
    shell.run("editor.set-selection", &[("anchor", "10"), ("head", "10")]);
    shell.run("editor.insert-text", &[("text", "    a;\n")]);
    shell.fixture.wait_for_structure();
    shell.run("file.save", &[]);
    shell.fixture.wait_for_structure();
    shell.draw();
    let scale = shell.window.update(|window, _| window.scale_factor());
    let added_before = filled_boxes_in_margin(&mut shell, |colors| colors.change_mark_added, scale);

    // Act
    shell.run("edit.toggle-all-outlining", &[]);
    shell.draw();
    let added = filled_boxes_in_margin(&mut shell, |colors| colors.change_mark_added, scale);
    let changed = filled_boxes_in_margin(&mut shell, |colors| colors.change_mark_changed, scale);
    let regions = shell.fixture.state().get("regions").cloned().unwrap_or(Value::Null);

    // Assert
    assert_eq!(added_before.len(), 1, "before collapsing the added line is marked added: {added_before:?} regions {regions}");
    assert_eq!(added.len(), 1, "the collapsed row is marked added: {added:?} changed {changed:?} regions {regions}");
    assert!(changed.is_empty(), "nothing of it is marked changed: {changed:?}");
    assert!(
        added.first().is_some_and(|bounds| bounds.size.height.as_f32() <= Theme::dark().metrics.editor_line_height.get() * scale * 1.5),
        "the collapsed row is one row tall: {added:?}"
    );
}
