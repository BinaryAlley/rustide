//! Integration tests for what the two panes of a split editor share and what belongs to the pane with the focus (specs/editor/split-editor.md, SPLIT-015):
//! what is open at the caret when the focus goes to the other pane, and what is worked out for the lines of the pane without the focus.

use std::{ops::Range, sync::Arc, time::Duration};

use gpui::{Bounds, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, ScrollDelta, ScrollEvent, TestAppContext, point};
use rustide_commands::CommandOutcome;
use rustide_editor::fixtures::FakeStructureProvider;
use rustide_editor_view::{LanguageSupport, register_language};
use rustide_language::{
    CompletionItemKind, LanguageService, ReferenceCount,
    fixtures::{CompletionItemFixture, CompletionItemOverrides, FakeLanguageService},
};
use rustide_testkit::Override;
use serde_json::{Value, json};

use crate::{
    editor_fixture::EditorFixture,
    text_surface_shell::{SurfaceShell, line_range, numbered_lines},
};

/// Window > Split.
const SPLIT: &str = "window.split-editor";

/// The command that goes to the next pane.
const NEXT_PANE: &str = "window.next-split-pane";

/// A C# file of our own with the type `Cart` at 7, 18 and 33. The caret is in no name when it opens, and neither is that of a new upper pane.
const CART: &str = "\nclass Cart\n{\n    Cart cart;\n    Cart other;\n}\n";

/// Returns what the state of the active document in `fixture` says at `pointer` of its split, or `null`.
fn split_at(fixture: &EditorFixture, pointer: &str) -> Value {
    fixture.state().get("split").and_then(|split| split.pointer(pointer)).cloned().unwrap_or(Value::Null)
}

/// Returns the first line in view of the pane with the focus, counted from 1.
fn first_line_in_view(fixture: &EditorFixture) -> usize {
    let line = fixture.state().get("firstVisibleLine").and_then(Value::as_u64).unwrap_or_default();
    usize::try_from(line).unwrap_or_default()
}

/// Lets the clock of `context` go on by `milliseconds`, and everything happen that is ready then.
fn wait(context: &TestAppContext, milliseconds: u64) {
    context.executor().advance_clock(Duration::from_millis(milliseconds));
    context.run_until_parked();
}

/// Scrolls the pane with the focus down by `rows` and puts its caret at the end of the third line that it shows then, so that typing there leaves the pane
/// at its lines. Returns the first line that it shows, counted from 1.
fn work_further_down(fixture: &EditorFixture, text: &str, rows: usize) -> usize {
    for _ in 0..rows {
        fixture.run("editor.scroll-line-down", &[]);
    }
    let top = first_line_in_view(fixture);
    let offset = line_range(text, top + 2).end.to_string();
    fixture.run("editor.set-selection", &[("anchor", &offset), ("head", &offset)]);
    first_line_in_view(fixture)
}

/// Returns where the element `selector` of the window of `shell` is, or an empty place at the origin when it is not drawn, which fails the test that needs it.
fn bounds(shell: &mut SurfaceShell, selector: &'static str) -> Bounds<Pixels> {
    shell.window.debug_bounds(selector).unwrap_or_default()
}

/// Returns the marks of the symbol at the caret that are in view, as automation reads them.
fn symbol_marks(fixture: &EditorFixture) -> Value {
    fixture.state().pointer("/symbolHighlights/symbol").cloned().unwrap_or_default()
}

/// Returns a class of `count` methods, each in a line of its own.
fn class_with_methods(count: usize) -> String {
    let methods = (0..count).map(|number| format!("    void Method{number}();")).collect::<Vec<_>>().join("\n");
    format!("class Shelf\n{{\n{methods}\n}}\n")
}

/// Returns the editor with a language for C# files that knows declarations and counts how often they are used.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn editor_that_counts() -> Result<(EditorFixture, Arc<FakeLanguageService>), String> {
    let fixture = EditorFixture::new()?;
    let service = Arc::new(FakeLanguageService::default());
    service.count_name("Shelf", ReferenceCount { count: 1, has_more: false });
    let registered: Arc<dyn LanguageService> = Arc::<FakeLanguageService>::clone(&service);
    fixture.context.update(|app| {
        register_language(
            app,
            LanguageSupport {
                can_handle: |path| path.extension().is_some_and(|extension| extension == "cs"),
                structure_provider: Some(Arc::new(FakeStructureProvider)),
                line_comment: None,
                classifier: None,
                language_service: Some(registered),
                indentation_provider: None,
                bracket_pairs: None,
                opening_brace_style: None,
                new_file_contents: None,
            },
        );
    });
    Ok((fixture, service))
}

/// Covers SPLIT-015: the completion list belongs to the pane with the focus, so it closes when the focus goes to the other pane, and writes nothing.
#[test]
fn next_split_pane_when_the_completion_list_is_open_should_close_it_and_write_nothing() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let service = Arc::new(FakeLanguageService::default());
    let item = CompletionItemFixture::default().create_with(CompletionItemOverrides {
        display_text: Override::Fixed("plot".to_owned()),
        kind: Override::Fixed(CompletionItemKind::LocalOrParameter),
        ..CompletionItemOverrides::default()
    });
    service.offer_completions(vec![item]);
    fixture.classify_csharp_semantically_with(&service);
    fixture.open("Garden.cs", "\n").expect("the file can be opened");
    fixture.run(SPLIT, &[]);
    fixture.type_text("pl");
    let opened = fixture.completion_list();

    // Act
    let outcome = fixture.run(NEXT_PANE, &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_ne!(opened, Value::Null, "the list is open at the caret of the lower pane");
    assert_eq!(fixture.completion_list(), Value::Null);
    assert_eq!(fixture.text(), "pl\n", "nothing of the list was written");
    assert_eq!(split_at(&fixture, "/focusedPane"), json!("upper"));
}

/// Covers SPLIT-015 and SPLIT-013: the context menu belongs to the pane with the focus. It fails because the menu that was opened in one pane stays open
/// when the other pane gets the focus, so that its rows, such as Cut and Paste, then act on the carets of a pane that the menu was not opened for.
#[test]
fn next_split_pane_when_the_context_menu_is_open_should_close_it() {
    // Arrange
    let mut shell = SurfaceShell::new("notes.txt", &numbered_lines(200)).expect("the window can be opened");
    shell.run(SPLIT, &[]);
    shell.draw();
    let position = bounds(&mut shell, "editor-pane-lower").center();
    let modifiers = Modifiers::none();
    shell.window.simulate_event(MouseDownEvent { button: MouseButton::Right, position, modifiers, click_count: 1, first_mouse: false });
    shell.window.simulate_event(MouseUpEvent { button: MouseButton::Right, position, modifiers, click_count: 1 });
    shell.draw();
    shell.draw();
    let opened = shell.fixture.state().get("isContextMenuOpen").cloned();

    // Act
    let outcome = shell.fixture.run(NEXT_PANE, &[]);
    shell.draw();

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(opened, Some(json!(true)), "the menu is open in the lower pane");
    assert_eq!(split_at(&shell.fixture, "/focusedPane"), json!("upper"));
    assert_eq!(shell.fixture.state().get("isContextMenuOpen"), Some(&json!(false)), "the menu of the pane that lost the focus is closed");
}

/// Covers SPLIT-022 and SPLIT-015: Ctrl with the wheel zooms the pane under the pointer and leaves the pane with the focus as it is. It fails because
/// zooming the pane without the focus brings the marks up to date as if the caret of that pane were the document's, so the marks of the symbol at the
/// caret of the pane with the focus go away and are asked for again.
#[test]
fn pane_when_the_wheel_turns_with_ctrl_over_the_pane_without_the_focus_should_keep_the_marks_of_the_symbol_at_the_caret() {
    // Arrange
    let mut shell = SurfaceShell::new("notes.txt", "notes\n").expect("the window can be opened");
    let service = Arc::new(FakeLanguageService::default());
    service.highlight_name("Cart");
    shell.fixture.classify_csharp_semantically_with(&service);
    shell.fixture.open("Cart.cs", CART).expect("the file can be opened");
    shell.draw();
    shell.run("editor.set-selection", &[("anchor", "20"), ("head", "20")]);
    wait(&shell.fixture.context, 200);
    shell.run(SPLIT, &[]);
    shell.draw();
    let before = (symbol_marks(&shell.fixture), service.highlight_calls().len());
    let position = bounds(&mut shell, "editor-pane-upper").center();

    // Act
    shell.window.simulate_event(ScrollEvent {
        position,
        delta: ScrollDelta::Lines(point(0.0, 1.0)),
        modifiers: Modifiers::control(),
        ..ScrollEvent::default()
    });
    shell.draw();
    let at_once = symbol_marks(&shell.fixture);
    wait(&shell.fixture.context, 1_000);
    shell.draw();

    // Assert
    let marks_of_cart = json!([
        { "start": 7, "end": 11, "kind": "definition" },
        { "start": 18, "end": 22, "kind": "reference" },
        { "start": 33, "end": 37, "kind": "reference" },
    ]);
    assert_eq!(before, (marks_of_cart.clone(), 1), "the symbol at the caret of the lower pane is marked");
    assert_eq!((split_at(&shell.fixture, "/panes/0/zoomPercent"), split_at(&shell.fixture, "/panes/1/zoomPercent")), (json!(110), json!(100)));
    assert_eq!(at_once, marks_of_cart, "the marks stay while the other pane is zoomed");
    assert_eq!(service.highlight_calls().len(), 1, "what is marked is not asked for again");
}

/// Covers SPLIT-015: both panes draw the reference hints for their own lines. It fails because the numbers are counted only for the lines that the pane
/// with the focus shows and the screenful below them, so the hints of the other pane keep the numbers of the code as it was, or none.
#[test]
fn insert_text_when_the_panes_show_different_lines_should_count_the_references_for_the_hints_of_both_panes() {
    // Arrange
    let (fixture, service) = editor_that_counts().expect("the shell can be set up");
    let text = class_with_methods(300);
    fixture.open("Shelf.cs", &text).expect("the file can be opened");
    fixture.wait_for_whole_semantic_classification(&service);
    fixture.run(SPLIT, &[]);
    let lower_top = work_further_down(&fixture, &text, 400);
    fixture.wait_for_whole_semantic_classification(&service);
    let known = service.count_calls().len();

    // Act
    let outcome = fixture.run("editor.insert-text", &[("text", " ")]);
    fixture.wait_for_whole_semantic_classification(&service);
    wait(&fixture.context, 2_100);

    // Assert
    let asked: Vec<String> = service.count_calls().into_iter().skip(known).map(|(_, name, _)| name).collect();
    // The method of the line with the caret, the third line that the lower pane shows: the first method is on line 3.
    let in_lower = format!("Method{}", lower_top.saturating_sub(1));
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(split_at(&fixture, "/panes/0/firstVisibleLine"), json!(1), "the upper pane shows the first lines");
    assert!(lower_top > 100 && first_line_in_view(&fixture) == lower_top, "the lower pane shows lines far below them and stayed there: {lower_top}");
    assert!(asked.contains(&in_lower), "the numbers of the lower pane, which has the focus, are counted again after the edit: {asked:?}");
    assert!(asked.iter().any(|name| name == "Shelf"), "the numbers of the upper pane are counted again too: {asked:?}");
}

/// Covers SPLIT-015: both panes draw the inheritance margin for their own lines. It fails because the margin is asked for only for the lines that the pane
/// with the focus shows and the screenful below them, so after an edit the icons beside the lines of the other pane are gone until it gets the focus.
#[test]
fn insert_text_when_the_panes_show_different_lines_should_ask_for_the_inheritance_margin_of_both_panes() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let service = Arc::new(FakeLanguageService::default());
    fixture.classify_csharp_semantically_with(&service);
    let text = numbered_lines(2_000);
    fixture.open("Lines.cs", &text).expect("the file can be opened");
    fixture.settle();
    fixture.run(SPLIT, &[]);
    let lower_top = work_further_down(&fixture, &text, 1_000);
    wait(&fixture.context, 1_000);
    let known = service.inheritance_calls().len();

    // Act
    let outcome = fixture.run("editor.insert-text", &[("text", " ")]);
    wait(&fixture.context, 1_000);

    // Assert
    let asked: Vec<Range<usize>> = service.inheritance_calls().into_iter().skip(known).map(|(_, _, range, _)| range.start.get()..range.end.get()).collect();
    let in_lower = line_range(&text, lower_top + 2).start;
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(split_at(&fixture, "/panes/0/firstVisibleLine"), json!(1), "the upper pane shows the first lines");
    assert!(lower_top > 500 && first_line_in_view(&fixture) == lower_top, "the lower pane shows lines far below them and stayed there: {lower_top}");
    assert!(asked.iter().any(|range| range.contains(&in_lower)), "the lines of the lower pane, which has the focus, are asked about after the edit: {asked:?}");
    assert!(asked.iter().any(|range| range.start == 0), "the lines of the upper pane are asked about too: {asked:?}");
}
