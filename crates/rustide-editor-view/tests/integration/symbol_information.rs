//! Integration tests for the box with information about the name under the pointer or at the caret: when it opens and closes, what it shows, where it is, and
//! its settings (specs/editor/symbol-information.md).

use std::{slice, sync::Arc, time::Duration};

use gpui::{Bounds, Modifiers, MouseButton, MouseDownEvent, MouseExitEvent, MouseUpEvent, Pixels, Point, ScrollDelta, ScrollEvent, point, px, size};
use rustide_commands::{CommandAvailability, CommandOutcome};
use rustide_language::{
    Accessibility, CompletionItemKind, DescriptionPart, Diagnostic, DiagnosticSeverity, DocumentDiagnostics, InformationSection, InformationSectionKind,
    LanguageServiceError, SymbolInformation,
    fixtures::{CompletionItemFixture, FakeLanguageService},
};
use rustide_theme::Theme;
use rustide_user_interface::to_color;
use serde_json::{Value, json};

use crate::{
    editor_fixture::EditorFixture,
    text_surface_shell::{LOWER, SurfaceShell, lower_fill, offsets, surface_of},
};

/// The setting that opens the box for the pointer.
pub(crate) const SHOW_ON_HOVER: &str = "editor.show-symbol-information-on-hover";

/// The setting of the remarks.
const SHOW_REMARKS: &str = "editor.show-remarks-in-symbol-information";

/// The debug selector of the box.
const BOX: &str = "symbol-information";

/// How long the pointer rests before the box opens, in milliseconds.
pub(crate) const REST: u64 = 100;

/// A file of our own with the type `Cart` at 7, 18 and 33, `cart` at 23 and `other` at 38.
pub(crate) const SAMPLE: &str = "\nclass Cart\n{\n    Cart cart;\n    Cart other;\n}\n";

/// The first use of `Cart` in [`SAMPLE`].
pub(crate) const CART: (usize, usize) = (18, 22);

/// The variable `cart` in [`SAMPLE`].
pub(crate) const VARIABLE: (usize, usize) = (23, 27);

/// What a test does with a shell.
pub(crate) type Deed = fn(&mut PointerShell);

/// Returns a section of `kind` with the plain text `text`.
fn section(kind: InformationSectionKind, text: &str) -> InformationSection {
    InformationSection { kind, parts: vec![DescriptionPart { text: text.to_owned(), classification: None }] }
}

/// Returns information about the name at `range` with `sections`.
fn information(range: (usize, usize), sections: Vec<InformationSection>) -> SymbolInformation {
    SymbolInformation { range: offsets(range.0..range.1), kind: Some(CompletionItemKind::Class), accessibility: Some(Accessibility::Internal), sections }
}

/// Returns what the state says while the box about the name at `range` is open with the signature `signature` only.
pub(crate) fn open_box(range: (usize, usize), signature: &str) -> Value {
    json!({ "start": range.0, "end": range.1, "kind": "class", "sections": [{ "kind": "signature", "text": signature }] })
}

/// Returns what the state says while the box tells only that [`CART`] is wrong.
fn error_box() -> Value {
    json!({ "start": CART.0, "end": CART.1, "kind": null, "sections": [{ "kind": "diagnostic", "text": "CS0246: Nothing is called so." }] })
}

/// Returns the box of `fixture`'s document, as automation reads it, or text when the state says nothing about it.
fn shown(fixture: &EditorFixture) -> Value {
    fixture.state().get("symbolInformation").cloned().unwrap_or_else(|| json!("missing"))
}

/// The main window with a document, a language that can describe its names, and a pointer.
pub(crate) struct PointerShell {
    /// The window and the document.
    pub(crate) shell: SurfaceShell,
    /// The language.
    pub(crate) service: Arc<FakeLanguageService>,
}

impl PointerShell {
    /// Opens `text` with a language that describes the names of `known`.
    ///
    /// # Panics
    ///
    /// Panics when the document cannot be opened, which makes the test fail.
    fn new(text: &str, known: Vec<SymbolInformation>) -> Self {
        let service = FakeLanguageService::default();
        for each in known {
            service.describe_symbol(each);
        }
        Self::with_service(text, service)
    }

    /// Opens `text` with the language of `service`.
    ///
    /// # Panics
    ///
    /// Panics when the document cannot be opened, which makes the test fail.
    #[expect(clippy::expect_used, reason = "a document that does not open must fail the test that needs it")]
    pub(crate) fn with_service(text: &str, service: FakeLanguageService) -> Self {
        let mut shell = SurfaceShell::new("Other.txt", "nothing\n").expect("the document opens");
        let service = Arc::new(service);
        shell.fixture.classify_csharp_semantically_with(&service);
        shell.fixture.open("Cart.cs", text).expect("the file opens");
        shell.surface = surface_of(&shell.fixture).expect("the document shows a text");
        shell.draw();
        Self { shell, service }
    }

    /// Opens [`SAMPLE`] with a language that describes `Cart` at [`CART`] and `cart` at [`VARIABLE`].
    pub(crate) fn with_sample() -> Self {
        let signature = |text| vec![section(InformationSectionKind::Signature, text)];
        Self::new(SAMPLE, vec![information(CART, signature("class Cart")), information(VARIABLE, signature("Cart cart"))])
    }

    /// Opens [`SAMPLE`] with a language that describes no name but says that the one at [`CART`] is wrong.
    fn with_an_error_only() -> Self {
        Self::with_an_error_at(CART)
    }

    /// Opens [`SAMPLE`] with a language that describes no name but says that something is wrong at `place`.
    pub(crate) fn with_an_error_at(place: (usize, usize)) -> Self {
        let service = FakeLanguageService::default();
        service.report_diagnostics(DocumentDiagnostics {
            diagnostics: vec![Diagnostic {
                range: offsets(place.0..place.1),
                severity: DiagnosticSeverity::Error,
                id: "CS0246".into(),
                message: "Nothing is called so.".into(),
                help_address: None,
            }],
            ..DocumentDiagnostics::default()
        });
        let mut shell = Self::with_service(SAMPLE, service);
        // What is wrong is asked for once the text has its colors.
        shell.wait(1_000);
        shell
    }

    /// Returns where the text from `start` to `end` is in the window.
    ///
    /// # Panics
    ///
    /// Panics when it is out of view, which makes the test fail.
    #[expect(clippy::expect_used, reason = "a place that is not in view must fail the test that needs it")]
    pub(crate) fn place(&mut self, (start, end): (usize, usize)) -> Bounds<Pixels> {
        self.shell.mark(&LOWER, slice::from_ref(&(start..end)));
        let painted = self.shell.painted(lower_fill).first().map(|quad| quad.bounds).expect("the text is in view");
        self.shell.update(|surface, app| surface.set_marks(&LOWER, None, app));
        let scale = self.shell.window.update(|window, _| window.scale_factor());
        painted.map(|length| px(length.as_f32() / scale))
    }

    /// Moves the pointer to `position`, with `button` held.
    pub(crate) fn move_to(&mut self, position: Point<Pixels>, button: Option<MouseButton>) {
        self.shell.window.simulate_mouse_move(position, button, Modifiers::none());
        self.shell.draw();
    }

    /// Moves the pointer to the middle of the character at `offset`.
    pub(crate) fn hover(&mut self, offset: usize) {
        let position = self.place((offset, offset + 1)).center();
        self.move_to(position, None);
    }

    /// Presses and releases `button` on the character at `offset`.
    pub(crate) fn press(&mut self, offset: usize, button: MouseButton) {
        let position = self.place((offset, offset + 1)).center();
        let modifiers = Modifiers::none();
        self.shell.window.simulate_event(MouseDownEvent { button, position, modifiers, click_count: 1, first_mouse: false });
        self.shell.window.simulate_event(MouseUpEvent { button, position, modifiers, click_count: 1 });
        self.shell.draw();
    }

    /// Presses `keys`.
    pub(crate) fn press_keys(&mut self, keys: &str) {
        self.shell.window.simulate_keystrokes(keys);
        self.shell.draw();
    }

    /// Lets `milliseconds` pass.
    pub(crate) fn wait(&mut self, milliseconds: u64) {
        self.shell.fixture.context.executor().advance_clock(Duration::from_millis(milliseconds));
        self.shell.draw();
    }

    /// Rests the pointer on the character at `offset` until a box can open.
    pub(crate) fn rest_on(&mut self, offset: usize) {
        self.hover(offset);
        self.wait(REST);
    }

    /// Puts the caret at `offset`.
    pub(crate) fn put_caret(&mut self, offset: usize) {
        self.shell.run("editor.set-selection", &[("anchor", &offset.to_string()), ("head", &offset.to_string())]);
    }

    /// Chooses whether the setting `name` is on.
    pub(crate) fn choose(&mut self, name: &'static str, is_on: bool) {
        self.shell.fixture.choose_setting(name, json!(is_on));
        self.shell.draw();
    }

    /// Returns the box, as automation reads it.
    pub(crate) fn shown(&self) -> Value {
        shown(&self.shell.fixture)
    }

    /// Returns where what has the debug selector `selector` is drawn.
    pub(crate) fn drawn(&mut self, selector: &'static str) -> Option<Bounds<Pixels>> {
        self.shell.window.debug_bounds(selector)
    }

    /// Returns the places that the language was asked about.
    pub(crate) fn asked(&self) -> Vec<usize> {
        self.service.information_calls().iter().map(|(_, _, position)| position.get()).collect()
    }
}

/// Covers SYMINFO-001 and SYMINFO-032: nothing is asked before the pointer has rested, and the caret does not move.
#[test]
fn pointer_move_when_it_rests_on_a_name_should_open_the_box_after_a_tenth_of_a_second() {
    // Arrange
    let mut shell = PointerShell::with_sample();
    let selection = shell.shell.fixture.selection();

    // Act
    shell.hover(20);
    shell.wait(REST - 1);
    let too_early = (shell.shown(), shell.asked().len());
    shell.wait(1);

    // Assert
    assert_eq!(too_early, (Value::Null, 0));
    assert_eq!(shell.shown(), open_box(CART, "class Cart"));
    assert_eq!(shell.asked(), [20]);
    assert!(shell.drawn(BOX).is_some());
    assert_eq!(shell.shell.fixture.selection(), selection);
}

/// Covers SYMINFO-001: the pointer has to rest, so each movement on the name starts the time again.
#[test]
fn pointer_move_when_it_goes_on_in_the_name_should_wait_until_it_rests() {
    // Arrange
    let mut shell = PointerShell::with_sample();
    shell.hover(19);
    shell.wait(REST * 3 / 4);

    // Act
    shell.hover(20);
    shell.wait(REST * 3 / 4);
    let while_moving = shell.shown();
    shell.wait(REST / 4);

    // Assert
    assert_eq!(while_moving, Value::Null);
    assert_eq!(shell.shown(), open_box(CART, "class Cart"));
    assert_eq!(shell.asked().len(), 1);
}

/// Covers SYMINFO-001: the window needs no focus, so that one can read in it while working in another program.
#[test]
fn pointer_move_when_another_window_has_the_focus_should_open_the_box() {
    // Arrange
    let mut shell = PointerShell::with_sample();
    shell.shell.window.deactivate_window();
    shell.shell.draw();

    // Act
    shell.rest_on(20);

    // Assert
    assert_eq!(shell.shown(), open_box(CART, "class Cart"));
    assert!(shell.drawn(BOX).is_some());
}

/// Covers SYMINFO-001: a name that is marked and selected has its box too.
#[test]
fn pointer_move_when_the_name_is_selected_should_open_the_box() {
    // Arrange
    let mut shell = PointerShell::with_sample();
    shell.service.highlight_name("Cart");
    shell.shell.run("editor.set-selection", &[("anchor", "18"), ("head", "22")]);
    shell.wait(REST);

    // Act
    shell.rest_on(20);

    // Assert
    assert_eq!(shell.shown(), open_box(CART, "class Cart"));
    assert_eq!(shell.shell.fixture.selection(), (18, 22));
}

/// Covers SYMINFO-002: the box stays on the name, in the box and on the way between them, and is not asked for again.
#[test]
fn pointer_move_when_the_box_is_open_should_keep_it_on_the_name_and_in_the_box() {
    // Arrange
    let mut shell = PointerShell::with_sample();
    shell.rest_on(19);
    let name = shell.place(CART);
    let shown_box = shell.drawn(BOX).expect("the box is drawn");
    let between = point(shown_box.left() + px(1.0), (name.bottom() + shown_box.top()) / 2.0);
    let cases = [("elsewhere in the name", point(name.right() - px(1.0), name.center().y)), ("on the way", between), ("in the box", shown_box.center())];

    for (case, position) in cases {
        // Act
        shell.move_to(position, None);
        shell.wait(REST);

        // Assert
        assert_eq!(shell.shown(), open_box(CART, "class Cart"), "case: {case}");
        assert_eq!(shell.drawn(BOX), Some(shown_box), "case: {case}: it does not move");
        assert_eq!(shell.asked().len(), 1, "case: {case}");
    }
}

/// Returns what closes the box about [`CART`] at once, each with its name.
#[expect(clippy::expect_used, reason = "a file that does not open must fail the test that needs it")]
pub(crate) fn closing_deeds() -> [(&'static str, Deed); 12] {
    [
        ("the pointer goes to a place without text", |shell| shell.hover(15)),
        ("the pointer goes to the line above", |shell| {
            let name = shell.place(CART);
            shell.move_to(point(name.left(), name.top() - px(1.0)), None);
        }),
        ("typing", |shell| shell.shell.run("editor.insert-text", &[("text", "x")])),
        ("the text changes", |shell| shell.shell.run("edit.line-delete", &[])),
        ("a click on the name", |shell| shell.press(20, MouseButton::Left)),
        ("a press of the right button elsewhere", |shell| shell.press(36, MouseButton::Right)),
        ("scrolling", |shell| shell.shell.run("editor.scroll-line-down", &[])),
        ("the wheel", |shell| {
            let (position, delta) = (shell.place(CART).center(), ScrollDelta::Lines(point(0.0, -1.0)));
            shell.shell.window.simulate_event(ScrollEvent { position, delta, ..ScrollEvent::default() });
            shell.shell.draw();
        }),
        ("Escape", |shell| shell.press_keys("escape")),
        ("the window is left", |shell| {
            shell.shell.window.deactivate_window();
            shell.shell.draw();
        }),
        ("the pointer leaves the window", |shell| {
            let position = point(px(-1.0), px(5.0));
            shell.shell.window.simulate_event(MouseExitEvent { position, pressed_button: None, modifiers: Modifiers::none() });
            shell.shell.draw();
        }),
        ("another document was shown", |shell| {
            for (name, text) in [("Next.cs", "class Next\n"), ("Cart.cs", SAMPLE)] {
                shell.shell.fixture.open(name, text).expect("the file opens");
                shell.shell.draw();
            }
        }),
    ]
}

/// Covers SYMINFO-002: what closes the box at once.
#[test]
fn box_when_something_else_happens_should_close() {
    for (case, deed) in closing_deeds() {
        // Arrange
        let mut shell = PointerShell::with_sample();
        shell.rest_on(20);
        assert_eq!(shell.shown(), open_box(CART, "class Cart"), "case: {case}");

        // Act
        deed(&mut shell);

        // Assert
        assert_eq!(shell.shown(), Value::Null, "case: {case}");
        assert_eq!(shell.drawn(BOX), None, "case: {case}");
    }
}

/// Covers DIAG-032 and SYMINFO-002: a box that tells only what is wrong closes for the same reasons.
#[test]
fn box_of_a_diagnostic_when_something_else_happens_should_close() {
    for (case, deed) in closing_deeds() {
        // Arrange
        let mut shell = PointerShell::with_an_error_only();
        shell.rest_on(20);
        assert_eq!(shell.shown(), error_box(), "case: {case}");
        assert!(shell.drawn(BOX).is_some(), "case: {case}");

        // Act
        deed(&mut shell);

        // Assert
        assert_eq!(shell.shown(), Value::Null, "case: {case}");
        assert_eq!(shell.drawn(BOX), None, "case: {case}");
    }
}

/// Covers DIAG-032 and SYMINFO-002: the pointer may go into the box, and it opens again for one that comes back.
#[test]
fn box_of_a_diagnostic_when_the_pointer_goes_into_it_should_stay() {
    // Arrange
    let mut shell = PointerShell::with_an_error_only();
    shell.rest_on(20);
    let drawn = shell.drawn(BOX).expect("the box is drawn");

    // Act
    shell.move_to(drawn.center(), None);
    let inside = shell.shown();
    shell.hover(15);
    let outside = shell.shown();
    shell.rest_on(20);

    // Assert
    assert_eq!((inside, outside, shell.shown()), (error_box(), Value::Null, error_box()));
}

/// Covers DIAG-023 and DIAG-033: a space and an empty line have a box where the line of an empty place is, for the pointer and for the caret.
#[test]
fn box_of_a_diagnostic_when_its_line_is_under_no_text_should_open_there() {
    let cases: [(&str, usize, Deed); 3] = [
        ("the pointer on the character behind the space", 17, |shell| shell.rest_on(17)),
        ("the caret behind the space", 17, |shell| {
            shell.put_caret(17);
            shell.shell.run("edit.quick-info", &[]);
        }),
        ("the caret on an empty line", 0, |shell| {
            shell.put_caret(0);
            shell.shell.run("edit.quick-info", &[]);
        }),
    ];
    for (case, place, deed) in cases {
        // Arrange
        let mut shell = PointerShell::with_an_error_at((place, place));

        // Act
        deed(&mut shell);
        shell.shell.draw();

        // Assert
        let shown = shell.shown();
        assert_eq!((shown.get("start"), shown.get("end")), (Some(&json!(place)), Some(&json!(place))), "case: {case}");
        assert!(shell.drawn(BOX).is_some(), "case: {case}");
    }
}

/// Covers DIAG-032 and SYMINFO-003: the completion list closes the box, and none opens beside it.
#[test]
fn box_of_a_diagnostic_when_the_completion_list_opens_should_close() {
    // Arrange
    let mut shell = PointerShell::with_an_error_only();
    shell.service.offer_completions(CompletionItemFixture::default().create_many(3));
    shell.put_caret(17);
    shell.rest_on(20);
    let before = shell.shown();

    // Act
    shell.shell.run("edit.list-members", &[]);
    shell.shell.fixture.wait_for_completion();
    let with_the_list = (shell.shell.fixture.completion_list().is_null(), shell.shown());
    shell.hover(15);
    shell.rest_on(20);

    // Assert
    assert_eq!(before, error_box());
    assert_eq!(with_the_list, (false, Value::Null));
    assert_eq!(shell.shown(), Value::Null);
}

/// Covers SYMINFO-002: the box of the next name follows that of the last.
#[test]
fn pointer_move_when_it_goes_to_another_name_should_open_the_box_of_that_one() {
    // Arrange
    let mut shell = PointerShell::with_sample();
    shell.rest_on(20);

    // Act
    shell.hover(25);
    let at_once = shell.shown();
    shell.wait(REST);

    // Assert
    assert_eq!(at_once, Value::Null);
    assert_eq!(shell.shown(), open_box(VARIABLE, "Cart cart"));
}

/// Covers SYMINFO-002: Escape closes only the box while there is one, and does what it always does afterwards.
#[test]
fn escape_when_the_box_is_open_should_close_only_the_box() {
    // Arrange
    let mut shell = PointerShell::with_sample();
    shell.shell.run("editor.set-selection", &[("anchor", "0"), ("head", "6")]);
    shell.rest_on(20);

    // Act
    shell.press_keys("escape");
    let first = (shell.shown(), shell.shell.fixture.selection());
    shell.press_keys("escape");

    // Assert
    assert_eq!(first, (Value::Null, (0, 6)));
    assert_eq!(shell.shell.fixture.selection(), (6, 6));
}

/// Covers SYMINFO-002: there is nothing to close without a box.
#[test]
fn close_quick_info_when_no_box_is_open_should_fail() {
    // Arrange
    let shell = PointerShell::with_sample();

    // Act
    let outcome = shell.shell.fixture.run("edit.close-quick-info", &[]);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Failed { .. }), "unexpected outcome: {outcome:?}");
}

/// Covers SYMINFO-003: what keeps the box from opening, and that nothing is asked for it.
#[test]
fn pointer_move_when_no_box_may_open_should_ask_nothing() {
    let cases: [(&str, Deed); 5] = [
        ("a held button", |shell| {
            let position = shell.place(CART).center();
            shell.move_to(position, Some(MouseButton::Left));
        }),
        ("the space before a name", |shell| shell.hover(15)),
        ("behind the end of a line", |shell| {
            let line_end = shell.place((27, 28));
            shell.move_to(point(line_end.right() + px(60.0), line_end.center().y), None);
        }),
        ("below the last line", |shell| {
            let brace = shell.place((12, 13));
            shell.move_to(point(brace.center().x, brace.bottom() + px(400.0)), None);
        }),
        ("a press while it rests", |shell| {
            shell.hover(20);
            shell.wait(REST / 2);
            shell.press(20, MouseButton::Left);
        }),
    ];
    for (case, deed) in cases {
        // Arrange
        let mut shell = PointerShell::with_sample();

        // Act
        deed(&mut shell);
        shell.wait(2 * REST);

        // Assert
        assert_eq!(shell.shown(), Value::Null, "case: {case}");
        assert_eq!(shell.asked(), Vec::<usize>::new(), "case: {case}");
    }
}

/// Covers SYMINFO-003: no box opens beside the completion list, and the list closes one that is open.
#[test]
fn pointer_move_when_the_completion_list_is_open_should_open_no_box() {
    // Arrange
    let mut shell = PointerShell::with_sample();
    shell.service.offer_completions(CompletionItemFixture::default().create_many(3));
    shell.put_caret(17);
    shell.rest_on(20);
    let before = shell.shown();

    // Act
    shell.shell.run("edit.list-members", &[]);
    shell.shell.fixture.wait_for_completion();
    let with_the_list = (shell.shell.fixture.completion_list().is_null(), shell.shown());
    shell.rest_on(25);

    // Assert
    assert_eq!(before, open_box(CART, "class Cart"));
    assert_eq!(with_the_list, (false, Value::Null));
    assert_eq!(shell.shown(), Value::Null);
    assert_eq!(shell.asked(), [20]);
}

/// Covers SYMINFO-004: answers of no use open nothing and say nothing.
#[test]
fn answer_when_it_is_of_no_use_should_open_no_box() {
    let of = |range, sections| Ok(Some(information(range, sections)));
    let signature = || vec![section(InformationSectionKind::Signature, "class Cart")];
    let cases = [
        ("a failure", Err(LanguageServiceError::Unavailable { reason: "the host stopped".to_owned() })),
        ("nothing to describe", Ok(None)),
        ("another name", of(VARIABLE, signature())),
        ("a range behind the text", of((18, 900), signature())),
        ("no sections", of(CART, Vec::new())),
        ("an empty section", of(CART, vec![section(InformationSectionKind::Signature, "")])),
    ];
    for (case, answer) in cases {
        // Arrange
        let mut shell = PointerShell::with_sample();
        shell.service.hold_information();
        let status = shell.shell.fixture.status();
        shell.rest_on(20);

        // Act
        shell.service.answer_information_with(0, answer);
        shell.shell.draw();

        // Assert
        assert_eq!(shell.asked(), [20], "case: {case}");
        assert_eq!(shell.shown(), Value::Null, "case: {case}");
        assert_eq!(shell.drawn(BOX), None, "case: {case}");
        assert_eq!(shell.shell.fixture.status(), status, "case: {case}");
    }
}

/// Covers SYMINFO-004: a request that nobody needs any more is cancelled, and its late answer opens nothing.
#[test]
fn answer_when_the_pointer_has_left_or_the_text_has_changed_should_open_no_box() {
    let cases: [(&str, Deed); 4] = [
        ("another name", |shell| shell.hover(25)),
        ("a new text", |shell| shell.shell.run("editor.insert-text", &[("text", " ")])),
        ("the setting", |shell| shell.choose(SHOW_ON_HOVER, false)),
        ("the command at another place", |shell| {
            shell.put_caret(2);
            shell.shell.run("edit.quick-info", &[]);
        }),
    ];
    for (case, deed) in cases {
        // Arrange
        let mut shell = PointerShell::with_sample();
        shell.service.hold_information();
        shell.rest_on(20);
        let was_cancelled = shell.service.is_information_cancelled(0);

        // Act
        deed(&mut shell);
        shell.service.answer_information(0);
        shell.shell.draw();

        // Assert
        assert!(!was_cancelled && shell.service.is_information_cancelled(0), "case: {case}");
        assert_eq!(shell.shown(), Value::Null, "case: {case}");
    }
}

/// Covers SYMINFO-005 and SYMINFO-020: the keys open the box at once, at the beginning of the name, and the pointer does not close it.
#[test]
fn quick_info_when_the_caret_is_at_a_name_should_open_the_box_at_once() {
    for (keys, caret) in [("ctrl-k ctrl-i", 18), ("ctrl-k i", 20), ("ctrl-k ctrl-i", 22)] {
        // Arrange
        let mut shell = PointerShell::with_sample();
        shell.choose(SHOW_ON_HOVER, false);
        shell.put_caret(caret);

        // Act
        shell.press_keys(keys);

        // Assert
        assert_eq!(shell.shown(), open_box(CART, "class Cart"), "caret: {caret}");
        assert_eq!(shell.asked(), [caret]);
        let (name, shown_box) = (shell.place(CART), shell.drawn(BOX).expect("the box is drawn"));
        assert!((shown_box.left() - name.left()).abs() < px(1.0), "{shown_box:?} {name:?}");
        shell.rest_on(25);
        assert_eq!(shell.shown(), open_box(CART, "class Cart"), "the pointer moved, caret: {caret}");
    }
}

/// Covers SYMINFO-005: the box stays as long as the caret is in the name.
#[test]
fn quick_info_when_the_caret_moves_should_stay_only_in_the_name() {
    // Arrange
    let mut shell = PointerShell::with_sample();
    shell.put_caret(21);
    shell.shell.run("edit.quick-info", &[]);

    // Act
    shell.shell.run("editor.caret-right", &[]);
    let at_the_end = shell.shown();
    shell.shell.run("editor.caret-right", &[]);

    // Assert
    assert_eq!(at_the_end, open_box(CART, "class Cart"));
    assert_eq!(shell.shown(), Value::Null);
}

/// Covers SYMINFO-005 and SYMINFO-032: the command works without a window.
#[test]
fn quick_info_when_nothing_is_drawn_should_open_the_box_for_automation() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell opens");
    let service = Arc::new(FakeLanguageService::default());
    service.describe_symbol(information(CART, vec![section(InformationSectionKind::Signature, "class Cart")]));
    fixture.classify_csharp_semantically_with(&service);
    fixture.open("Cart.cs", SAMPLE).expect("the file opens");
    fixture.run("editor.set-selection", &[("anchor", "19"), ("head", "19")]);

    // Act
    let outcome = fixture.run("edit.quick-info", &[]);
    fixture.settle();

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(shown(&fixture), open_box(CART, "class Cart"));
    assert_eq!(fixture.run("edit.close-quick-info", &[]), CommandOutcome::Completed);
    assert_eq!(shown(&fixture), Value::Null);
    assert_eq!(fixture.command("edit.quick-info").map(|command| command.availability), Some(CommandAvailability::Available));
}

/// Covers SYMINFO-005: the command says why it can do nothing.
#[test]
fn quick_info_when_nothing_can_be_described_should_fail() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell opens");
    fixture.classify_csharp_semantically_with(&Arc::new(FakeLanguageService::default()));
    let cases = [("no text at the caret", "Cart.cs", SAMPLE), ("no language service", "Cart.txt", "Cart")];

    for (case, name, text) in cases {
        fixture.open(name, text).expect("the file opens");

        // Act
        let outcome = fixture.run("edit.quick-info", &[]);

        // Assert
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "case: {case}: {outcome:?}");
        assert_eq!(shown(&fixture), Value::Null, "case: {case}");
    }
}

/// Covers SYMINFO-010 to SYMINFO-013 and SYMINFO-021: the icon stands before the signature, the documentation follows without a gap, and each further part
/// after one.
#[test]
fn box_when_there_are_several_sections_should_show_them_below_each_other() {
    // Arrange
    let sections = vec![
        section(InformationSectionKind::Signature, "class Cart"),
        section(InformationSectionKind::Documentation, "Holds what is bought."),
        section(InformationSectionKind::Remarks, "Not for two people."),
        section(InformationSectionKind::More, "Returns:\n  A cart."),
    ];
    let mut shell = PointerShell::new(SAMPLE, vec![information(CART, sections)]);

    // Act
    shell.rest_on(20);

    // Assert
    let mut place = |selector| shell.drawn(selector).expect("the part is drawn");
    let (whole, icon, text) = (place(BOX), place("symbol-information-icon"), place("symbol-information-signature-text"));
    let (signature, documentation) = (place("symbol-information-signature"), place("symbol-information-documentation"));
    let (remarks, more) = (place("symbol-information-remarks"), place("symbol-information-more"));
    assert!(whole.left() < icon.left() && icon.left() == documentation.left() && icon.right() <= text.left());
    assert_eq!(documentation.top(), signature.bottom());
    assert!(remarks.top() > documentation.bottom());
    assert_eq!(remarks.top() - documentation.bottom(), more.top() - remarks.bottom());
    assert!((more.size.height - signature.size.height * 2.0).abs() < px(0.1), "two lines: {more:?}");
    assert!(whole.bottom() > more.bottom() && whole.right() > documentation.right());
    let state = shell.shown();
    let kinds: Vec<&str> = state["sections"].as_array().into_iter().flatten().filter_map(|each| each["kind"].as_str()).collect();
    assert_eq!(kinds, ["signature", "documentation", "remarks", "more"]);
}

/// Covers SYMINFO-020 and SYMINFO-021: the box is below the line of the name, at the pointer, in its own color.
#[test]
fn box_when_there_is_room_below_should_open_under_the_line_at_the_pointer() {
    // Arrange
    let mut shell = PointerShell::with_sample();
    let (name, pointer) = (shell.place(CART), shell.place((20, 21)).center());

    // Act
    shell.rest_on(20);

    // Assert
    let shown_box = shell.drawn(BOX).expect("the box is drawn");
    assert!(shown_box.top() > name.bottom() && shown_box.top() - name.bottom() < px(2.0), "{shown_box:?} {name:?}");
    assert!((shown_box.left() - pointer.x).abs() < px(1.0), "{shown_box:?} {pointer:?}");
    let fill = to_color(Theme::dark().colors.completion_description_fill);
    let quads = shell.shell.window.update(|window, _| window.painted_quads());
    assert!(quads.iter().any(|quad| quad.background.as_solid() == Some(fill)));
}

/// Covers SYMINFO-020 and SYMINFO-022: where the window ends, the box is moved to the left or cut.
#[test]
fn box_when_the_window_is_small_should_stay_in_it() {
    let (wide, tall) = ("word ".repeat(60), "line\n".repeat(80));
    for (case, text) in [("wide", wide.trim_end()), ("tall", tall.trim_end())] {
        // Arrange
        let mut shell = PointerShell::new(SAMPLE, vec![information(CART, vec![section(InformationSectionKind::Documentation, text)])]);
        let window = size(px(700.0), px(500.0));
        shell.shell.window.simulate_resize(window);
        shell.shell.draw();

        // Act
        shell.rest_on(20);

        // Assert
        let (name, shown_box) = (shell.place(CART), shell.drawn(BOX).expect("the box is drawn"));
        assert!(shown_box.left() >= px(0.0) && shown_box.right() <= window.width, "case: {case}: {shown_box:?}");
        assert!(shown_box.top() >= name.bottom() && shown_box.bottom() <= window.height, "case: {case}: {shown_box:?}");
    }
}

/// Covers SYMINFO-020: without room below, the box is above the line.
#[test]
fn box_when_there_is_no_room_below_should_open_above_the_line() {
    // Arrange
    let text = format!("{}Cart cart;\n", "\n".repeat(200));
    let name = (200, 204);
    let ten_lines = section(InformationSectionKind::Documentation, "a\nb\nc\nd\ne\nf\ng\nh\ni\nj");
    let mut shell = PointerShell::new(&text, vec![information(name, vec![ten_lines])]);
    shell.shell.run("editor.caret-document-end", &[]);

    // Act
    shell.rest_on(201);

    // Assert
    let (line, shown_box) = (shell.place(name), shell.drawn(BOX).expect("the box is drawn"));
    assert!(shown_box.bottom() < line.top() && line.top() - shown_box.bottom() < px(2.0), "{shown_box:?} {line:?}");
}

/// Covers SYMINFO-022: a long line wraps, that of the signature behind the icon's column, and a short one makes a narrow box.
#[test]
fn box_when_a_line_is_long_should_wrap_it() {
    // Arrange
    let words = "word ".repeat(400);
    let sections = vec![section(InformationSectionKind::Signature, words.trim_end()), section(InformationSectionKind::Documentation, "Short.")];
    let short = vec![section(InformationSectionKind::Signature, "Cart cart")];
    let mut shell = PointerShell::new(SAMPLE, vec![information(CART, sections), information(VARIABLE, short)]);

    // Act
    shell.rest_on(20);

    // Assert
    let mut place = |selector| shell.drawn(selector).expect("the part is drawn");
    let (long_box, icon, text) = (place(BOX), place("symbol-information-icon"), place("symbol-information-signature-text"));
    let documentation = place("symbol-information-documentation");
    assert!(text.size.height > documentation.size.height * 1.5, "{text:?}");
    assert!(text.left() >= icon.right() && text.right() <= long_box.right());
    shell.rest_on(25);
    let short_box = shell.drawn(BOX).expect("the box is drawn");
    assert!(short_box.size.width * 3.0 < long_box.size.width && short_box.size.height < long_box.size.height);
}

/// Covers SYMINFO-030: switched off, the box goes at once and nothing is asked; switched on, it works again.
#[test]
fn set_setting_when_the_box_is_switched_off_should_close_it_and_ask_nothing() {
    // Arrange
    let mut shell = PointerShell::with_sample();
    shell.rest_on(20);

    // Act
    shell.choose(SHOW_ON_HOVER, false);
    let at_once = shell.shown();
    shell.rest_on(25);
    let while_off = (shell.shown(), shell.asked().len());
    shell.choose(SHOW_ON_HOVER, true);
    shell.rest_on(24);

    // Assert
    assert_eq!(at_once, Value::Null);
    assert_eq!(while_off, (Value::Null, 1));
    assert_eq!(shell.shown(), open_box(VARIABLE, "Cart cart"));
}

/// Covers SYMINFO-013 and SYMINFO-031: the remarks come and go with their setting, also in the open box.
#[test]
fn set_setting_when_the_remarks_are_switched_off_should_leave_them_out() {
    // Arrange
    let sections = vec![section(InformationSectionKind::Signature, "class Cart"), section(InformationSectionKind::Remarks, "Not for two people.")];
    let only_remarks = vec![section(InformationSectionKind::Remarks, "Nothing else.")];
    let mut shell = PointerShell::new(SAMPLE, vec![information(CART, sections), information(VARIABLE, only_remarks)]);
    shell.rest_on(20);
    let with_remarks = shell.drawn("symbol-information-remarks").is_some();

    // Act
    shell.choose(SHOW_REMARKS, false);

    // Assert
    assert!(with_remarks);
    assert_eq!(shell.shown(), open_box(CART, "class Cart"));
    assert_eq!(shell.drawn("symbol-information-remarks"), None);
    shell.rest_on(25);
    assert_eq!((shell.shown(), shell.drawn(BOX)), (Value::Null, None), "a box without contents does not open");
}
