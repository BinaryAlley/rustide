//! Integration tests for the glyph of the quick actions and for when they are asked for (specs/editor/quick-actions.md).

use std::{sync::Arc, time::Duration};

use gpui::{Bounds, Modifiers, Pixels, px};
use rustide_language::{LanguageServiceError, QuickAction, QuickActionDiagnostic, QuickActionId, QuickActionKind, fixtures::FakeLanguageService};
use rustide_theme::Theme;
use rustide_user_interface::{LanguageHostStops, LanguageKnowledge};
use serde_json::{Value, json};

use crate::{
    editor_fixture::EditorFixture,
    text_surface_shell::{SurfaceShell, offsets, surface_of},
};

/// A file of our own. Its second line begins at 1, its third at 12 and its fourth at 14.
pub(crate) const SAMPLE: &str = "\nclass Cart\n{\n    Cart cart;\n}\n";

/// What finds the glyph in a window.
pub(crate) const GLYPH: &str = "editor-quick-actions-glyph";

/// Returns an action without a submenu.
pub(crate) fn action(id: u32, title: &str, group: u32, kind: QuickActionKind) -> QuickAction {
    let diagnostic = (kind != QuickActionKind::Refactoring).then(|| QuickActionDiagnostic {
        id: "CS0246".to_owned(),
        message: "Something is wrong.".to_owned(),
        range: offsets(1..6),
    });
    QuickAction { id: QuickActionId::new(id), title: title.to_owned(), group, kind, diagnostic, children: Vec::new() }
}

/// Returns the editor with [`SAMPLE`] open and a language that offers `actions` everywhere.
///
/// # Errors
///
/// Returns why the shell could not be set up.
pub(crate) fn editor_with_actions(actions: Vec<QuickAction>) -> Result<(EditorFixture, Arc<FakeLanguageService>), String> {
    let fixture = EditorFixture::new()?;
    let service = Arc::new(FakeLanguageService::default());
    service.offer_quick_actions(actions);
    fixture.classify_csharp_semantically_with(&service);
    fixture.open("Cart.cs", SAMPLE)?;
    Ok((fixture, service))
}

/// Returns the main window with [`SAMPLE`] open and a language that offers `actions` everywhere. The caret is in the second line and has rested there.
///
/// # Errors
///
/// Returns why the shell could not be set up.
pub(crate) fn shell_with_actions(actions: Vec<QuickAction>) -> Result<(SurfaceShell, Arc<FakeLanguageService>), String> {
    let mut shell = SurfaceShell::new("Start.txt", "nothing\n")?;
    let service = Arc::new(FakeLanguageService::default());
    service.offer_quick_actions(actions);
    shell.fixture.classify_csharp_semantically_with(&service);
    shell.fixture.open("Cart.cs", SAMPLE)?;
    shell.surface = surface_of(&shell.fixture)?;
    select(&shell.fixture, 3, 3);
    wait(&shell.fixture, 250);
    shell.draw();
    Ok((shell, service))
}

/// Selects the text from `anchor` to `head`.
pub(crate) fn select(fixture: &EditorFixture, anchor: usize, head: usize) {
    fixture.run("editor.set-selection", &[("anchor", &anchor.to_string()), ("head", &head.to_string())]);
    fixture.settle();
}

/// Lets the clock go on by `milliseconds`.
pub(crate) fn wait(fixture: &EditorFixture, milliseconds: u64) {
    fixture.context.executor().advance_clock(Duration::from_millis(milliseconds));
    fixture.context.run_until_parked();
}

/// Returns the line and the glyph, as automation reads them.
fn glyph(fixture: &EditorFixture) -> Value {
    let state = fixture.state();
    json!([state.pointer("/quickActions/line"), state.pointer("/quickActions/glyph")])
}

/// Returns the bounds of the glyph, when it is drawn.
fn glyph_bounds(shell: &mut SurfaceShell) -> Option<Bounds<Pixels>> {
    shell.window.debug_bounds(GLYPH)
}

/// Covers QUICKACT-003, QUICKACT-008 and QUICKACT-017.
#[test]
fn set_selection_when_the_caret_rests_should_show_the_glyph_after_250_milliseconds() {
    // Arrange
    let (fixture, service) = editor_with_actions(vec![action(1, "Rename it", 0, QuickActionKind::Refactoring)]).expect("the file opens");

    // Act
    select(&fixture, 3, 7);
    wait(&fixture, 249);
    let too_early = (glyph(&fixture), service.quick_action_calls().len());
    wait(&fixture, 1);

    // Assert
    assert_eq!(too_early, (json!([null, null]), 0));
    assert_eq!(glyph(&fixture), json!([2, "refactoring"]));
    let asked: Vec<_> = service.quick_action_calls().into_iter().map(|(_, selection)| selection).collect();
    assert_eq!(asked, [offsets(3..7)]);
}

/// Covers QUICKACT-001: the most important action decides, and nothing shows when nothing is offered.
#[test]
fn glyph_when_shown_should_follow_the_most_important_action() {
    let of = |kinds: &[QuickActionKind]| (1..).zip(kinds).map(|(id, kind)| action(id, "Change it", id, *kind)).collect::<Vec<_>>();
    let cases = [
        ("an error", of(&[QuickActionKind::Refactoring, QuickActionKind::Error]), json!([2, "error"])),
        ("a warning", of(&[QuickActionKind::Warning, QuickActionKind::Refactoring]), json!([2, "fix"])),
        ("a suggestion", of(&[QuickActionKind::Suggestion]), json!([2, "fix"])),
        ("a refactoring", of(&[QuickActionKind::Refactoring]), json!([2, "refactoring"])),
        ("nothing", Vec::new(), json!([null, null])),
    ];
    for (case, actions, expected) in cases {
        // Arrange
        let (fixture, _) = editor_with_actions(actions).expect("the file opens");

        // Act
        select(&fixture, 3, 3);
        wait(&fixture, 250);

        // Assert
        assert_eq!(glyph(&fixture), expected, "case: {case}");
    }
}

/// Covers QUICKACT-003 and QUICKACT-026: the glyph stays while the caret moves inside the line, and goes with another line or text.
#[test]
fn glyph_when_the_caret_or_the_text_changes_should_stay_only_in_its_line() {
    let cases =
        [("another place in the line", Some(5), json!([2, "error"])), ("another line", Some(15), json!([null, null])), ("typing", None, json!([null, null]))];
    for (case, caret, expected) in cases {
        // Arrange
        let (fixture, service) = editor_with_actions(vec![action(1, "Fix it", 0, QuickActionKind::Error)]).expect("the file opens");
        select(&fixture, 3, 3);
        wait(&fixture, 250);
        service.hold_quick_actions();

        // Act
        if let Some(caret) = caret {
            select(&fixture, caret, caret);
        } else {
            fixture.run("editor.insert-text", &[("text", "x")]);
        }
        let at_once = glyph(&fixture);
        wait(&fixture, 250);
        let while_asked = glyph(&fixture);
        service.answer_quick_actions(1);
        fixture.context.run_until_parked();

        // Assert
        assert_eq!((at_once, while_asked), (expected.clone(), expected), "case: {case}");
        assert_eq!(glyph(&fixture).pointer("/1"), Some(&json!("error")), "case: {case}");
    }
}

/// Covers QUICKACT-017 and QUICKACT-026: a request that is not needed any more is cancelled.
#[test]
fn set_selection_when_a_request_is_under_way_should_cancel_it() {
    // Arrange
    let (fixture, service) = editor_with_actions(vec![action(1, "Fix it", 0, QuickActionKind::Error)]).expect("the file opens");
    service.hold_quick_actions();
    select(&fixture, 3, 3);
    wait(&fixture, 250);
    let before = service.is_quick_actions_cancelled(0);

    // Act
    select(&fixture, 15, 15);

    // Assert
    assert!(!before);
    assert!(service.is_quick_actions_cancelled(0));
}

/// Covers QUICKACT-026: when the host stops, the glyph goes. It is asked for again when the services know something else, and not before.
#[test]
fn glyph_when_the_host_stops_should_go_until_something_is_known_again() {
    // Arrange
    let (fixture, service) = editor_with_actions(vec![action(1, "Fix it", 0, QuickActionKind::Error)]).expect("the file opens");
    select(&fixture, 3, 3);
    wait(&fixture, 250);
    let before = glyph(&fixture);

    // Act
    fixture.context.update(LanguageHostStops::mark_stopped);
    wait(&fixture, 250);
    let (stopped, calls) = (glyph(&fixture), service.quick_action_calls().len());
    fixture.context.update(LanguageKnowledge::mark_changed);
    wait(&fixture, 250);

    // Assert
    assert_eq!((before, stopped, calls), (json!([2, "error"]), json!([null, null]), 1));
    assert_eq!(glyph(&fixture), json!([2, "error"]));
}

/// Covers QUICKACT-017 and QUICKACT-020: no glyph after an error, which is not asked for again and again, and none without a language service.
#[test]
fn glyph_when_there_is_no_answer_should_not_show() {
    // Arrange
    let (fixture, service) = editor_with_actions(vec![action(1, "Fix it", 0, QuickActionKind::Error)]).expect("the file opens");
    service.hold_quick_actions();
    select(&fixture, 3, 3);
    wait(&fixture, 250);

    // Act
    service.answer_quick_actions_with(0, Err(LanguageServiceError::Unavailable { reason: "away".to_owned() }));
    wait(&fixture, 1_000);
    let after_error = (glyph(&fixture), service.quick_action_calls().len());
    fixture.open("Notes.txt", SAMPLE).expect("the file opens");
    select(&fixture, 3, 3);
    wait(&fixture, 250);

    // Assert
    assert_eq!(after_error, (json!([null, null]), 1));
    assert_eq!((glyph(&fixture), service.quick_action_calls().len()), (json!([null, null]), 1));
}

/// Covers QUICKACT-002 and QUICKACT-004: the glyph is in the margin of the caret's line and takes no room, and gets a frame, an arrow and a tooltip under the
/// pointer.
#[test]
fn glyph_when_drawn_should_stand_in_the_margin_and_grow_under_the_pointer() {
    // Arrange
    let (mut shell, _) = shell_with_actions(vec![action(1, "Fix it", 0, QuickActionKind::Error)]).expect("the file opens");
    let first_letter = |shell: &mut SurfaceShell| crate::text_surface_shell::place_of(shell, 1..2);

    // Act
    let resting = glyph_bounds(&mut shell).expect("the glyph is drawn");
    let letter = first_letter(&mut shell);
    shell.window.simulate_mouse_move(resting.center(), None, Modifiers::none());
    shell.draw();
    let framed = glyph_bounds(&mut shell).expect("the glyph is drawn");
    shell.window.executor().advance_clock(Duration::from_secs(1));
    shell.draw();
    let has_tooltip = shell.window.debug_bounds("tooltip").is_some();
    select(&shell.fixture, 15, 15);
    shell.draw();
    let elsewhere = glyph_bounds(&mut shell);
    let letter_without = first_letter(&mut shell);

    // Assert
    assert!(resting.right() < letter.x, "{resting:?} is left of the text at {letter:?}");
    assert!(resting.top() < letter.y && letter.y < resting.bottom(), "{resting:?} is in the line of {letter:?}");
    assert!(framed.size.width > resting.size.width && framed.size.width > framed.size.height, "{framed:?} has room for the arrow");
    assert!(framed.size.height >= px(Theme::dark().metrics.editor_quick_action_box_height.get()));
    assert!(framed.contains(&resting.center()));
    assert!(has_tooltip);
    assert_eq!((elsewhere, letter_without), (None, letter));
}
