//! Integration tests for rare cases of the quick actions at the pointer (specs/editor/quick-actions.md, QUICKACT-005): places that overlap, answers that do
//! not come or are of no use any more, a language host that stops, and the dialog Preview Changes for an action of that list.

use rustide_language::{
    Diagnostic, DiagnosticSeverity, DocumentDiagnostics, LanguageServiceError, QuickAction, QuickActionChanges, QuickActionKind, fixtures::FakeLanguageService,
};
use rustide_user_interface::{LanguageHostStops, LanguageKnowledge};
use serde_json::{Value, json};

use crate::{
    previewed_changes::is_dialog_open,
    quick_action_menu::{ADDED, active_file, change_at_start, status_bar, text_of_call},
    quick_actions::action,
    symbol_information::{PointerShell, SAMPLE},
    text_surface_shell::offsets,
};

/// The debug selector of the box that tells what is wrong.
const BOX: &str = "symbol-information";

/// The debug selector of the glyph beside it.
const GLYPH_AT_POINTER: &str = "editor-quick-actions-glyph-at-pointer";

/// The debug selector of the link in it.
const LINK: &str = "symbol-information-fixes";

/// The place on which the pointer rests, in the first use of `Cart`.
const PLACE: usize = 20;

/// Where the caret is, on another line than the pointer.
const CARET: usize = 3;

/// Returns an action of `kind` for what is wrong at `range`.
fn action_at(kind: QuickActionKind, range: (usize, usize)) -> QuickAction {
    let mut found = action(1, "Fix it", 1, kind);
    if let Some(diagnostic) = &mut found.diagnostic {
        diagnostic.range = offsets(range.0..range.1);
    }
    found
}

/// Returns the window in which something is wrong at each of `wrong` and `actions` are offered everywhere. The caret has rested at [`CARET`].
fn shell_with_errors(wrong: &[(usize, usize)], actions: Vec<QuickAction>) -> PointerShell {
    let service = FakeLanguageService::default();
    let error = |(start, end): &(usize, usize)| Diagnostic {
        range: offsets(*start..*end),
        severity: DiagnosticSeverity::Error,
        id: "CS0246".into(),
        message: "Nothing is called so.".into(),
        help_address: None,
    };
    service.report_diagnostics(DocumentDiagnostics { diagnostics: wrong.iter().map(error).collect(), ..DocumentDiagnostics::default() });
    service.offer_quick_actions(actions);
    let mut shell = PointerShell::with_service(SAMPLE, service);
    shell.wait(1_000);
    shell.put_caret(CARET);
    shell.wait(250);
    shell
}

/// Returns the actions at the pointer, as automation reads them.
fn at_pointer(shell: &PointerShell) -> Value {
    shell.shell.fixture.state().get("quickActionsAtPointer").cloned().unwrap_or_else(|| json!("missing"))
}

/// Returns whether the box, the glyph at the pointer and the link are drawn.
fn drawn(shell: &mut PointerShell) -> [bool; 3] {
    [BOX, GLYPH_AT_POINTER, LINK].map(|selector| shell.drawn(selector).is_some())
}

/// Covers QUICKACT-005, "with fixes for another part of the line, there is neither". Fails on purpose until it is repaired: the place of the fix is compared
/// with the whole place that is marked at the pointer, so that a fix for something inside of it or right behind it, which is not at the pointer, counts too.
#[test]
fn pointer_move_when_the_fix_is_for_what_is_marked_beside_the_pointer_should_show_only_the_box() {
    for (case, marked, fixed) in [("inside the mark at the pointer", (18, 27), (23, 27)), ("right behind it", (18, 22), (22, 27))] {
        // Arrange
        let mut shell = shell_with_errors(&[marked, fixed], vec![action_at(QuickActionKind::Error, fixed)]);

        // Act
        shell.rest_on(PLACE);
        shell.shell.draw();

        // Assert
        assert_eq!((drawn(&mut shell), at_pointer(&shell)), ([true, false, false], Value::Null), "case: {case}");
    }
}

/// Covers QUICKACT-005 with QUICKACT-026, "asked for again only when [...] the language services know more". Fails on purpose until it is repaired: an answer
/// without a fix, and a failure too, is remembered for as long as the box is open, whatever the language services know by then.
#[test]
fn box_when_the_language_services_know_more_should_get_glyph_and_link() {
    for has_failed in [false, true] {
        // Arrange
        let mut shell = shell_with_errors(&[(18, 22)], vec![action(1, "Rename it", 1, QuickActionKind::Refactoring)]);
        shell.service.hold_quick_actions();
        shell.rest_on(PLACE);
        shell.shell.draw();
        let call = shell.service.quick_action_calls().len() - 1;
        if has_failed {
            shell.service.answer_quick_actions_with(call, Err(LanguageServiceError::Outdated));
        } else {
            shell.service.answer_quick_actions(call);
        }
        shell.shell.draw();
        shell.wait(1_000);
        let before = drawn(&mut shell);
        shell.service.offer_quick_actions(vec![action_at(QuickActionKind::Error, (18, 22))]);

        // Act
        shell.shell.fixture.context.update(LanguageKnowledge::mark_changed);
        shell.wait(1_000);
        for later in call + 1..shell.service.quick_action_calls().len() {
            if !shell.service.is_quick_actions_cancelled(later) {
                shell.service.answer_quick_actions(later);
            }
        }
        shell.shell.draw();

        // Assert
        assert_eq!(before, [true, false, false], "has failed: {has_failed}");
        assert_eq!(drawn(&mut shell), [true, true, true], "has failed: {has_failed}, asked: {:?}", shell.service.quick_action_calls().len());
    }
}

/// Covers QUICKACT-005 and QUICKACT-026: when the language host stops, glyph, link and menu at the pointer go, a menu that is waited for does not open any
/// more, and nothing is asked again and again.
#[test]
fn glyph_at_the_pointer_when_the_language_host_stops_should_go() {
    for (case, is_held, keys) in [("the glyph", false, ""), ("the menu", false, "ctrl-."), ("a menu that is waited for", true, "ctrl-.")] {
        // Arrange
        let mut shell = shell_with_errors(&[(18, 22)], vec![action_at(QuickActionKind::Error, (18, 22))]);
        if is_held {
            shell.service.hold_quick_actions();
        }
        shell.rest_on(PLACE);
        shell.shell.draw();
        if !keys.is_empty() {
            shell.press_keys(keys);
        }
        let calls = shell.service.quick_action_calls().len();

        // Act
        shell.shell.fixture.context.update(LanguageHostStops::mark_stopped);
        shell.shell.draw();
        let asked = shell.service.quick_action_calls().len();

        // Assert
        assert_eq!((drawn(&mut shell)[1..].to_vec(), shell.drawn("menu-0"), at_pointer(&shell)), (vec![false, false], None, Value::Null), "case: {case}");
        assert!(!is_held || shell.service.is_quick_actions_cancelled(calls - 1), "case: {case}");
        assert!(asked <= calls + 1, "case: {case}, asked {asked} times after {calls}");
    }
}

/// Covers QUICKACT-005, QUICKACT-011 and QUICKACT-012: the dialog opens from the menu at the pointer too, and Apply makes the changes that it has shown, also
/// after the pointer has gone. The caret stays at its place in the code, and one Undo takes the change back.
#[test]
fn preview_changes_when_the_menu_is_at_the_pointer_should_show_and_apply_its_action() {
    // Arrange
    let mut shell = shell_with_errors(&[(18, 22)], vec![action_at(QuickActionKind::Error, (18, 22))]);
    shell.rest_on(PLACE);
    shell.shell.draw();
    shell.press_keys("ctrl-.");
    shell.wait(200);
    let change = change_at_start(&active_file(&shell.shell.fixture), text_of_call(&shell.service, 0));
    shell.service.answer_quick_action_changes_with(0, Ok(QuickActionChanges::Files(vec![change])));
    shell.shell.draw();

    // Act
    shell.press_keys("right enter");
    shell.shell.draw();
    let is_open = is_dialog_open(&shell.shell);
    shell.wait(1_000);
    shell.shell.run("edit.apply-previewed-changes", &[]);
    shell.shell.draw();

    // Assert
    assert!(is_open, "status: {}", status_bar(&shell.shell.fixture));
    assert_eq!(shell.shell.fixture.text(), format!("{ADDED}{SAMPLE}"), "status: {}", status_bar(&shell.shell.fixture));
    assert_eq!(shell.shell.fixture.selection().1, u64::try_from(CARET + ADDED.len()).unwrap_or_default());
    assert_eq!(shell.service.quick_action_changes_calls().len(), 1);
    shell.shell.run("edit.undo", &[]);
    assert_eq!(shell.shell.fixture.text(), SAMPLE);
}
