//! Integration tests for the glyph of the quick actions beside the box that tells what is wrong at the pointer, for the link in that box, and for the menu
//! that both open (specs/editor/quick-actions.md, QUICKACT-005).

use gpui::{Bounds, Modifiers, MouseButton, Pixels, point, px, size};
use rustide_language::{
    Diagnostic, DiagnosticSeverity, DocumentDiagnostics, LanguageServiceError, QuickAction, QuickActionChanges, QuickActionKind, fixtures::FakeLanguageService,
};
use rustide_text::ByteOffset;
use rustide_theme::Theme;
use serde_json::{Value, json};

use crate::{
    quick_action_menu::{ADDED, active_file, change_at_start, status_bar, text_of_call},
    quick_actions::{GLYPH, action},
    symbol_information::{CART, PointerShell, REST, SAMPLE, closing_deeds},
    text_surface_shell::offsets,
};

/// The debug selector of the box that tells what is wrong.
const BOX: &str = "symbol-information";

/// The debug selector of the glyph beside it.
const GLYPH_AT_POINTER: &str = "editor-quick-actions-glyph-at-pointer";

/// The debug selector of the link in it.
const LINK: &str = "symbol-information-fixes";

/// A place in the marked name, on which the pointer rests.
const PLACE: usize = 20;

/// A place without text, on which no box opens.
const NOWHERE: usize = 15;

/// Where the caret is, on another line than the pointer.
const CARET: usize = 3;

/// Returns an action of `kind` for what is wrong at `range`.
fn action_at(id: u32, kind: QuickActionKind, range: (usize, usize)) -> QuickAction {
    let mut found = action(id, "Fix it", id, kind);
    if let Some(diagnostic) = &mut found.diagnostic {
        diagnostic.range = offsets(range.0..range.1);
    }
    found
}

/// Returns a fix for the name at [`CART`] and a refactoring.
fn fix_and_refactoring() -> Vec<QuickAction> {
    vec![action_at(1, QuickActionKind::Error, CART), action(2, "Rename it", 2, QuickActionKind::Refactoring)]
}

/// Returns the window with an error at [`CART`] and a language that offers `actions` everywhere. The caret has rested at [`CARET`].
fn shell_offering(actions: Vec<QuickAction>) -> PointerShell {
    let mut shell = PointerShell::with_an_error_at(CART);
    shell.service.offer_quick_actions(actions);
    shell.put_caret(CARET);
    shell.wait(250);
    shell
}

/// Returns the window of [`shell_offering`] after the pointer has rested on the error, with a fix for it.
fn shell_with_glyph() -> PointerShell {
    let mut shell = shell_offering(fix_and_refactoring());
    shell.rest_on(PLACE);
    shell.shell.draw();
    shell
}

/// Returns the actions at the pointer, as automation reads them.
fn at_pointer(shell: &PointerShell) -> Value {
    shell.shell.fixture.state().get("quickActionsAtPointer").cloned().unwrap_or_else(|| json!("missing"))
}

/// Returns whether the menu for the pointer is open, as automation reads it.
fn is_menu_open(shell: &PointerShell) -> bool {
    at_pointer(shell).get("isMenuOpen") == Some(&json!(true))
}

/// Returns the places that actions were asked for, oldest first.
fn asked_places(shell: &PointerShell) -> Vec<(ByteOffset, ByteOffset)> {
    shell.service.quick_action_calls().into_iter().map(|(_, selection)| (selection.start, selection.end)).collect()
}

/// Returns the place `offset` as [`asked_places`] has it.
fn at(offset: usize) -> (ByteOffset, ByteOffset) {
    (ByteOffset::new(offset), ByteOffset::new(offset))
}

/// Clicks in the middle of what has the debug selector `selector`.
fn click(shell: &mut PointerShell, selector: &'static str) {
    let place = shell.drawn(selector).unwrap_or_default().center();
    shell.shell.window.simulate_click(place, Modifiers::none());
    shell.shell.draw();
}

/// Returns the distance between two lengths.
fn distance(first: Pixels, second: Pixels) -> Pixels {
    (first - second).abs()
}

/// Covers QUICKACT-001 and QUICKACT-005: glyph and link come with the answer, beside and in the box, which does not move. The caret has not been there.
#[test]
fn pointer_move_when_it_rests_on_an_error_with_a_fix_should_show_glyph_and_link() {
    // Arrange
    let mut shell = shell_offering(fix_and_refactoring());
    shell.service.hold_quick_actions();
    let selection = shell.shell.fixture.selection();

    // Act
    shell.rest_on(PLACE);
    shell.shell.draw();
    let before = (at_pointer(&shell), shell.drawn(GLYPH_AT_POINTER), shell.drawn(LINK));
    let box_before = shell.drawn(BOX).expect("the box does not wait for the actions");
    let calls = asked_places(&shell);
    shell.service.answer_quick_actions(calls.len() - 1);
    shell.shell.draw();

    // Assert
    assert_eq!(before, (Value::Null, None, None));
    assert_eq!(calls, [at(CARET), at(PLACE)]);
    let state = at_pointer(&shell);
    let told = ["line", "position", "glyph", "isCurrent", "isMenuOpen"].map(|field| state.get(field).cloned().unwrap_or_default());
    assert_eq!(told, [json!(4), json!(PLACE), json!("error"), json!(true), json!(false)]);
    assert_eq!(state.pointer("/actions/1/title"), Some(&json!("Rename it")));
    let (glyph, information) = (shell.drawn(GLYPH_AT_POINTER).expect("the glyph is drawn"), shell.drawn(BOX).expect("the box is drawn"));
    let metrics = Theme::dark().metrics;
    assert_eq!(information.origin, box_before.origin);
    assert!(distance(glyph.top(), information.top()) < px(1.0), "{glyph:?} beside {information:?}");
    assert!(distance(glyph.right() + px(metrics.quick_action_pointer_gap.get()), information.left()) < px(1.0), "{glyph:?} beside {information:?}");
    assert!(glyph.size.width > glyph.size.height, "it has room for its arrow");
    let link = shell.drawn(LINK).expect("the link is drawn");
    let message = shell.drawn("symbol-information-diagnostic").expect("the message is drawn");
    assert!(link.top() > message.bottom() && information.contains(&link.center()), "{link:?} below {message:?}");
    assert_eq!(shell.shell.fixture.selection(), selection);
}

/// Covers QUICKACT-005: only a pointer that rests on something marked asks, and nothing is waited for when it has left.
#[test]
fn pointer_move_when_it_goes_on_should_ask_nothing_or_cancel() {
    // Arrange
    let mut shell = shell_offering(fix_and_refactoring());
    shell.service.hold_quick_actions();

    // Act
    for offset in [PLACE, 24, PLACE, NOWHERE] {
        shell.hover(offset);
        shell.wait(REST - 1);
    }
    shell.rest_on(24);
    let passing = asked_places(&shell);
    shell.rest_on(PLACE);
    shell.shell.draw();
    let resting = asked_places(&shell);
    let while_resting = shell.service.is_quick_actions_cancelled(1);
    shell.hover(NOWHERE);
    let after_leaving = shell.service.is_quick_actions_cancelled(1);

    // Assert
    assert_eq!(passing, [at(CARET)]);
    assert_eq!(resting, [at(CARET), at(PLACE)]);
    assert_eq!((while_resting, after_leaving), (false, true));
}

/// Covers QUICKACT-005: without a fix for what is marked there is neither glyph nor link, and the command is about the caret.
#[test]
fn pointer_move_when_nothing_fixes_the_error_should_show_only_the_box() {
    let cases = [
        ("refactorings", vec![action(1, "Rename it", 1, QuickActionKind::Refactoring)]),
        ("a fix for another place", vec![action_at(1, QuickActionKind::Error, (23, 27))]),
    ];
    for (case, actions) in cases {
        // Arrange
        let mut shell = shell_offering(actions);

        // Act
        shell.rest_on(PLACE);
        shell.shell.draw();
        let drawn = (shell.drawn(BOX).is_some(), shell.drawn(GLYPH_AT_POINTER), shell.drawn(LINK), at_pointer(&shell));
        let asked = asked_places(&shell);
        shell.press_keys("ctrl-.");
        shell.shell.draw();

        // Assert
        assert_eq!(drawn, (true, None, None, Value::Null), "case: {case}");
        assert_eq!(asked.get(..2), Some([at(CARET), at(PLACE)].as_slice()), "case: {case}");
        assert_eq!(shell.shell.fixture.state().pointer("/quickActions/isMenuOpen"), Some(&json!(true)), "case: {case}");
        assert_eq!(asked_places(&shell).last(), Some(&at(CARET)), "case: {case}");
    }
}

/// Covers QUICKACT-004, QUICKACT-005 and QUICKACT-006: glyph, link and keys open the menu below the glyph, which stays until the menu has closed. The box
/// closes, and the caret stays.
#[test]
fn quick_actions_when_the_glyph_at_the_pointer_is_there_should_open_the_menu_below_it() {
    type Opening = fn(&mut PointerShell);
    let cases: [(&str, Opening); 4] = [
        ("the glyph", |shell| click(shell, GLYPH_AT_POINTER)),
        ("the link", |shell| click(shell, LINK)),
        ("Ctrl+.", |shell| shell.press_keys("ctrl-.")),
        ("Alt+Enter", |shell| shell.press_keys("alt-enter")),
    ];
    for (case, open) in cases {
        // Arrange
        let mut shell = shell_with_glyph();
        let selection = shell.shell.fixture.selection();
        let glyph = shell.drawn(GLYPH_AT_POINTER).expect("the glyph is drawn");
        let margin = shell.drawn(GLYPH).expect("the glyph in the margin stays");

        // Act
        open(&mut shell);
        shell.shell.draw();
        let is_open = is_menu_open(&shell);
        let (menu, with_menu): (Bounds<Pixels>, _) = (shell.drawn("menu-0").unwrap_or_default(), shell.drawn(GLYPH_AT_POINTER));
        let (information, margin_with_menu) = (shell.drawn(BOX), shell.drawn(GLYPH));
        shell.press_keys("escape");
        shell.shell.draw();

        // Assert
        assert!(is_open, "case: {case}");
        assert!(distance(menu.left(), glyph.left()) < px(2.0) && distance(menu.top(), glyph.bottom()) < px(2.0), "case: {case}, {menu:?} below {glyph:?}");
        assert_eq!((with_menu, information, margin_with_menu), (Some(glyph), None, Some(margin)), "case: {case}");
        assert_eq!((shell.drawn("menu-0"), shell.drawn(GLYPH_AT_POINTER), at_pointer(&shell)), (None, None, Value::Null), "case: {case}");
        assert_eq!(shell.shell.fixture.selection(), selection, "case: {case}");
    }
}

/// Covers QUICKACT-005 and QUICKACT-006: while the answer for the pointer is on its way, the command waits for that one.
#[test]
fn quick_actions_when_the_answer_for_the_pointer_is_on_its_way_should_open_its_menu() {
    // Arrange
    let mut shell = shell_offering(fix_and_refactoring());
    shell.service.hold_quick_actions();
    shell.rest_on(PLACE);
    shell.shell.draw();

    // Act
    shell.press_keys("ctrl-.");
    let was_open = is_menu_open(&shell);
    shell.service.answer_quick_actions(1);
    shell.shell.draw();

    // Assert
    assert!(!was_open && is_menu_open(&shell), "status: {}", status_bar(&shell.shell.fixture));
    assert_eq!(asked_places(&shell), [at(CARET), at(PLACE)]);
}

/// Covers QUICKACT-005 and QUICKACT-026: the caret, the text and Escape give up what is waited for at the pointer too.
#[test]
fn quick_actions_at_the_pointer_when_the_user_goes_on_should_give_the_request_up() {
    for (case, key) in [("the caret", "right"), ("the text", "x"), ("Escape", "escape")] {
        // Arrange
        let mut shell = shell_offering(fix_and_refactoring());
        shell.service.hold_quick_actions();
        shell.rest_on(PLACE);
        shell.shell.draw();
        shell.press_keys("ctrl-.");

        // Act
        shell.press_keys(key);
        shell.service.answer_quick_actions(1);
        shell.shell.draw();

        // Assert
        assert!(shell.service.is_quick_actions_cancelled(1), "case: {case}");
        assert_eq!((shell.drawn("menu-0"), at_pointer(&shell)), (None, Value::Null), "case: {case}");
    }
}

/// Covers QUICKACT-005, QUICKACT-010 and QUICKACT-012: the menu at the pointer has the preview, Enter applies the action of its list, and the caret stays at
/// its place in the code.
#[test]
fn menu_at_the_pointer_when_a_row_is_chosen_should_apply_it() {
    // Arrange
    let mut shell = shell_with_glyph();
    let path = active_file(&shell.shell.fixture);
    let list = at_pointer(&shell).get("list").and_then(Value::as_str).map(ToOwned::to_owned);
    click(&mut shell, LINK);
    shell.wait(200);
    let change = change_at_start(&path, text_of_call(&shell.service, 0));
    shell.service.answer_quick_action_changes_with(0, Ok(QuickActionChanges::Files(vec![change])));
    shell.shell.draw();
    let preview = at_pointer(&shell).pointer("/preview/action").cloned();

    // Act
    shell.press_keys("enter");
    shell.shell.draw();

    // Assert
    let calls: Vec<_> =
        shell.service.quick_action_changes_calls().into_iter().map(|(_, asked, chosen)| (Some(asked.get().to_string()), chosen.get())).collect();
    assert_eq!((preview, calls), (Some(json!(1)), vec![(list, 1)]));
    assert_eq!(shell.shell.fixture.text(), format!("{ADDED}{SAMPLE}"), "status: {}", status_bar(&shell.shell.fixture));
    assert_eq!(shell.shell.fixture.selection().1, u64::try_from(CARET + ADDED.len()).unwrap_or_default());
}

/// Covers QUICKACT-005 and QUICKACT-018: the numbers of a list at the pointer can be used after the pointer has gone, and not for another text.
#[test]
fn apply_when_the_pointer_has_gone_should_take_the_list_until_the_text_changes() {
    for (case, is_typed, expected) in [("the same text", false, 1), ("another text", true, 0)] {
        // Arrange
        let mut shell = shell_with_glyph();
        let list = at_pointer(&shell).get("list").and_then(Value::as_str).unwrap_or_default().to_owned();
        shell.hover(NOWHERE);
        if is_typed {
            shell.press_keys("x");
        }

        // Act
        shell.shell.run("edit.apply-quick-action", &[("list", &list), ("action", "1")]);

        // Assert
        assert_eq!(shell.service.quick_action_changes_calls().len(), expected, "case: {case}, status: {}", status_bar(&shell.shell.fixture));
    }
}

/// Covers QUICKACT-005 and QUICKACT-024: the host has forgotten the list for the caret, so it is asked for again when the box has gone, and also by the
/// command. The glyph in the margin stays all the time.
#[test]
fn box_when_it_has_gone_should_let_the_actions_at_the_caret_be_asked_for_again() {
    for (case, is_command) in [("the pointer rests elsewhere", false), ("the command does not wait for that", true)] {
        // Arrange
        let mut shell = shell_with_glyph();
        let margin = shell.drawn(GLYPH);

        // Act
        shell.hover(NOWHERE);
        let at_once = (shell.drawn(GLYPH), asked_places(&shell).len());
        if is_command {
            shell.press_keys("ctrl-.");
        } else {
            shell.wait(250);
        }

        // Assert
        assert!(margin.is_some(), "case: {case}");
        assert_eq!(at_once, (margin, 2), "case: {case}");
        assert_eq!(asked_places(&shell), [at(CARET), at(PLACE), at(CARET)], "case: {case}");
        let state = shell.shell.fixture.state();
        assert_eq!(state.pointer("/quickActions/isMenuOpen"), Some(&json!(is_command)), "case: {case}");
        assert_eq!(state.pointer("/quickActions/list"), Some(&json!("2")), "case: {case}");
    }
}

/// Covers QUICKACT-005: a pointer that rests on an error while the menu for the caret is waited for changes nothing about that.
#[test]
fn quick_actions_when_the_pointer_rests_meanwhile_should_open_the_menu_at_the_caret() {
    // Arrange
    let mut shell = shell_offering(fix_and_refactoring());
    shell.service.hold_quick_actions();
    shell.put_caret(CARET + 1);
    shell.press_keys("ctrl-.");

    // Act
    shell.rest_on(PLACE);
    shell.shell.draw();
    let asked = asked_places(&shell);
    shell.service.answer_quick_actions(1);
    shell.shell.draw();

    // Assert
    assert_eq!(asked, [at(CARET), at(CARET + 1)]);
    assert_eq!(shell.shell.fixture.state().pointer("/quickActions/isMenuOpen"), Some(&json!(true)));
    assert_eq!(at_pointer(&shell), Value::Null);
}

/// Covers QUICKACT-005: glyph and link go with the box, whatever closes it.
#[test]
fn glyph_at_the_pointer_when_the_box_closes_should_go() {
    for (case, deed) in closing_deeds() {
        // Arrange
        let mut shell = shell_with_glyph();
        assert!(shell.drawn(GLYPH_AT_POINTER).is_some(), "case: {case}");

        // Act
        deed(&mut shell);
        shell.shell.draw();

        // Assert
        assert_eq!((shell.drawn(BOX), shell.drawn(GLYPH_AT_POINTER), shell.drawn(LINK)), (None, None, None), "case: {case}");
        assert_eq!(at_pointer(&shell), Value::Null, "case: {case}");
    }
}

/// Covers QUICKACT-005: the pointer can go to the glyph and to the link without losing them, and a press elsewhere in the box closes it as before.
#[test]
fn pointer_move_when_it_goes_to_the_glyph_or_the_link_should_keep_them() {
    // Arrange
    let mut shell = shell_with_glyph();

    // Act
    let kept = [GLYPH_AT_POINTER, LINK].map(|selector| {
        let place = shell.drawn(selector).unwrap_or_default().center();
        shell.move_to(place, None);
        shell.wait(1_000);
        shell.drawn(selector).is_some() && shell.drawn(BOX).is_some()
    });
    let beside_link = shell.drawn(BOX).map_or_default(|drawn| drawn.origin + point(px(3.0), px(3.0)));
    shell.shell.window.simulate_mouse_down(beside_link, MouseButton::Left, Modifiers::none());
    shell.shell.draw();

    // Assert
    assert_eq!(kept, [true, true]);
    assert_eq!((shell.drawn(BOX), shell.drawn("menu-0")), (None, None));
}

/// Covers QUICKACT-005: the box that the command opens at the caret has neither, since the glyph in the margin is for that place.
#[test]
fn quick_info_when_the_caret_is_at_an_error_should_leave_the_glyph_in_the_margin() {
    // Arrange
    let mut shell = shell_offering(fix_and_refactoring());
    shell.put_caret(PLACE);
    shell.wait(250);

    // Act
    shell.shell.run("edit.quick-info", &[]);
    shell.shell.draw();

    // Assert
    assert!(shell.drawn(BOX).is_some() && shell.drawn(GLYPH).is_some());
    assert_eq!((shell.drawn(GLYPH_AT_POINTER), shell.drawn(LINK), at_pointer(&shell)), (None, None, Value::Null));
}

/// Returns the window with `text`, in which `message` tells what is wrong at `place`, and a fix for that.
fn shell_with_message(text: &str, place: (usize, usize), message: &str) -> PointerShell {
    let service = FakeLanguageService::default();
    service.offer_quick_actions(vec![action_at(1, QuickActionKind::Error, place)]);
    let wrong =
        Diagnostic { range: offsets(place.0..place.1), severity: DiagnosticSeverity::Error, id: "CS0246".into(), message: message.into(), help_address: None };
    service.report_diagnostics(DocumentDiagnostics { diagnostics: vec![wrong], ..DocumentDiagnostics::default() });
    let mut shell = PointerShell::with_service(text, service);
    shell.wait(1_000);
    shell
}

/// Covers QUICKACT-005: where the box is above its line, the glyph stands at its lower edge, next to the line.
#[test]
fn glyph_at_the_pointer_when_there_is_no_room_below_should_stand_above_the_line() {
    // Arrange
    let place = (200, 204);
    let mut shell = shell_with_message(&format!("{}Cart cart;\n", "\n".repeat(200)), place, "a\nb\nc\nd\ne\nf\ng\nh\ni\nj");
    shell.shell.run("editor.caret-document-end", &[]);

    // Act
    shell.rest_on(201);
    shell.shell.draw();

    // Assert
    let (glyph, information) = (shell.drawn(GLYPH_AT_POINTER).expect("the glyph is drawn"), shell.drawn(BOX).expect("the box is drawn"));
    let line = shell.place(place);
    assert!(information.bottom() <= line.top() && distance(glyph.bottom(), information.bottom()) < px(1.0), "{glyph:?}, {information:?} above {line:?}");
}

/// Covers QUICKACT-005: in a window that is too narrow for the box at the pointer, it leaves room for the glyph.
#[test]
fn glyph_at_the_pointer_when_the_window_is_narrow_should_stay_in_it() {
    // Arrange
    let mut shell = shell_with_message(SAMPLE, CART, &"word ".repeat(100));
    let width = px(700.0);
    shell.shell.window.simulate_resize(size(width, px(500.0)));
    shell.shell.draw();

    // Act
    shell.rest_on(PLACE);
    shell.shell.draw();

    // Assert
    let (glyph, information) = (shell.drawn(GLYPH_AT_POINTER).expect("the glyph is drawn"), shell.drawn(BOX).expect("the box is drawn"));
    assert!(glyph.left() >= px(0.0) && glyph.right() < information.left(), "{glyph:?} left of {information:?}");
    assert!(information.right() <= width, "{information:?}");
}

/// Covers QUICKACT-004 and QUICKACT-005: a glyph on which the pointer rests has its tooltip, but not over its open menu.
#[test]
fn glyph_when_its_menu_is_open_should_have_no_tooltip() {
    for selector in [GLYPH, GLYPH_AT_POINTER] {
        // Arrange
        let mut shell = shell_with_glyph();
        let glyph = shell.drawn(selector).expect("the glyph is drawn").center();
        shell.move_to(glyph, None);
        shell.wait(1_000);
        let before = shell.drawn("tooltip").is_some();

        // Act
        shell.shell.window.simulate_click(glyph, Modifiers::none());
        shell.shell.draw();
        shell.wait(250);
        shell.move_to(glyph + point(px(1.0), px(0.0)), None);
        shell.wait(1_000);

        // Assert
        assert!(before && shell.drawn("menu-0").is_some(), "glyph: {selector}");
        assert_eq!(shell.drawn("tooltip"), None, "glyph: {selector}");
    }
}

/// Returns the window of [`shell_offering`] with `actions`, in which the menu was asked for while the answer for the pointer is on its way.
fn shell_waiting_for(actions: Vec<QuickAction>) -> PointerShell {
    let mut shell = shell_offering(actions);
    shell.service.hold_quick_actions();
    shell.rest_on(PLACE);
    shell.shell.draw();
    shell.press_keys("ctrl-.");
    shell
}

/// Covers QUICKACT-005, "An answer without a fix for the pointer": the menu that was asked for before opens for the caret then, and the box stays until it
/// does.
#[test]
fn quick_actions_when_the_answer_has_no_fix_for_the_pointer_should_open_the_menu_at_the_caret() {
    let cases = [
        ("a refactoring", vec![action(1, "Rename it", 1, QuickActionKind::Refactoring)]),
        ("a fix for another place", vec![action_at(1, QuickActionKind::Error, (23, 27))]),
    ];
    for (case, actions) in cases {
        // Arrange
        let mut shell = shell_waiting_for(actions);
        let while_waiting = shell.drawn(BOX).is_some();

        // Act
        shell.service.answer_quick_actions(1);
        shell.shell.draw();
        let asked = asked_places(&shell);
        let before = (shell.drawn(BOX).is_some(), shell.drawn("menu-0"), shell.drawn(GLYPH_AT_POINTER), at_pointer(&shell));
        shell.service.answer_quick_actions(2);
        shell.shell.draw();

        // Assert
        assert!(while_waiting, "case: {case}");
        assert_eq!(asked, [at(CARET), at(PLACE), at(CARET)], "case: {case}");
        assert_eq!(before, (true, None, None, Value::Null), "case: {case}");
        assert_eq!(shell.shell.fixture.state().pointer("/quickActions/isMenuOpen"), Some(&json!(true)), "case: {case}");
        assert_eq!((shell.drawn("menu-0").is_some(), shell.drawn(BOX), at_pointer(&shell)), (true, None, Value::Null), "case: {case}");
    }
}

/// Covers QUICKACT-005, "An answer without a fix for the pointer": that there is nothing is said only when the caret has nothing either, and the box stays.
#[test]
fn quick_actions_when_neither_the_pointer_nor_the_caret_has_any_should_say_so_and_keep_the_box() {
    // Arrange
    let mut shell = shell_waiting_for(Vec::new());

    // Act
    shell.service.answer_quick_actions(1);
    shell.shell.draw();
    let said_early = status_bar(&shell.shell.fixture);
    shell.service.answer_quick_actions(2);
    shell.shell.draw();

    // Assert
    assert!(!said_early.contains("No quick actions here"), "{said_early}");
    assert!(status_bar(&shell.shell.fixture).contains("No quick actions here"), "{}", status_bar(&shell.shell.fixture));
    assert_eq!((shell.drawn(BOX).is_some(), shell.drawn("menu-0")), (true, None));
}

/// Covers QUICKACT-005 and QUICKACT-026: Escape gives up the menu that waits for the caret after the pointer had no fix, and only the next one closes the box.
#[test]
fn quick_actions_when_escape_is_pressed_while_the_caret_is_asked_about_should_give_up_the_menu() {
    // Arrange
    let mut shell = shell_waiting_for(vec![action(1, "Rename it", 1, QuickActionKind::Refactoring)]);
    shell.service.answer_quick_actions(1);
    shell.shell.draw();

    // Act
    shell.press_keys("escape");
    let is_cancelled = shell.service.is_quick_actions_cancelled(2);
    let after_one = shell.drawn(BOX).is_some();
    shell.press_keys("escape");

    // Assert
    assert_eq!((is_cancelled, after_one, shell.drawn(BOX), shell.drawn("menu-0")), (true, true, None, None));
}

/// Covers QUICKACT-005, "That there is no fix is known only for that answer": after a request that failed or was cancelled the command asks for the pointer
/// again.
#[test]
fn quick_actions_when_the_request_for_the_pointer_failed_or_was_cancelled_should_ask_for_it_again() {
    for has_failed in [true, false] {
        // Arrange
        let mut shell = shell_waiting_for(fix_and_refactoring());
        if has_failed {
            shell.service.answer_quick_actions_with(1, Err(LanguageServiceError::Outdated));
            shell.shell.draw();
        } else {
            shell.press_keys("escape");
        }

        // Act
        shell.press_keys("ctrl-.");
        let asked = asked_places(&shell);
        shell.service.answer_quick_actions(asked.len() - 1);
        shell.shell.draw();

        // Assert
        assert_eq!(asked, [at(CARET), at(PLACE), at(PLACE)], "has failed: {has_failed}");
        assert!(is_menu_open(&shell), "has failed: {has_failed}, status: {}", status_bar(&shell.shell.fixture));
    }
}
