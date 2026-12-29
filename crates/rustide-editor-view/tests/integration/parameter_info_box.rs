//! Integration tests for the box about the parameters of a call in a window: where it is, its keys, the pointer on it, and the completion list beside it
//! (specs/editor/parameter-info.md).

use std::sync::Arc;

use gpui::{Bounds, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, px, size};
use rustide_editor::fixtures::FakeStructureProvider;
use rustide_language::{
    CallInformation, DescriptionPart,
    fixtures::{CompletionItemFixture, FakeLanguageService},
};
use rustide_theme::Theme;
use serde_json::{Value, json};

use crate::{
    parameter_info::{ADD, BODY, OPEN, SHOP, call},
    symbol_information::PointerShell,
    text_surface_shell::{SurfaceShell, surface_of},
};

/// The debug selector of the box.
const BOX: &str = "parameter-info";

/// The debug selector of the completion list.
const LIST: &str = "completion-list";

/// A way to leave the editor.
type LeaveEditor = fn(&mut PointerShell);

/// Opens `text` in a window, with a language that knows `known` and the caret at `caret`.
///
/// # Panics
///
/// Panics when the document cannot be opened, which makes the test fail.
#[expect(clippy::expect_used, reason = "a document that does not open must fail the test that needs it")]
fn open(text: &str, caret: usize, known: CallInformation) -> PointerShell {
    let mut shell = SurfaceShell::new("Other.txt", "nothing\n").expect("the document opens");
    let service = Arc::new(FakeLanguageService::default());
    service.describe_call(known, ')');
    shell.fixture.classify_csharp_semantically_with(&service);
    shell.fixture.register_structure_provider(|path| path.extension().is_some_and(|extension| extension == "cs"), Arc::new(FakeStructureProvider));
    shell.fixture.open("Shop.cs", text).expect("the file opens");
    shell.surface = surface_of(&shell.fixture).expect("the document shows a text");
    shell.draw();
    let mut opened = PointerShell { shell, service };
    opened.put_caret(caret);
    opened
}

/// Types `text` one character at a time.
fn type_text(shell: &mut PointerShell, text: &str) {
    shell.shell.fixture.type_text(text);
    shell.shell.draw();
}

/// Returns the index of the overload that the box shows, or `None` while none is open.
fn shown_overload(shell: &PointerShell) -> Option<u64> {
    shell.shell.fixture.state().pointer("/parameterInfo/shownOverload").and_then(Value::as_u64)
}

/// Returns whether the completion list is open.
fn is_list_open(shell: &PointerShell) -> bool {
    shell.shell.fixture.completion_list() != Value::Null
}

/// Covers PARAMINFO-005: below the line, from the first character of the called expression on, and it does not move while arguments are typed.
#[test]
fn box_when_open_should_be_below_the_line_at_the_called_expression() {
    // Arrange
    let mut shell = open(SHOP, BODY, call("Add", 0, ADD));

    // Act
    type_text(&mut shell, "Add(");
    let drawn = shell.drawn(BOX).expect("the box is drawn");
    type_text(&mut shell, "1, 2");
    let later = shell.drawn(BOX).expect("the box is drawn");

    // Assert
    let name = shell.place((BODY, BODY + 3));
    assert_eq!(drawn.left().round(), name.left().round());
    assert_eq!((drawn.top() - name.bottom()).round(), px(Theme::dark().metrics.parameter_info_line_gap.get()));
    assert_eq!(later.origin, drawn.origin);
}

/// Covers PARAMINFO-005: where the window has no room below, the box goes above the line.
#[test]
fn box_when_the_window_ends_below_the_line_should_be_above_it() {
    // Arrange
    let mut documented = call("Add", 0, ADD);
    let long = "All that there is to say.\n".repeat(9);
    documented.overloads.iter_mut().for_each(|overload| overload.documentation = vec![DescriptionPart { text: long.clone(), classification: None }]);
    let lines = "\n".repeat(60);
    let caret = BODY + 60;
    let moved = |place: rustide_text::ByteOffset| rustide_text::ByteOffset::new(place.get() + 60);
    let known = CallInformation { start: moved(documented.start), open: moved(documented.open), ..documented };
    let mut shell = open(&SHOP.replacen("{\n", &format!("{{\n{lines}"), 1), caret, known);
    shell.shell.window.simulate_resize(size(px(1_600.0), px(400.0)));
    shell.shell.draw();
    shell.put_caret(caret);

    // Act
    type_text(&mut shell, "Add(");

    // Assert
    let (drawn, name) = (shell.drawn(BOX).expect("the box is drawn"), shell.place((caret, caret + 3)));
    let window = px(400.0);
    assert!(drawn.bottom() <= window && (drawn.top() >= name.bottom() || drawn.bottom() <= name.top()), "{drawn:?} beside {name:?}");
}

/// Covers PARAMINFO-003 and PARAMINFO-008: the keys belong to the completion list while it is open, then to the box, and then to the text again.
#[test]
fn keys_when_the_completion_list_is_open_should_belong_to_it_first() {
    // Arrange
    let mut shell = open(SHOP, BODY, call("Add", 0, ADD));
    shell.service.offer_completions(vec![CompletionItemFixture::default().create(), CompletionItemFixture::default().create()]);
    type_text(&mut shell, "Add(");
    let both = (is_list_open(&shell), shown_overload(&shell));

    // Act
    shell.press_keys("down");
    let down_in_list = (is_list_open(&shell), shown_overload(&shell));
    shell.press_keys("escape");
    let without_list = (is_list_open(&shell), shown_overload(&shell));
    shell.press_keys("down");
    let next = shown_overload(&shell);
    shell.press_keys("up");
    shell.press_keys("up");
    let around = shown_overload(&shell);
    shell.press_keys("escape");
    let closed = shown_overload(&shell);

    // Assert
    assert_eq!((both, down_in_list), ((true, Some(0)), (true, Some(0))));
    assert_eq!(without_list, (false, Some(0)), "the first Esc closes only the list");
    assert_eq!((next, around, closed), (Some(1), Some(2), None));
}

/// Covers PARAMINFO-008: with a single overload the keys move the caret, which closes the box.
#[test]
fn keys_when_there_is_one_overload_should_move_the_caret() {
    // Arrange
    let mut shell = open(SHOP, BODY, call("Once", 0, &[&["number"]]));
    type_text(&mut shell, "Once(");
    let before = (shown_overload(&shell), shell.shell.fixture.selection());

    // Act
    shell.press_keys("down");

    // Assert
    assert_eq!(before.0, Some(0));
    assert_eq!(shown_overload(&shell), None);
    assert!(shell.shell.fixture.selection() > before.1);
}

/// Covers PARAMINFO-002: both shortcuts open the box.
#[test]
fn shortcuts_when_pressed_in_a_call_should_open_the_box() {
    for keys in ["ctrl-shift-space", "ctrl-k p"] {
        // Arrange
        let text = SHOP.replacen("{\n    \n", "{\n    Add(1)\n", 1);
        let mut shell = open(&text, BODY + 5, call("Add", 0, ADD));

        // Act
        shell.press_keys(keys);

        // Assert
        assert_eq!(shown_overload(&shell), Some(0), "{keys}");
    }
}

/// Covers PARAMINFO-008: a press on an arrow changes the overload and leaves the caret where it is.
#[test]
fn arrows_when_pressed_should_change_the_overload() {
    // Arrange
    let mut shell = open(SHOP, BODY, call("Add", 0, ADD));
    type_text(&mut shell, "Add(");
    let caret = shell.shell.fixture.selection();

    for (arrow, expected) in [("parameter-info-chevron-down", 1), ("parameter-info-chevron-up", 0), ("parameter-info-chevron-up", 2)] {
        // Act
        let position = shell.drawn(arrow).expect("the arrow is drawn").center();
        let modifiers = Modifiers::none();
        shell.shell.window.simulate_event(MouseDownEvent { button: MouseButton::Left, position, modifiers, click_count: 1, first_mouse: false });
        shell.shell.window.simulate_event(MouseUpEvent { button: MouseButton::Left, position, modifiers, click_count: 1 });
        shell.shell.draw();

        // Assert
        assert_eq!(shown_overload(&shell), Some(expected), "{arrow}");
        assert_eq!(shell.shell.fixture.selection(), caret, "{arrow}");
    }
}

/// Covers PARAMINFO-006: the arrows are there only for several overloads.
#[test]
fn box_when_there_is_one_overload_should_have_no_arrows() {
    // Arrange
    let mut shell = open(SHOP, BODY, call("Once", 0, &[&["number"]]));

    // Act
    type_text(&mut shell, "Once(");

    // Assert
    assert!(shell.drawn(BOX).is_some());
    assert_eq!(shell.drawn("parameter-info-overloads"), None);
    assert!(shell.drawn("parameter-info-documentation").is_some() && shell.drawn("parameter-info-parameter").is_some());
}

/// Covers PARAMINFO-011: the list begins below the box.
#[test]
fn completion_list_when_the_box_is_open_should_be_below_it() {
    // Arrange
    let mut shell = open(SHOP, BODY, call("Add", 0, ADD));
    shell.service.offer_completions(vec![CompletionItemFixture::default().create()]);

    // Act
    type_text(&mut shell, "Add(");

    // Assert
    let (drawn, list) = (shell.drawn(BOX).expect("the box is drawn"), shell.drawn(LIST).expect("the list is drawn"));
    assert!(list.top() >= drawn.bottom(), "{list:?} below {drawn:?}");
}

/// Covers the edge case of long signatures and documentation: the box is no wider than the text, and no more than ten lines of documentation are in it.
#[test]
fn box_when_there_is_much_to_say_should_wrap_and_end() {
    // Arrange
    let names: Vec<String> = (0..80).map(|index| format!("parameterNumber{index}")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let mut known = call("Wide", 0, &[&names]);
    let said = "All that there is to say about this. ".repeat(400);
    known.overloads.iter_mut().for_each(|overload| overload.documentation = vec![DescriptionPart { text: said.clone(), classification: None }]);
    let mut shell = open(SHOP, BODY, known);

    // Act
    type_text(&mut shell, "Wide(");

    // Assert
    let height = |bounds: Option<Bounds<Pixels>>| bounds.map_or_default(|drawn| f32::from(drawn.size.height));
    let line = Theme::dark().metrics.parameter_info_line_height.get();
    let drawn = shell.drawn(BOX).expect("the box is drawn");
    assert!(drawn.right() <= px(1_600.0), "{drawn:?}");
    assert!(height(shell.drawn("parameter-info-signature")) > line, "the signature wraps");
    let documentation = height(shell.drawn("parameter-info-documentation"));
    assert!(documentation > line && documentation <= line * 10.0 + 1.0, "{documentation}");
}

/// Covers PARAMINFO-003: the box goes with the focus, with the window and with its line.
#[test]
fn box_when_the_editor_is_left_should_go() {
    // Arrange
    let cases: [(&str, LeaveEditor); 4] = [
        ("another window", |shell| shell.shell.window.deactivate_window()),
        ("another document", |shell| {
            assert!(shell.shell.fixture.open("More.txt", "more\n").is_ok(), "the file opens");
        }),
        ("a click elsewhere", |shell| shell.press(0, MouseButton::Left)),
        ("the context menu", |shell| shell.press_keys("shift-f10")),
    ];

    for (case, leave) in cases {
        let mut shell = open(SHOP, BODY, call("Add", 0, ADD));
        type_text(&mut shell, "Add(");
        assert!(shell.drawn(BOX).is_some(), "case: {case}");

        // Act
        leave(&mut shell);
        shell.shell.draw();

        // Assert
        assert_eq!(shell.drawn(BOX), None, "case: {case}");
        assert_eq!(shown_overload(&shell), None, "case: {case}");
    }
}

/// Covers PARAMINFO-003: scrolling the line out of view closes the box.
#[test]
fn box_when_its_line_scrolls_away_should_go() {
    // Arrange
    let mut shell = open(&format!("{SHOP}{}", "\n".repeat(200)), BODY, call("Add", 0, ADD));
    type_text(&mut shell, "Add(");

    // Act
    for _ in 0..5 {
        shell.shell.run("editor.scroll-line-down", &[]);
    }

    // Assert
    assert_eq!(shell.drawn(BOX), None);
    assert_eq!(shown_overload(&shell), None);
}

/// Covers PARAMINFO-005 in a split editor: the box is in the pane with the keyboard, and goes when the other one gets it.
#[test]
fn box_when_the_editor_is_split_should_belong_to_one_pane() {
    // Arrange
    let mut shell = open(SHOP, BODY, call("Add", 0, ADD));
    shell.shell.run("window.split-editor", &[]);
    shell.put_caret(BODY);

    // Act
    type_text(&mut shell, "Add(");
    let opened = shown_overload(&shell);
    shell.shell.run("window.next-split-pane", &[]);
    let in_other_pane = shown_overload(&shell);

    // Assert
    assert_eq!((opened, in_other_pane), (Some(0), None));
}

/// Covers PARAMINFO-005: the box is not zoomed with the text.
#[test]
fn box_when_the_text_is_zoomed_should_keep_its_size() {
    // Arrange
    let mut shell = open(SHOP, BODY, call("Add", 0, ADD));
    type_text(&mut shell, "Add(");
    let before = shell.drawn(BOX).map(|drawn| drawn.size);

    // Act
    shell.shell.run("editor.set-zoom", &[("percent", "200")]);

    // Assert
    assert!(before.is_some());
    assert_eq!(shell.drawn(BOX).map(|drawn| drawn.size), before);
    assert_eq!(shell.shell.fixture.state().get("zoomPercent"), Some(&json!(200)));
    shell.shell.run(OPEN, &[]);
    assert_eq!(shown_overload(&shell), Some(0));
}

/// Covers PARAMINFO-003 and PARAMINFO-005: of a split document only the pane with the keyboard has the box, and it goes when the other pane gets the keyboard.
#[test]
fn box_when_the_document_is_split_should_belong_to_the_pane_with_the_keyboard() {
    // Arrange
    let mut shell = open(SHOP, BODY, call("Add", 0, ADD));
    shell.shell.run("window.split-editor", &[]);
    type_text(&mut shell, "Add(");
    let before = (shown_overload(&shell), shell.drawn(BOX).is_some());

    // Act
    shell.shell.run("window.next-split-pane", &[]);
    shell.shell.draw();

    // Assert
    assert_eq!(before, (Some(0), true));
    assert_eq!((shown_overload(&shell), shell.drawn(BOX)), (None, None));
    assert!(shell.shell.fixture.text().contains("Add("), "both panes show the typed text");
}
