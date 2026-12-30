//! Integration tests for the peek view in a split editor (specs/editor/peek-definition.md, PEEK-020 to PEEK-026): first by command, as automation uses
//! it, then with the pointer in a window.

use std::{path::PathBuf, sync::Arc};

use gpui::{Bounds, Modifiers, Pixels, point, px};
use rustide_commands::{CommandId, CommandOutcome};
use rustide_language::{SymbolRelation, fixtures::FakeLanguageService};
use rustide_user_interface::CommandDispatcher;
use serde_json::{Value, json};

use crate::{
    editor_fixture::EditorFixture,
    peek_definition::{DEEPER, click, location, peek, peeking_fixture_on, peeking_shell_on, run_peek},
    text_surface_shell::{SurfaceShell, line_range, numbered_lines, place_of},
};

/// Window > Split.
const SPLIT: &str = "window.split-editor";

/// Window > Remove Split.
const REMOVE_SPLIT: &str = "window.remove-split";

/// The command that the divider runs while it is dragged.
const MOVE_SPLIT: &str = "window.move-split";

/// The command that gives the other pane the focus.
const NEXT_PANE: &str = "window.next-split-pane";

/// Where the state of a split editor has its upper pane.
const UPPER: &str = "/split/panes/0";

/// The first line of the document that is peeked from: a use of `Target` at byte 12.
const FIRST_LINE: &str = "class Use { Target target; }\n";

/// A case of removing the split while a peek view is open in the lower pane: whether the upper pane gets the focus first, the pane that is named to stay,
/// and whether the view has the keyboard afterwards.
type RemoveSplitCase = (bool, Option<&'static str>, bool);

/// Returns the text of the document that is peeked from: [`FIRST_LINE`] and 200 numbered lines.
fn long_text() -> String {
    format!("{FIRST_LINE}{}", numbered_lines(200))
}

/// Returns a fixture with the long document open and split, the caret of the lower pane, which has the focus, in the name `Target`, and a language service
/// that finds the definition in `Target.cs`.
///
/// # Errors
///
/// Returns why the fixture could not be set up or a file could not be written or opened.
fn split_fixture() -> Result<(EditorFixture, Arc<FakeLanguageService>, PathBuf), String> {
    let (fixture, service, target) = peeking_fixture_on(&long_text())?;
    fixture.run(SPLIT, &[]);
    Ok((fixture, service, target))
}

/// Returns a window with the long document open and split, the caret of the lower pane, which has the focus, in the name `Target`, and the peek view
/// open in that pane.
///
/// # Errors
///
/// Returns why the window could not be set up or a file could not be written or opened.
fn split_shell_with_view() -> Result<SurfaceShell, String> {
    let (mut shell, _service, _target) = peeking_shell_on(&long_text())?;
    shell.run("editor.set-selection", &[("anchor", "12"), ("head", "12")]);
    shell.run(SPLIT, &[]);
    shell.run("edit.peek-definition", &[]);
    shell.draw();
    Ok(shell)
}

/// Peeks at `Target` from the document and then at `Deeper` from inside the view, so that the view has two entries and shows the second.
///
/// # Errors
///
/// Returns why the file of the second definition could not be written.
fn peek_twice(fixture: &EditorFixture, service: &FakeLanguageService) -> Result<(), String> {
    let deeper = fixture.file("Deeper.cs", DEEPER)?;
    run_peek(fixture);
    fixture.run("editor.set-selection", &[("anchor", "39"), ("head", "39")]);
    service.set_symbol_locations(SymbolRelation::Definition, vec![location(&deeper, 1, 7, 13)]);
    service.set_symbol_name("Deeper");
    run_peek(fixture);
    Ok(())
}

/// Returns what the state of the active document of `fixture` says at `pointer`, or null.
fn state_at(fixture: &EditorFixture, pointer: &str) -> Value {
    fixture.state().pointer(pointer).cloned().unwrap_or(Value::Null)
}

/// Returns the name of the pane that has the focus, or null when the editor is not split.
fn focused_pane(fixture: &EditorFixture) -> Value {
    state_at(fixture, "/split/focusedPane")
}

/// Returns the pane that the peek view names: `None` when the state does not name any, and null when it says that there is none.
fn pane_of_view(fixture: &EditorFixture) -> Option<Value> {
    peek(fixture).get("pane").cloned()
}

/// Returns the line of the caret and the first line in view of the upper pane, counted from 1.
fn upper_caret_and_top(fixture: &EditorFixture) -> (Value, Value) {
    (state_at(fixture, &format!("{UPPER}/caret/line")), state_at(fixture, &format!("{UPPER}/firstVisibleLine")))
}

/// Returns how many entries the peek view has.
fn entry_count(fixture: &EditorFixture) -> Option<usize> {
    peek(fixture).get("entries").and_then(Value::as_array).map(Vec::len)
}

/// Returns where the element `selector` of the window of `shell` is, or an empty place at the origin when it is not drawn, which fails the test that needs it.
fn bounds(shell: &mut SurfaceShell, selector: &'static str) -> Bounds<Pixels> {
    shell.window.debug_bounds(selector).unwrap_or_default()
}

/// Covers PEEK-026: the view of an editor of one pane says that it is in no pane.
#[test]
fn peek_definition_when_the_editor_is_one_pane_should_name_no_pane() {
    // Arrange
    let (fixture, _service, _target) = peeking_fixture_on(&long_text()).expect("the fixture can be set up");

    // Act
    run_peek(&fixture);

    // Assert
    assert_eq!(pane_of_view(&fixture), Some(Value::Null), "the state has the pane, which is none: {}", peek(&fixture));
}

/// Covers PEEK-020, PEEK-023 and PEEK-026: the view opens in the pane that has the focus, says so, and stays there when the divider moves.
#[test]
fn peek_definition_when_the_editor_is_split_should_open_the_view_in_the_pane_with_the_focus() {
    for (goes_to_upper, pane) in [(false, "lower"), (true, "upper")] {
        // Arrange
        let (fixture, _service, _target) = split_fixture().expect("the fixture can be set up");
        if goes_to_upper {
            fixture.run(NEXT_PANE, &[]);
            fixture.run("editor.set-selection", &[("anchor", "12"), ("head", "12")]);
        }

        // Act
        let outcome = run_peek(&fixture);
        let opened = peek(&fixture);
        let moved = fixture.run(MOVE_SPLIT, &[("share", "0.3")]);

        // Assert
        assert_eq!((outcome, moved), (CommandOutcome::Completed, CommandOutcome::Completed));
        assert_eq!(opened.get("pane"), Some(&json!(pane)), "the view is in the pane that had the focus: {opened}");
        assert_eq!((&opened["line"], &opened["hasKeyboard"]), (&json!(1), &json!(true)), "{opened}");
        assert_eq!(focused_pane(&fixture), json!(pane), "the focus stays in that pane");
        assert_eq!(pane_of_view(&fixture), Some(json!(pane)), "PEEK-020: moving the divider leaves the view in its pane");
        assert_eq!(state_at(&fixture, "/split/upperShare"), json!(0.3));
    }
}

/// Covers PEEK-022: giving the other pane the focus takes the keyboard out of the view, which stays open, and typing goes to that pane's text; switching
/// to the view gives its pane the focus again.
#[test]
fn next_split_pane_when_the_peek_view_has_the_keyboard_should_take_the_keyboard_into_the_text_of_the_other_pane() {
    // Arrange
    let (fixture, _service, _target) = split_fixture().expect("the fixture can be set up");
    run_peek(&fixture);

    // Act
    let moved = fixture.run(NEXT_PANE, &[]);
    let in_other_pane = (peek(&fixture), focused_pane(&fixture));
    fixture.type_text("typed ");
    let text = fixture.text();
    let switched = fixture.run("editor.peek-switch-focus", &[]);

    // Assert
    assert_eq!((moved, switched), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert_eq!(in_other_pane.1, json!("upper"));
    assert_eq!(in_other_pane.0["hasKeyboard"], json!(false), "the view cannot keep the keyboard while the other pane has the focus: {}", in_other_pane.0);
    assert_eq!((in_other_pane.0.get("pane"), in_other_pane.0["entries"].as_array().map(Vec::len)), (Some(&json!("lower")), Some(1)), "the view stays open");
    assert!(text.starts_with("typed class Use"), "typing goes to the text of the upper pane, whose caret is at the beginning: {:?}", text.lines().next());
    assert_eq!((peek(&fixture)["hasKeyboard"].clone(), focused_pane(&fixture)), (json!(true), json!("lower")), "the view has the keyboard in its pane only");
}

/// Covers PEEK-022: the commands of the dots give the pane of the view the focus as they give the view the keyboard, and closing the view leaves the
/// focus in the pane that has it.
#[test]
fn peek_commands_when_the_other_pane_has_the_focus_should_bring_the_focus_to_the_pane_of_the_view_except_for_closing() {
    // Arrange
    let (fixture, service, _target) = split_fixture().expect("the fixture can be set up");
    peek_twice(&fixture, &service).expect("the second definition can be written");
    let shown_after = |id: &'static str, arguments: &[(&str, &str)]| {
        fixture.run(NEXT_PANE, &[]);
        let outcome = fixture.run(id, arguments);
        (outcome, peek(&fixture), focused_pane(&fixture))
    };

    // Act
    let previous = shown_after("editor.peek-previous", &[]);
    let next = shown_after("editor.peek-next", &[]);
    let chosen = shown_after("editor.peek-show", &[("index", "1")]);
    let closed = shown_after("editor.peek-close", &[]);

    // Assert
    for ((outcome, view, focused), current) in [(previous, 1), (next, 2), (chosen, 1)] {
        assert_eq!(outcome, CommandOutcome::Completed);
        assert_eq!((&view["current"], &view["hasKeyboard"], view.get("pane")), (&json!(current), &json!(true), Some(&json!("lower"))), "{view}");
        assert_eq!(focused, json!("lower"), "the pane of the view has the focus with the view");
    }
    assert_eq!((closed.0, closed.1), (CommandOutcome::Completed, Value::Null));
    assert_eq!(closed.2, json!("upper"), "closing the view leaves the focus where it is");
}

/// Covers PEEK-023: peeking from the other pane replaces the view and its entries by one in that pane, below the line of that pane's caret.
#[test]
fn peek_definition_when_run_from_the_other_pane_should_replace_the_view_by_one_in_that_pane() {
    // Arrange
    let (fixture, service, target) = split_fixture().expect("the fixture can be set up");
    peek_twice(&fixture, &service).expect("the second definition can be written");
    service.set_symbol_locations(SymbolRelation::Definition, vec![location(&target, 3, 7, 13)]);
    fixture.run(NEXT_PANE, &[]);
    let third_line = line_range(&long_text(), 3).start.to_string();
    fixture.run("editor.set-selection", &[("anchor", &third_line), ("head", &third_line)]);

    // Act
    let outcome = run_peek(&fixture);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    let view = peek(&fixture);
    assert_eq!((view.get("pane"), &view["line"]), (Some(&json!("upper")), &json!(3)), "the view is below the caret of the upper pane: {view}");
    assert_eq!((entry_count(&fixture), &view["hasKeyboard"]), (Some(1), &json!(true)), "the two entries of the view in the lower pane are gone: {view}");
    assert_eq!(focused_pane(&fixture), json!("upper"));
}

/// Covers PEEK-023: an answer that arrives after the focus went to the other pane opens the view in the pane that asked, which gets the focus back.
#[test]
fn peek_definition_when_the_answer_arrives_after_the_focus_went_to_the_other_pane_should_open_the_view_in_the_pane_that_asked() {
    // Arrange
    let (fixture, service, _target) = split_fixture().expect("the fixture can be set up");
    service.hold_symbol_locations();
    fixture.run("edit.peek-definition", &[]);
    fixture.run(NEXT_PANE, &[]);

    // Act
    service.answer_symbol_locations(0);
    fixture.settle();

    // Assert
    let view = peek(&fixture);
    assert_eq!((view.get("pane"), &view["line"], &view["hasKeyboard"]), (Some(&json!("lower")), &json!(1), &json!(true)), "{view}");
    assert_eq!(focused_pane(&fixture), json!("lower"), "the pane that asked has the focus back with the view");
}

/// Covers PEEK-023: when the editor was one pane while the command ran, the view opens in the pane that has the focus when the answer arrives.
#[test]
fn peek_definition_when_the_editor_was_split_before_the_answer_arrived_should_open_the_view_in_the_pane_with_the_focus() {
    // Arrange
    let (fixture, service, _target) = peeking_fixture_on(&long_text()).expect("the fixture can be set up");
    service.hold_symbol_locations();
    fixture.run("edit.peek-definition", &[]);
    fixture.run(SPLIT, &[]);
    fixture.run(NEXT_PANE, &[]);

    // Act
    service.answer_symbol_locations(0);
    fixture.settle();

    // Assert
    let view = peek(&fixture);
    assert_eq!((view.get("pane"), &view["line"], &view["hasKeyboard"]), (Some(&json!("upper")), &json!(1), &json!(true)), "{view}");
    assert_eq!(focused_pane(&fixture), json!("upper"));
}

/// Covers PEEK-024: splitting an editor with a peek view leaves the view in the lower pane, with its entries and the keyboard.
#[test]
fn split_editor_when_a_peek_view_is_open_should_leave_the_view_in_the_lower_pane_with_the_keyboard() {
    // Arrange
    let (fixture, service, _target) = peeking_fixture_on(&long_text()).expect("the fixture can be set up");
    peek_twice(&fixture, &service).expect("the second definition can be written");

    // Act
    let outcome = fixture.run(SPLIT, &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    let view = peek(&fixture);
    assert_eq!((view.get("pane"), &view["hasKeyboard"], &view["line"]), (Some(&json!("lower")), &json!(true), &json!(1)), "{view}");
    assert_eq!((entry_count(&fixture), &view["current"]), (Some(2), &json!(2)), "the view keeps its entries: {view}");
    assert_eq!(focused_pane(&fixture), json!("lower"), "SPLIT-005: the editor as it was is the lower pane and has the focus");
}

/// Covers PEEK-024: removing the split keeps the view with its entries whichever pane stays, and the keyboard is in the view only when the view had it
/// and its pane stays.
#[test]
fn remove_split_when_a_peek_view_is_open_should_keep_the_view_whichever_pane_stays() {
    let cases: [RemoveSplitCase; 4] = [(false, Some("lower"), true), (false, None, true), (false, Some("upper"), false), (true, Some("lower"), false)];
    for (goes_to_upper, keep, has_keyboard) in cases {
        // Arrange
        let (fixture, service, _target) = split_fixture().expect("the fixture can be set up");
        peek_twice(&fixture, &service).expect("the second definition can be written");
        if goes_to_upper {
            fixture.run(NEXT_PANE, &[]);
        }
        let arguments: Vec<(&str, &str)> = keep.map(|pane| ("keep", pane)).into_iter().collect();

        // Act
        let outcome = fixture.run(REMOVE_SPLIT, &arguments);

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "keeping {keep:?}");
        assert_eq!(state_at(&fixture, "/split"), Value::Null);
        let view = peek(&fixture);
        assert_eq!((entry_count(&fixture), &view["current"], &view["line"]), (Some(2), &json!(2), &json!(1)), "the view stays as it was: {view}");
        assert_eq!(view.get("pane"), Some(&Value::Null), "an editor of one pane names no pane: {view}");
        assert_eq!(view["hasKeyboard"], json!(has_keyboard), "keeping {keep:?} after going to the upper pane or not ({goes_to_upper}): {view}");
    }
}

/// Covers SPLIT-022 and PEEK-004: the room of the view has the rows that the view takes at the zoom of the pane that shows it, whatever the zoom of the
/// other pane is and whichever pane has the focus.
#[test]
fn set_zoom_when_the_other_pane_of_a_peek_view_is_zoomed_should_leave_the_room_the_rows_of_the_pane_of_the_view() {
    // Arrange
    let (fixture, _service, _target) = split_fixture().expect("the fixture can be set up");
    run_peek(&fixture);
    fixture.run("editor.peek-switch-focus", &[]);
    let rows = || peek(&fixture)["rows"].as_u64();
    let at_first = rows();
    fixture.run("editor.set-zoom", &[("percent", "50")]);
    let zoomed_out = rows();

    // Act
    fixture.run(NEXT_PANE, &[]);
    let outcome = fixture.run("editor.set-zoom", &[("percent", "200")]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert!(at_first.is_some() && zoomed_out > at_first, "PEEK-004: the view takes more rows of a pane that is zoomed out: {at_first:?}, {zoomed_out:?}");
    assert_eq!(rows(), zoomed_out, "the room keeps the rows of the pane that shows the view, whatever the zoom of the other pane is");
    let zooms = (state_at(&fixture, &format!("{UPPER}/zoomPercent")), state_at(&fixture, "/split/panes/1/zoomPercent"));
    assert_eq!(zooms, (json!(200), json!(50)), "each pane has the level it was given");
}

/// Covers SPLIT-024 and PEEK-004: when the split is removed and the pane of the view is the one that goes, the room gets the rows that the view takes at
/// the zoom of the pane that stays.
#[test]
fn remove_split_when_the_pane_that_stays_has_another_zoom_should_fit_the_room_of_the_peek_view_to_that_zoom() {
    // Arrange
    let (fixture, _service, _target) = split_fixture().expect("the fixture can be set up");
    run_peek(&fixture);
    let rows = || peek(&fixture)["rows"].as_u64();
    let at_first = rows();
    fixture.run(NEXT_PANE, &[]);
    fixture.run("editor.set-zoom", &[("percent", "200")]);
    let while_split = rows();

    // Act
    let outcome = fixture.run(REMOVE_SPLIT, &[("keep", "upper")]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(while_split, at_first, "zooming the pane without the view leaves the rows");
    let fitted = rows();
    assert!(fitted.is_some() && fitted < at_first, "the view takes fewer rows of the pane that stays, which is zoomed in: {fitted:?} of {at_first:?}");
    assert_eq!(state_at(&fixture, "/zoomPercent"), json!(200), "the pane that stays keeps its level");
}

/// Covers PEEK-025: the commands of the split act on the document's editor while the peek view has the keyboard, and the editor inside is never split.
#[test]
fn split_commands_when_the_peek_view_has_the_keyboard_should_act_on_the_editor_of_the_document() {
    // Arrange
    let (fixture, _service, _target) = peeking_fixture_on(&long_text()).expect("the fixture can be set up");
    run_peek(&fixture);
    let is_enabled = |id: &'static str| fixture.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new(id)));

    // Act
    let split = fixture.run(SPLIT, &[]);
    let while_split = (state_at(&fixture, "/split/focusedPane"), peek(&fixture), is_enabled(SPLIT), is_enabled(REMOVE_SPLIT));
    let removed = fixture.run(REMOVE_SPLIT, &[]);

    // Assert
    assert_eq!((split, removed), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert_eq!(while_split.0, json!("lower"), "the document's editor is split");
    assert_eq!((&while_split.1["hasKeyboard"], while_split.1.get("pane")), (&json!(true), Some(&json!("lower"))), "{}", while_split.1);
    assert_eq!((while_split.2, while_split.3), (false, true), "the commands follow the split of the document, not the editor inside");
    assert_eq!((state_at(&fixture, "/split"), peek(&fixture)["hasKeyboard"].clone()), (Value::Null, json!(true)));
}

/// Covers PEEK-021 and SPLIT-012: a view that opens and closes above the lines of the other pane leaves that pane at its lines and its caret.
#[test]
fn peek_view_when_it_opens_and_closes_above_the_lines_of_the_other_pane_should_leave_that_pane_at_its_lines() {
    // Arrange
    let (fixture, _service, _target) = split_fixture().expect("the fixture can be set up");
    fixture.run(NEXT_PANE, &[]);
    for _ in 0..50 {
        fixture.run("editor.scroll-line-down", &[]);
    }
    let line_51 = line_range(&long_text(), 51).start.to_string();
    fixture.run("editor.set-selection", &[("anchor", &line_51), ("head", &line_51)]);
    fixture.run(NEXT_PANE, &[]);
    let before = upper_caret_and_top(&fixture);

    // Act
    run_peek(&fixture);
    let with_view = (peek(&fixture), upper_caret_and_top(&fixture));
    fixture.run("editor.peek-close", &[]);

    // Assert
    assert_eq!(before, (json!(51), json!(51)));
    assert_eq!((with_view.0.get("pane"), &with_view.0["line"]), (Some(&json!("lower")), &json!(1)), "the view is above those lines: {}", with_view.0);
    assert_eq!(with_view.1, before, "the upper pane shows the same lines with the view open");
    assert_eq!(upper_caret_and_top(&fixture), before, "and after it closed");
}

/// Covers PEEK-021: the other pane scrolls through its lines as if there were no view, and stays there when the view closes.
#[test]
fn scroll_when_the_other_pane_has_the_peek_view_should_go_by_the_lines_without_room() {
    // Arrange
    let (fixture, _service, _target) = split_fixture().expect("the fixture can be set up");
    run_peek(&fixture);
    fixture.run(NEXT_PANE, &[]);
    for _ in 0..5 {
        fixture.run("editor.scroll-line-down", &[]);
    }
    fixture.run(NEXT_PANE, &[]);
    let scrolled = upper_caret_and_top(&fixture);

    // Act
    fixture.run("editor.peek-close", &[]);

    // Assert
    assert_eq!(scrolled.1, json!(6), "five lines down, with no room below the first line");
    assert_eq!(upper_caret_and_top(&fixture), scrolled, "closing the view moves nothing there");
}

/// Covers PEEK-020 and PEEK-021: the editor inside is drawn in its pane only, and the other pane shows the lines below that of the view right below it, in
/// whichever pane the view is.
#[test]
fn peek_view_when_the_editor_is_split_should_be_drawn_in_its_pane_and_take_no_room_in_the_other() {
    // Arrange
    let mut shell = split_shell_with_view().expect("the window can be set up");
    let scale = shell.window.update(|window, _| window.scale_factor());
    let second_line = line_range(&long_text(), 2).start;

    // Act
    let in_upper_text = place_of(&mut shell, second_line..second_line + 1);
    let (upper, lower) = (bounds(&mut shell, "editor-pane-upper"), bounds(&mut shell, "editor-pane-lower"));
    let view = bounds(&mut shell, "editor-embedded");
    let tab = bounds(&mut shell, "peek-file-tab");
    let surfaces = shell.painted(|colors| colors.embedded_editor_surface);

    // Assert
    assert!(view.size.height > px(0.0), "the view is drawn: {view:?}");
    assert!(view.top() > lower.top() && view.top() < lower.bottom(), "PEEK-020: the view is in the lower pane: {view:?} in {lower:?}");
    // The view begins where the second line would be in its pane.
    let (second_in_upper, view_in_lower) = (in_upper_text.y - upper.top(), view.top() - lower.top());
    assert!(second_in_upper > view_in_lower && second_in_upper < view_in_lower + px(40.0), "PEEK-021: no room: {second_in_upper:?}, {view_in_lower:?}");
    assert!(tab.top() > lower.top(), "the strip is drawn once, with the view: {tab:?}");
    let in_upper_pane = |top: f32| top >= f32::from(upper.top()) * scale && top < f32::from(upper.bottom()) * scale;
    assert!(!surfaces.iter().any(|quad| in_upper_pane(quad.bounds.top().as_f32())), "nothing of the view is in the upper pane");
}

/// Covers SPLIT-038: in a narrow pane beside another one the peek view, its strip included, is drawn inside its pane only.
#[test]
fn peek_view_when_its_pane_is_narrow_and_beside_another_should_stay_inside_it() {
    for (pane, share, goes_right) in [("editor-pane-left", "0.3", false), ("editor-pane-right", "0.7", true)] {
        // Arrange
        let (mut shell, _service, _target) = peeking_shell_on(&long_text()).expect("the window can be set up");
        shell.run(SPLIT, &[("direction", "side-by-side"), ("share", share)]);
        if goes_right {
            shell.run(NEXT_PANE, &[]);
        }
        shell.run("editor.set-selection", &[("anchor", "12"), ("head", "12")]);

        // Act
        shell.run("edit.peek-definition", &[]);
        shell.draw();

        // Assert
        let (area, view, tab) = (bounds(&mut shell, pane), bounds(&mut shell, "editor-embedded"), bounds(&mut shell, "peek-file-tab"));
        assert!(view.size.width > px(0.0) && tab.size.width > px(0.0), "{pane}: the view is drawn: {view:?}, {tab:?}");
        assert!(view.left() >= area.left() && view.right() <= area.right(), "{pane}: {view:?} in {area:?}");
        assert!(tab.left() >= area.left() && tab.left() < area.right(), "{pane}: {tab:?} in {area:?}");
    }
}

/// Covers PEEK-021 and SPLIT-015: each pane keeps its own rows whichever has the focus: with the focus in the pane without the view a page of the caret goes
/// by its lines, and back in the pane of the view its room is where it was.
#[test]
fn next_split_pane_when_a_peek_view_is_open_should_let_each_pane_keep_its_own_rows() {
    // Arrange
    let mut shell = split_shell_with_view().expect("the window can be set up");
    let view = bounds(&mut shell, "editor-embedded");
    let second_line = line_range(&long_text(), 2).start;

    // Act
    shell.run(NEXT_PANE, &[]);
    shell.draw();
    let while_other_focused = (bounds(&mut shell, "editor-embedded"), place_of(&mut shell, second_line..second_line + 1));
    shell.run("editor.caret-page-down", &[]);
    let after_page = state_at(&shell.fixture, &format!("{UPPER}/caret/line"));
    shell.run(NEXT_PANE, &[]);
    shell.draw();

    // Assert
    assert_eq!(while_other_focused.0, view, "the view stays where it is");
    assert!(while_other_focused.1.y < view.top(), "the second line is in the upper pane: {:?}", while_other_focused.1);
    assert!(after_page.as_u64().is_some_and(|line| line > 3), "a page of lines and not of what the room leaves: {after_page}");
    assert_eq!(bounds(&mut shell, "editor-embedded"), view, "the room is back below its line");
}

/// Covers PEEK-024 and SPLIT-012: when the pane of the view goes, the room comes to the pane that stays, which keeps its first line.
#[test]
fn remove_split_when_the_room_comes_above_the_lines_of_the_pane_that_stays_should_leave_that_pane_at_its_lines() {
    // Arrange
    let (fixture, _service, _target) = split_fixture().expect("the fixture can be set up");
    run_peek(&fixture);
    fixture.run(NEXT_PANE, &[]);
    for _ in 0..50 {
        fixture.run("editor.scroll-line-down", &[]);
    }

    // Act
    let outcome = fixture.run(REMOVE_SPLIT, &[("keep", "upper")]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(state_at(&fixture, "/firstVisibleLine"), json!(51));
    assert_eq!(peek(&fixture)["line"], json!(1), "the view is at its line, above those in view");
}

/// Covers PEEK-022: a press in the text of the other pane takes the keyboard out of the view, so that typing goes to that text, and a press in the editor
/// inside gives the pane of the view the focus and the view the keyboard.
#[test]
fn press_when_the_editor_is_split_should_move_the_keyboard_between_the_view_and_the_text_of_the_other_pane() {
    // Arrange
    let mut shell = split_shell_with_view().expect("the window can be set up");
    // Both panes show the first line; the upper one is the first from the top.
    let in_upper_text = place_of(&mut shell, 0..5);
    let (lower, view) = (bounds(&mut shell, "editor-pane-lower"), bounds(&mut shell, "editor-embedded"));

    // Act
    click(&mut shell, in_upper_text, Modifiers::none());
    let in_other_pane = (focused_pane(&shell.fixture), peek(&shell.fixture)["hasKeyboard"].clone());
    shell.window.simulate_input("typed ");
    shell.draw();
    let first_line = shell.fixture.text().lines().next().map(str::to_owned);
    click(&mut shell, point(view.center().x, view.bottom() - px(80.0)), Modifiers::none());

    // Assert
    assert!(in_upper_text.y < lower.top(), "the place that was pressed first is in the upper pane: {in_upper_text:?}");
    assert_eq!(in_other_pane, (json!("upper"), json!(false)), "the press in the upper pane takes the keyboard out of the view");
    assert!(first_line.as_deref().is_some_and(|line| line.contains("typed ")), "typing goes to the text of the upper pane: {first_line:?}");
    let back = peek(&shell.fixture);
    assert_eq!(focused_pane(&shell.fixture), json!("lower"), "the press in the editor inside gives its pane the focus");
    assert_eq!((&back["hasKeyboard"], back.get("pane")), (&json!(true), Some(&json!("lower"))), "{back}");
}

/// Covers PEEK-022 and SPLIT-013: a press on the strip of the view or in the margins beside it gives the pane of the view the focus, as a press anywhere
/// in a pane does, and leaves the keyboard in that pane's text and its caret where it is.
#[test]
fn strip_and_margins_of_the_peek_view_when_pressed_should_give_the_pane_of_the_view_the_focus_without_the_keyboard() {
    // Arrange
    let mut shell = split_shell_with_view().expect("the window can be set up");
    let (lower, view) = (bounds(&mut shell, "editor-pane-lower"), bounds(&mut shell, "editor-embedded"));
    let in_margins = point(lower.left() + (view.left() - lower.left()) / 2.0, view.center().y);
    let on_strip = point(view.left() + px(12.0), view.top() + px(8.0));
    let pressed_at = |drawn: &mut SurfaceShell, place| {
        drawn.run(NEXT_PANE, &[]);
        let before = focused_pane(&drawn.fixture);
        click(drawn, place, Modifiers::none());
        (before, focused_pane(&drawn.fixture), peek(&drawn.fixture)["hasKeyboard"].clone(), state_at(&drawn.fixture, "/split/panes/1/caret/character"))
    };

    // Act
    let after_margins = pressed_at(&mut shell, in_margins);
    let after_strip = pressed_at(&mut shell, on_strip);

    // Assert
    assert!(view.left() > lower.left(), "there are margins beside the view: {view:?} in {lower:?}");
    for (pressed, after) in [("the margins", after_margins), ("the strip", after_strip)] {
        assert_eq!((&after.0, &after.1), (&json!("upper"), &json!("lower")), "a press on {pressed} gives the lower pane the focus");
        assert_eq!(after.2, json!(false), "the keyboard is in the text of the pane after a press on {pressed}");
        assert_eq!(after.3, json!(13), "the caret of the lower pane stays in the name after a press on {pressed}");
    }
    assert!(peek(&shell.fixture).is_object(), "the view stays open");
}

/// Covers SPLIT-022 and PEEK-021: zooming the pane without the view changes nothing of the view.
#[test]
fn set_zoom_when_the_pane_without_the_peek_view_is_zoomed_should_leave_the_view_as_it_is() {
    // Arrange
    let mut shell = split_shell_with_view().expect("the window can be set up");
    let before = bounds(&mut shell, "editor-embedded");

    // Act
    shell.run(NEXT_PANE, &[]);
    shell.run("editor.set-zoom", &[("percent", "200")]);
    shell.draw();

    // Assert
    assert!(before.size.height > px(0.0), "the view is drawn: {before:?}");
    assert_eq!(bounds(&mut shell, "editor-embedded"), before, "the view is in the other pane, which was not zoomed");
}

/// Covers PEEK-024: when the split is removed and the pane of the view is the one that goes, the view is drawn in the pane that stays and typing goes
/// to that pane's text.
#[test]
fn remove_split_when_the_pane_of_the_peek_view_goes_should_draw_the_view_in_the_pane_that_stays_and_type_in_its_text() {
    // Arrange
    let mut shell = split_shell_with_view().expect("the window can be set up");

    // Act
    shell.run(REMOVE_SPLIT, &[("keep", "upper")]);
    shell.draw();
    shell.window.simulate_input("typed ");
    shell.draw();

    // Assert
    let view = peek(&shell.fixture);
    assert_eq!((view.get("pane"), &view["hasKeyboard"], &view["line"]), (Some(&Value::Null), &json!(false), &json!(1)), "{view}");
    assert!(shell.window.debug_bounds("editor-embedded").is_some(), "the view is drawn in the pane that stays");
    assert!(shell.fixture.text().starts_with("typed class Use"), "typing goes to the text, at the caret of the pane that stayed");
}
