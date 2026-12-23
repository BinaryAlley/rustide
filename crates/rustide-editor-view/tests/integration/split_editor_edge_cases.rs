//! Integration tests for the edge cases of the split editor and for its requirements that had no test (specs/editor/split-editor.md): documents that
//! cannot be split, texts and shares at their limits, an editor too low for two panes, and what the panes share.

use std::{ops::Range, path::Path, sync::Arc};

use gpui::{Bounds, Entity, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, Point, ScrollDelta, ScrollEvent, point, px, size};
use rustide_commands::{CommandId, CommandOutcome};
use rustide_editor::{
    NavigationMember, NavigationOutline, NavigationType,
    fixtures::{FakeNavigationProvider, FakeStructureProvider},
};
use rustide_editor_view::EditorView;
use rustide_language::{Accessibility, CompletionItemKind};
use rustide_text::{ByteOffset, LineComparison, LineEnding, LineIndex, TextEncoding, TextSnapshot, TextVersion, edits_between};
use rustide_theme::Theme;
use rustide_user_interface::{CommandDispatcher, DocumentView as _, TextFromDisk};
use serde_json::{Value, json};

use crate::{
    editor_fixture::EditorFixture,
    text_surface_shell::{LOWER, SurfaceShell, line_range, lower_fill, numbered_lines},
};

/// Window > Split.
const SPLIT: &str = "window.split-editor";

/// Window > Remove Split.
const REMOVE_SPLIT: &str = "window.remove-split";

/// The command that moves the divider.
const MOVE_SPLIT: &str = "window.move-split";

/// The command that goes to the next pane.
const NEXT_PANE: &str = "window.next-split-pane";

/// The command that goes to the previous pane.
const PREVIOUS_PANE: &str = "window.previous-split-pane";

/// Every command of the split editor.
const COMMANDS: [&str; 5] = [SPLIT, REMOVE_SPLIT, MOVE_SPLIT, NEXT_PANE, PREVIOUS_PANE];

/// The upper pane in the state.
const UPPER: &str = "/panes/0";

/// The lower pane in the state.
const LOWER_PANE: &str = "/panes/1";

/// What returns a place in a pane from where the pane is in the window.
type PlaceInPane<'place> = &'place dyn Fn(Bounds<Pixels>) -> Point<Pixels>;

/// A C# file of our own with the type `Cart`, whose members are `Total` on line 4 and `Count` on line 6.
const CART: &str = "namespace Shop;\nclass Cart\n{\n    int Total;\n\n    int Count;\n}\n";

/// Returns what the state of the active document in `fixture` says at `pointer` of its split, or `null`. An empty pointer is the whole split.
fn split_at(fixture: &EditorFixture, pointer: &str) -> Value {
    fixture.state().get("split").and_then(|split| split.pointer(pointer)).cloned().unwrap_or(Value::Null)
}

/// Returns the line and the character of the caret of the pane at `pane`, counted from 1.
fn caret_of(fixture: &EditorFixture, pane: &str) -> (Option<u64>, Option<u64>) {
    let number = |name: &str| split_at(fixture, &format!("{pane}/caret/{name}")).as_u64();
    (number("line"), number("character"))
}

/// Returns the first line in view of the pane at `pane`, counted from 1.
fn top_of(fixture: &EditorFixture, pane: &str) -> Option<u64> {
    split_at(fixture, &format!("{pane}/firstVisibleLine")).as_u64()
}

/// Returns how many columns the pane at `pane` is scrolled right.
fn scrolled_right(fixture: &EditorFixture, pane: &str) -> Option<f64> {
    split_at(fixture, &format!("{pane}/scrollLeft")).as_f64()
}

/// Puts the caret of the pane with the focus at `offset` of the text.
fn put_caret_at(fixture: &EditorFixture, offset: usize) {
    let offset = offset.to_string();
    fixture.run("editor.set-selection", &[("anchor", &offset), ("head", &offset)]);
}

/// Scrolls the pane with the focus down by `lines`.
fn scroll_down(fixture: &EditorFixture, lines: usize) {
    for _ in 0..lines {
        fixture.run("editor.scroll-line-down", &[]);
    }
}

/// Returns whether `path` is a C# file.
fn is_csharp(path: &Path) -> bool {
    path.extension().is_some_and(|extension| extension == "cs")
}

/// Returns where the element `selector` of the window of `shell` is, or an empty place at the origin when it is not drawn, which fails the test that needs it.
fn bounds(shell: &mut SurfaceShell, selector: &'static str) -> Bounds<Pixels> {
    shell.window.debug_bounds(selector).unwrap_or_default()
}

/// Returns `place` moved down by `distance` pixels.
fn below(place: Point<Pixels>, distance: f32) -> Point<Pixels> {
    point(place.x, place.y + px(distance))
}

/// Returns the range of the first `needle` in `text`, or an empty one at its beginning when it is not there, which fails the test that needs it.
fn range_of(text: &str, needle: &str) -> Range<ByteOffset> {
    let start = text.find(needle).unwrap_or_default();
    ByteOffset::new(start)..ByteOffset::new(start + needle.len())
}

/// Returns the outline of [`CART`]: the type `Shop.Cart` with its two fields, each declared on its own line.
fn cart_outline(snapshot: &TextSnapshot) -> NavigationOutline {
    let text = snapshot.to_text();
    let member = |name: &str, line: &str| NavigationMember {
        signature: name.to_owned(),
        name: name.to_owned(),
        kind: CompletionItemKind::Field,
        accessibility: Accessibility::Private,
        declaration: range_of(&text, line),
        name_range: range_of(&text, name),
    };
    let navigation_type = NavigationType {
        full_name: "Shop.Cart".to_owned(),
        kind: CompletionItemKind::Class,
        accessibility: Accessibility::Public,
        declaration: range_of(&text, "class Cart").start..ByteOffset::new(text.len()),
        name: range_of(&text, "Cart"),
        members: vec![member("Total", "    int Total;"), member("Count", "    int Count;")],
    };
    NavigationOutline::new(vec![navigation_type], snapshot)
}

/// Returns the document that is open in `fixture`.
fn editor(fixture: &EditorFixture) -> Option<Entity<EditorView>> {
    fixture.context.read(|app| fixture.documents.read(app).active()?.view().clone().downcast().ok())
}

/// Puts `text` in place of the text of the open document, as a change of its file on the disk does.
///
/// # Errors
///
/// Returns why the document did not take it.
fn load_from_disk(fixture: &EditorFixture, text: &str) -> Result<(), String> {
    let editor = editor(fixture).ok_or("no document is open")?;
    let before = fixture.context.read(|app| editor.read(app).text_to_change()).ok_or("the document has no text")?;
    let after = TextSnapshot::new(text, TextVersion::default());
    let comparison = LineComparison::new(before.snapshot(), &after);
    let now_at = |line: usize| comparison.rows().iter().find(|row| row.is_equal && row.left == Some(LineIndex::new(line))).and_then(|row| row.right);
    let kept_lines = (0..before.snapshot().line_count()).map(now_at).collect();
    let edits = edits_between(before.snapshot(), &after, &comparison);
    let change = before.change(edits).map_err(|_| "the edits do not fit")?;
    let loaded = TextFromDisk { change, encoding: TextEncoding::Utf8, line_ending: LineEnding::detect(text), kept_lines };
    fixture.context.update(|app| editor.update(app, |view, context| view.take_from_disk(loaded, context)))
}

/// Covers SPLIT-004 and SPLIT-020: a document that failed to load cannot be split, its row of the menu is disabled, and each command says why it fails.
#[test]
fn split_commands_when_the_document_failed_to_load_should_fail_with_a_sentence() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let path = fixture.file("image.bin", [0x89, b'P', b'N', b'G', 0xFF, 0xFE, 0x00]).expect("the file can be written");
    fixture.run("file.open-file", &[("path", &path.to_string_lossy())]);
    let is_split_enabled = fixture.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new(SPLIT)));

    // Act
    let outcomes = COMMANDS.map(|id| fixture.run(id, &[("share", "0.5")]));

    // Assert
    assert_eq!(fixture.status(), "failed");
    assert!(!is_split_enabled, "Window > Split is disabled for a document without text");
    for (id, outcome) in COMMANDS.into_iter().zip(outcomes) {
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if !message.is_empty()), "{id}: {outcome:?}");
    }
    assert_eq!(split_at(&fixture, ""), Value::Null);
}

/// Covers SPLIT-020: each command acts on the document that its path names, also while another document is the active one.
#[test]
fn split_commands_when_the_path_names_a_document_that_is_not_the_active_one_should_act_on_that_document() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let first = fixture.open("first.txt", &numbered_lines(50)).expect("the file can be opened");
    let first = first.to_string_lossy();
    let second = fixture.open("second.txt", "second\n").expect("the file can be opened");
    let second = second.to_string_lossy();

    // Act
    let split = fixture.run(SPLIT, &[("path", &first), ("share", "0.25")]);
    let moved = fixture.run(MOVE_SPLIT, &[("path", &first), ("share", "0.75")]);
    let focused = fixture.run(NEXT_PANE, &[("path", &first)]);
    let in_second = split_at(&fixture, "");
    fixture.run("window.activate-document", &[("path", &first)]);
    let in_first = (split_at(&fixture, "/upperShare"), split_at(&fixture, "/focusedPane"));
    fixture.run("window.activate-document", &[("path", &second)]);
    let removed = fixture.run(REMOVE_SPLIT, &[("path", &first)]);
    fixture.run("window.activate-document", &[("path", &first)]);

    // Assert
    assert_eq!([split, moved, focused, removed].map(|outcome| outcome == CommandOutcome::Completed), [true; 4]);
    assert_eq!(in_second, Value::Null, "the active document stayed one pane");
    assert_eq!(in_first, (json!(0.75), json!("upper")), "the document that the path names was split, and its divider and its focus moved");
    assert_eq!(split_at(&fixture, ""), Value::Null, "and its split was removed while the other document was the active one");
}

/// Covers SPLIT-020: a path that names no open document fails each command, and the active document stays as it is.
#[test]
fn split_commands_when_the_path_names_no_open_document_should_fail_and_leave_the_active_document() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("notes.txt", &numbered_lines(50)).expect("the file can be opened");
    let other = fixture.file("other.txt", "other\n").expect("the file can be written");
    let other = other.to_string_lossy();

    // Act
    let outcomes = COMMANDS.map(|id| fixture.run(id, &[("path", &other), ("share", "0.5")]));

    // Assert
    for (id, outcome) in COMMANDS.into_iter().zip(outcomes) {
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if !message.is_empty()), "{id}: {outcome:?}");
    }
    assert_eq!(fixture.state().get("split"), Some(&Value::Null), "the active document is one pane still");
}

/// Covers SPLIT-005, SPLIT-010 and SPLIT-012: an empty text splits like any other, both panes show its one line, and what is typed where the other
/// pane's caret stands goes after that caret.
#[test]
fn split_editor_when_the_text_is_empty_should_show_its_one_line_in_both_panes() {
    // Arrange
    let mut shell = SurfaceShell::new("empty.txt", "").expect("the window can be opened");

    // Act
    let outcome = shell.fixture.run(SPLIT, &[]);
    shell.draw();
    let after_split =
        (caret_of(&shell.fixture, UPPER), top_of(&shell.fixture, UPPER), caret_of(&shell.fixture, LOWER_PANE), top_of(&shell.fixture, LOWER_PANE));
    shell.run(NEXT_PANE, &[]);
    shell.run("editor.insert-text", &[("text", "x")]);

    // Assert
    let at_the_beginning = (Some(1), Some(1));
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(after_split, (at_the_beginning, Some(1), at_the_beginning, Some(1)));
    assert_eq!(shell.fixture.text(), "x");
    assert_eq!(caret_of(&shell.fixture, UPPER), (Some(1), Some(2)), "the caret of the pane that typed is behind the letter");
    assert_eq!(caret_of(&shell.fixture, LOWER_PANE), at_the_beginning, "the other pane's caret stays before it");
}

/// Covers SPLIT-001, SPLIT-004 and SPLIT-009: without a navigation bar there is no split button, Window > Split works, and nothing is added above the
/// upper pane.
#[test]
fn split_editor_when_the_file_has_no_navigation_bar_should_split_without_a_button_and_add_nothing_above_the_upper_pane() {
    // Arrange
    let mut shell = SurfaceShell::new("notes.txt", &numbered_lines(200)).expect("the window can be opened");
    let button_before = shell.window.debug_bounds("navigation-split-button");
    let text_before = bounds(&mut shell, "editor-text-area");

    // Act
    let outcome = shell.fixture.run(SPLIT, &[]);
    shell.draw();

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(button_before, None, "a file without a navigation bar has no split button");
    assert_eq!(shell.window.debug_bounds("navigation-split-scroll-bar"), None, "nor a row for the upper pane's scroll bar to begin in");
    assert_eq!(bounds(&mut shell, "editor-pane-upper").top(), text_before.top(), "the upper pane begins where the text began");
}

/// Covers SPLIT-011: each pane scrolls sideways on its own, and the wheel does so for the pane under the pointer.
#[test]
fn pane_when_the_wheel_turns_sideways_over_it_should_scroll_sideways_alone() {
    // Arrange
    let mut shell = SurfaceShell::new("notes.txt", &numbered_lines(200)).expect("the window can be opened");
    shell.run(SPLIT, &[]);
    shell.draw();
    let sideways = |position: Point<Pixels>| ScrollEvent {
        position,
        delta: ScrollDelta::Lines(point(0.0, -3.0)),
        modifiers: Modifiers::shift(),
        ..ScrollEvent::default()
    };
    let (in_upper, in_lower) = (bounds(&mut shell, "editor-pane-upper").center(), bounds(&mut shell, "editor-pane-lower").center());

    // Act
    shell.window.simulate_event(sideways(in_upper));
    shell.draw();
    let after_upper = (scrolled_right(&shell.fixture, UPPER), scrolled_right(&shell.fixture, LOWER_PANE));
    shell.window.simulate_event(sideways(in_lower));
    shell.window.simulate_event(sideways(in_lower));
    shell.draw();

    // Assert
    let after_lower = (scrolled_right(&shell.fixture, UPPER), scrolled_right(&shell.fixture, LOWER_PANE));
    assert!(after_upper.0.is_some_and(|columns| columns > 0.0), "the upper pane scrolled to the right: {after_upper:?}");
    assert_eq!(after_upper.1, Some(0.0), "the lower pane stayed");
    assert_eq!(after_lower.0, after_upper.0, "the upper pane stays while the lower one scrolls");
    assert!(after_lower.1 > after_upper.0, "the lower pane scrolled further to the right than the upper one: {after_lower:?}");
    assert_eq!(split_at(&shell.fixture, "/focusedPane"), json!("lower"), "the wheel leaves the focus where it is");
    assert_eq!((top_of(&shell.fixture, UPPER), top_of(&shell.fixture, LOWER_PANE)), (Some(1), Some(1)), "neither pane scrolled down");
}

/// Covers SPLIT-013: a press of a mouse button anywhere in a pane, its scroll bar and its bottom bar included, gives that pane the focus.
#[test]
fn pane_when_pressed_on_its_scroll_bar_its_bottom_bar_or_with_the_right_button_should_get_the_focus() {
    let metrics = Theme::dark().metrics;
    let in_scroll_bar = |pane: Bounds<Pixels>| point(pane.right() - px(metrics.editor_scroll_bar_width.get() / 2.0), pane.top() + pane.size.height / 4.0);
    let in_bottom_bar = |pane: Bounds<Pixels>| point(pane.center().x, pane.bottom() - px(metrics.editor_bottom_bar_height.get() / 2.0));
    let in_text = |pane: Bounds<Pixels>| point(pane.center().x, pane.top() + pane.size.height / 4.0);
    let cases: [(&str, PlaceInPane<'_>, MouseButton); 3] = [
        ("the vertical scroll bar", &in_scroll_bar, MouseButton::Left),
        ("the bottom bar", &in_bottom_bar, MouseButton::Left),
        ("the right button in the text", &in_text, MouseButton::Right),
    ];

    for (case, place, button) in cases {
        // Arrange
        let mut shell = SurfaceShell::new("notes.txt", &numbered_lines(200)).expect("the window can be opened");
        shell.run(SPLIT, &[]);
        shell.draw();
        let position = place(bounds(&mut shell, "editor-pane-upper"));
        let before = split_at(&shell.fixture, "/focusedPane");

        // Act
        shell.window.simulate_event(MouseDownEvent { button, position, modifiers: Modifiers::none(), click_count: 1, first_mouse: false });
        shell.window.simulate_event(MouseUpEvent { button, position, modifiers: Modifiers::none(), click_count: 1 });
        shell.draw();

        // Assert
        assert_eq!(before, json!("lower"), "case: {case}");
        assert_eq!(split_at(&shell.fixture, "/focusedPane"), json!("upper"), "case: {case}");
    }
}

/// Covers SPLIT-015 and SPLIT-012: which regions are collapsed is one state for both panes, and a pane keeps showing its lines when the other one
/// collapses a region above them.
#[test]
fn toggle_outlining_when_the_editor_is_split_should_collapse_the_region_for_both_panes_and_leave_the_other_pane_at_its_lines() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.register_structure_provider(is_csharp, Arc::new(FakeStructureProvider));
    let text = format!("class Shelf\n{{\n{}}}\n{}", numbered_lines(60), numbered_lines(100));
    fixture.open("Shelf.cs", &text).expect("the file can be opened");
    fixture.wait_for_structure();
    fixture.run(SPLIT, &[]);
    fixture.run(NEXT_PANE, &[]);
    scroll_down(&fixture, 80);
    let upper_top = fixture.state().get("firstVisibleLine").and_then(Value::as_u64);
    fixture.run(NEXT_PANE, &[]);
    let region = |state: &Value| state.pointer("/regions/0").cloned().unwrap_or_default();
    let before = region(&fixture.state());
    let header = before.get("headerLine").and_then(Value::as_u64).unwrap_or_default().to_string();

    // Act
    let collapsed = fixture.run("editor.toggle-outlining-at-line", &[("line", &header)]);
    let seen_from_lower = (region(&fixture.state())["isCollapsed"].clone(), top_of(&fixture, UPPER));
    fixture.run(NEXT_PANE, &[]);
    let seen_from_upper = (region(&fixture.state())["isCollapsed"].clone(), fixture.state().get("firstVisibleLine").and_then(Value::as_u64));
    let expanded = fixture.run("editor.toggle-outlining-at-line", &[("line", &header)]);

    // Assert
    assert_eq!((collapsed, expanded), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert_eq!(before["isCollapsed"], json!(false), "{before}");
    assert!(upper_top.is_some_and(|line| line > 70), "the upper pane shows lines below the region: {upper_top:?}");
    assert_eq!(seen_from_lower, (json!(true), upper_top), "the upper pane keeps its lines while the region above them is collapsed in the lower one");
    assert_eq!(seen_from_upper, (json!(true), upper_top), "the region is collapsed for the upper pane too, which is where it was");
    assert_eq!(region(&fixture.state())["isCollapsed"], json!(false), "and the upper pane expands it for both");
}

/// Covers SPLIT-015: the navigation bar shows where the caret of the pane with the focus is.
#[test]
fn next_split_pane_when_the_carets_are_in_different_members_should_show_the_member_of_the_pane_with_the_focus_in_the_navigation_bar() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.register_structure_provider(is_csharp, Arc::new(FakeNavigationProvider::new(cart_outline)));
    fixture.open("Cart.cs", CART).expect("the file can be opened");
    fixture.wait_for_structure();
    fixture.run(SPLIT, &[]);
    put_caret_at(&fixture, range_of(CART, "Count").start.get());
    let member = |shown: &EditorFixture| shown.state().pointer("/navigationBar/member/name").cloned().unwrap_or_default();
    let in_lower = member(&fixture);

    // Act
    fixture.run(NEXT_PANE, &[]);
    let in_upper = member(&fixture);
    fixture.run(PREVIOUS_PANE, &[]);

    // Assert
    assert_eq!(in_lower, json!("Count"), "the lower pane's caret is in Count");
    assert_eq!(in_upper, json!("Total"), "the upper pane's caret is above every member, where the bar shows the first one");
    assert_eq!(member(&fixture), json!("Count"), "back in the lower pane the bar shows its member again");
}

/// Covers SPLIT-015: both panes draw the marks of features for their own lines.
#[test]
fn split_editor_when_a_feature_marks_a_line_that_both_panes_show_should_draw_the_mark_in_both() {
    // Arrange
    let text = numbered_lines(200);
    let mut shell = SurfaceShell::new("notes.txt", &text).expect("the window can be opened");
    shell.run(SPLIT, &[]);
    shell.draw();

    // Act
    shell.mark(&LOWER, &[line_range(&text, 2)]);

    // Assert
    let scale = shell.window.update(|window, _| window.scale_factor());
    let (upper, lower) = (bounds(&mut shell, "editor-pane-upper"), bounds(&mut shell, "editor-pane-lower"));
    let marks = shell.painted(lower_fill);
    let marks_in = |pane: Bounds<Pixels>| {
        let rows = f32::from(pane.top()) * scale..f32::from(pane.bottom()) * scale;
        marks.iter().filter(|mark| rows.contains(&mark.bounds.top().as_f32())).count()
    };
    assert_eq!((marks_in(upper), marks_in(lower)), (1, 1), "{marks:?}");
}

/// Covers SPLIT-012: a caret of the other pane inside text that is replaced moves to where the replaced text began.
#[test]
fn insert_text_when_it_replaces_the_text_around_the_other_caret_should_move_that_caret_to_where_the_replaced_text_began() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let text = numbered_lines(100);
    fixture.open("notes.txt", &text).expect("the file can be opened");
    fixture.run(SPLIT, &[]);
    fixture.run(NEXT_PANE, &[]);
    put_caret_at(&fixture, line_range(&text, 50).start + 3);
    fixture.run(NEXT_PANE, &[]);
    let (anchor, head) = (line_range(&text, 40).start.to_string(), line_range(&text, 60).end.to_string());
    fixture.run("editor.set-selection", &[("anchor", &anchor), ("head", &head)]);
    let before = caret_of(&fixture, UPPER);

    // Act
    let outcome = fixture.run("editor.insert-text", &[("text", "x")]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(before, (Some(50), Some(4)));
    assert_eq!(caret_of(&fixture, UPPER), (Some(40), Some(1)), "the upper pane's caret is where the replaced lines began");
    assert_eq!(caret_of(&fixture, LOWER_PANE), (Some(40), Some(2)), "the caret of the pane that typed is behind what it typed");
}

/// Covers SPLIT-010 and SPLIT-012: a change taken from the disk shows in both panes, and each keeps showing its lines when lines are added above them.
#[test]
fn take_from_disk_when_the_editor_is_split_should_change_the_one_text_and_leave_both_panes_at_their_lines() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let old = numbered_lines(200);
    fixture.open("notes.txt", &old).expect("the file can be opened");
    fixture.run(SPLIT, &[]);
    scroll_down(&fixture, 20);
    fixture.run(NEXT_PANE, &[]);
    scroll_down(&fixture, 100);
    put_caret_at(&fixture, line_range(&old, 120).start);
    fixture.run(NEXT_PANE, &[]);
    let before = (top_of(&fixture, UPPER), top_of(&fixture, LOWER_PANE), caret_of(&fixture, UPPER).0);
    let new = format!("{}{old}", "added\n".repeat(10));

    // Act
    let loaded = load_from_disk(&fixture, &new);

    // Assert
    assert_eq!(loaded, Ok(()));
    assert_eq!(before, (Some(101), Some(21), Some(120)));
    assert_eq!(fixture.text(), new);
    assert_eq!(split_at(&fixture, "/focusedPane"), json!("lower"), "the editor is still split");
    assert_eq!((top_of(&fixture, UPPER), top_of(&fixture, LOWER_PANE)), (Some(111), Some(31)), "each pane shows the lines that it showed");
    assert_eq!(caret_of(&fixture, UPPER).0, Some(130), "the upper pane's caret moved along with its line");
}

/// Covers SPLIT-020: every share above 0 and below 1 is taken, and a pane that gets next to no height is drawn and typed in all the same.
#[test]
fn move_split_when_the_share_leaves_a_pane_next_to_no_height_should_still_draw_both_panes() {
    for (share, expected) in [("0.001", 0.001), ("0.999", 0.999), ("1e-30", 1e-30)] {
        // Arrange
        let mut shell = SurfaceShell::new("notes.txt", &numbered_lines(200)).expect("the window can be opened");
        shell.run(SPLIT, &[]);
        shell.draw();
        let whole = (bounds(&mut shell, "editor-pane-upper").top(), bounds(&mut shell, "editor-pane-lower").bottom());

        // Act
        let outcome = shell.fixture.run(MOVE_SPLIT, &[("share", share)]);
        shell.draw();
        shell.run(NEXT_PANE, &[]);
        shell.window.simulate_input("typed ");
        shell.draw();

        // Assert
        let (upper, lower) = (bounds(&mut shell, "editor-pane-upper"), bounds(&mut shell, "editor-pane-lower"));
        assert_eq!(outcome, CommandOutcome::Completed, "case: {share}");
        assert_eq!(split_at(&shell.fixture, "/upperShare").as_f64(), Some(expected), "case: {share}");
        assert_eq!((upper.top(), lower.bottom()), whole, "case: {share}: the panes fill what they had together");
        assert!(upper.size.height >= px(0.0) && lower.size.height >= px(0.0) && upper.bottom() <= lower.top(), "case: {share}: {upper:?}, {lower:?}");
        assert!(shell.fixture.text().starts_with("typed line 1\n"), "case: {share}: typing goes to the upper pane, however low it is");
    }
}

/// Returns the height that the two panes of the split editor in the window of `shell` have together with the divider.
fn room_of_panes(shell: &mut SurfaceShell) -> Pixels {
    bounds(shell, "editor-pane-lower").bottom() - bounds(shell, "editor-pane-upper").top()
}

/// Opens a window whose editor is split, with a quarter of the height for the upper pane, and makes the window so low that the two panes and the divider
/// have 80 px together, which is too low for two panes of the least height.
///
/// # Errors
///
/// Returns why the window or the file could not be opened.
fn low_split_editor() -> Result<SurfaceShell, String> {
    let mut shell = SurfaceShell::new("notes.txt", &numbered_lines(200))?;
    shell.run(SPLIT, &[("share", "0.25")]);
    shell.draw();
    let window = shell.window.update(|window, _| window.viewport_size());
    let room = room_of_panes(&mut shell);
    shell.window.simulate_resize(size(window.width, window.height - room + px(80.0)));
    shell.draw();
    shell.draw();
    Ok(shell)
}

/// Presses the left button in the middle of the divider, moves the pointer down by `distance` pixels with the button held, unless that is nothing, and
/// releases the button there.
fn press_divider(shell: &mut SurfaceShell, distance: f32) {
    let divider = bounds(shell, "editor-split-divider").center();
    shell.window.simulate_mouse_down(divider, MouseButton::Left, Modifiers::none());
    shell.draw();
    if distance > 0.0 {
        shell.window.simulate_mouse_move(below(divider, distance), Some(MouseButton::Left), Modifiers::none());
        shell.draw();
    }
    shell.window.simulate_mouse_up(below(divider, distance), MouseButton::Left, Modifiers::none());
    shell.draw();
}

/// Returns whether `room`, the height of two panes with their divider, is too low for two panes of the least height, and has room for the divider.
fn is_too_low_for_two_panes(room: Pixels) -> bool {
    let metrics = Theme::dark().metrics;
    let two_panes = 2.0 * metrics.editor_split_pane_min_height.get() + metrics.splitter_width.get();
    f32::from(room) > metrics.splitter_width.get() && f32::from(room) < two_panes
}

/// Covers SPLIT-016 and SPLIT-017, in an editor too low for two panes of the least height: the split is removed by a drag that ends at an edge, not by
/// a press on the divider. It fails because the release of a press without a drag counts the upper pane as lower than the least height, which every pane
/// is there, and removes the split.
#[test]
fn divider_when_pressed_without_a_drag_in_an_editor_too_low_for_two_panes_should_leave_the_split_as_it_is() {
    // Arrange
    let mut shell = low_split_editor().expect("the window can be opened");
    let room = room_of_panes(&mut shell);

    // Act
    press_divider(&mut shell, 0.0);

    // Assert
    assert!(is_too_low_for_two_panes(room), "the editor is too low for two panes: {room:?}");
    assert_eq!(split_at(&shell.fixture, "/focusedPane"), json!("lower"), "the editor is still split");
    assert_eq!(split_at(&shell.fixture, "/upperShare"), json!(0.25), "and the divider is where it was");
}

/// Covers SPLIT-016 and SPLIT-017: the split is removed by a drag that ends at an edge, not by a press on the divider. It fails because the release of a
/// press without a drag removes the split when a command has given a pane less than the least height, which only limits a drag.
#[test]
fn divider_when_pressed_without_a_drag_beside_a_pane_lower_than_the_least_height_should_leave_the_split_as_it_is() {
    // Arrange
    let mut shell = SurfaceShell::new("notes.txt", &numbered_lines(200)).expect("the window can be opened");
    shell.run(SPLIT, &[("share", "0.02")]);
    shell.draw();
    let upper_height = bounds(&mut shell, "editor-pane-upper").size.height;

    // Act
    press_divider(&mut shell, 0.0);

    // Assert
    let least = Theme::dark().metrics.editor_split_pane_min_height.get();
    assert!(f32::from(upper_height) < least, "the command gave the upper pane less than the least height: {upper_height:?}");
    assert_eq!(split_at(&shell.fixture, "/focusedPane"), json!("lower"), "the editor is still split");
    assert_eq!(split_at(&shell.fixture, "/upperShare"), json!(0.02), "and the divider is where it was");
}

/// Covers the edge case of SPLIT-016 for an editor with room for only a few lines: there a drag moves the divider as far as the pointer moves, as
/// everywhere else, and it stays where it was let go.
#[test]
fn divider_when_dragged_in_an_editor_too_low_for_two_panes_should_follow_the_pointer() {
    // Arrange
    let mut shell = low_split_editor().expect("the window can be opened");
    let room = room_of_panes(&mut shell);
    let before = bounds(&mut shell, "editor-split-divider").top();

    // Act
    press_divider(&mut shell, 10.0);

    // Assert
    assert!(is_too_low_for_two_panes(room), "the editor is too low for two panes: {room:?}");
    assert_eq!(split_at(&shell.fixture, "/focusedPane"), json!("lower"), "the editor is still split");
    let moved = f32::from(bounds(&mut shell, "editor-split-divider").top() - before);
    assert!((moved - 10.0).abs() <= 1.0, "and the divider moved as far as the pointer: {moved}");
}
