//! Integration tests for the dialog Preview Changes of the quick actions (specs/editor/quick-actions.md): with its keys and buttons in a window, and by
//! command.

use std::{fs, sync::Arc};

use gpui::{Modifiers, Pixels, Quad, TestAppContext, VisualTestContext, px};
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_language::{ChangedFile, ChangedPlace, ChangedText, QuickActionChanges, QuickActionObstacle, Utf16Place, fixtures::FakeLanguageService};
use rustide_theme::Theme;
use rustide_user_interface::{CommandDispatcher, StateRegistry, to_color};
use serde_json::{Value, json};

use crate::{
    agent_operations::operation_of,
    quick_action_menu::{ADDED, AgentInFolder, HASH_OF_NOTHING, actions, active_file, change_at_start, status_bar, text_of_call},
    quick_action_preview::press_and_rest,
    quick_actions::{SAMPLE, shell_with_actions, wait},
    text_surface_shell::{ColorOf, SurfaceShell},
};

/// The command that opens the dialog.
const PREVIEW: &str = "edit.preview-quick-action-changes";

/// The command that selects a row.
const SELECT: &str = "edit.select-previewed-change";

/// The command that folds a row.
const TOGGLE: &str = "edit.toggle-previewed-change";

/// The command behind Apply.
const APPLY: &str = "edit.apply-previewed-changes";

/// The command behind Cancel.
const CANCEL: &str = "edit.cancel-previewed-changes";

/// What the tests choose: the first action of the first list.
const FIRST: &[(&str, &str)] = &[("list", "0"), ("action", "1")];

/// [`SAMPLE`] with the changes of [`two_places`].
const CHANGED: &str = "// New.\n\nclass Cart\n{\n    Cart cart;\n    int count;\n}\n";

/// Returns a change of the active file for the call numbered `call`, with a line at its start and one after its field.
fn two_places(shell: &SurfaceShell, service: &FakeLanguageService, call: usize) -> ChangedFile {
    let mut change = change_at_start(&active_file(&shell.fixture), text_of_call(service, call));
    change.edits.push(ChangedPlace { range: Utf16Place::new(29)..Utf16Place::new(29), text: "    int count;\n".to_owned() });
    change
}

/// Returns the shell with the menu open and the preview of [`two_places`] beside its first row.
fn shell_with_preview() -> Result<(SurfaceShell, Arc<FakeLanguageService>), String> {
    let (mut shell, service) = shell_with_actions(actions())?;
    press_and_rest(&mut shell, "ctrl-.");
    let change = two_places(&shell, &service, 0);
    service.answer_quick_action_changes_with(0, Ok(QuickActionChanges::Files(vec![change])));
    shell.draw();
    Ok((shell, service))
}

/// Returns the shell with the dialog open, and the window of the dialog.
fn shell_with_dialog() -> Result<(SurfaceShell, VisualTestContext), String> {
    let (mut shell, _) = shell_with_preview()?;
    shell.window.simulate_keystrokes("right enter");
    shell.draw();
    let dialog = dialog_window(&mut shell).ok_or("the dialog has no window")?;
    Ok((shell, dialog))
}

/// Returns the window beside the main window of `shell`, if there is one.
fn dialog_window(shell: &mut SurfaceShell) -> Option<VisualTestContext> {
    window_beside(&mut shell.window, &shell.fixture.context)
}

/// Returns the window of `context` beside `main_window`, if there is one, and makes it the active one.
pub(crate) fn window_beside(main_window: &mut VisualTestContext, context: &TestAppContext) -> Option<VisualTestContext> {
    let main = main_window.update(|window, _| window.window_handle());
    let handle = context.windows().into_iter().find(|handle| *handle != main)?;
    let mut dialog = VisualTestContext::from_window(handle, context);
    dialog.update(|window, _| window.activate_window());
    dialog.run_until_parked();
    Some(dialog)
}

/// Returns the dialog as somebody with `origin` reads it.
fn state_for(shell: &SurfaceShell, origin: CommandOrigin) -> Value {
    let read = |app: &mut gpui::App| CommandDispatcher::run_for(app, origin, |origin_app| StateRegistry::read(origin_app, "editor.previewed-changes"));
    shell.fixture.context.update(read).unwrap_or_else(|| json!("missing"))
}

/// Returns whether the dialog is open.
pub(crate) fn is_dialog_open(shell: &SurfaceShell) -> bool {
    state(shell) != Value::Null
}

/// Returns the dialog as the user's automation reads it.
fn state(shell: &SurfaceShell) -> Value {
    state_for(shell, CommandOrigin::User)
}

/// Returns the selected row and the line of the caret in the code.
fn place(shell: &SurfaceShell) -> (Value, Value) {
    let state = state(shell);
    (state.get("row").cloned().unwrap_or_default(), state.pointer("/code/line").cloned().unwrap_or_default())
}

/// Returns the texts of the rows that show.
fn row_texts(shell: &SurfaceShell) -> Vec<String> {
    let rows = state(shell).get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
    rows.iter().filter_map(|row| Some(row.get("text")?.as_str()?.to_owned())).collect()
}

/// Presses `keys` in `dialog`.
fn press(shell: &mut SurfaceShell, dialog: &mut VisualTestContext, keys: &str) {
    dialog.simulate_keystrokes(keys);
    dialog.run_until_parked();
    shell.draw();
}

/// Clicks the middle of the element `selector` of `window`. A missing element is clicked nowhere, and the test then misses what the click does.
pub(crate) fn click(window: &mut VisualTestContext, selector: &'static str) {
    if let Some(bounds) = window.debug_bounds(selector) {
        window.simulate_click(bounds.center(), Modifiers::none());
    }
    window.run_until_parked();
}

/// Returns what is painted in `color` in `window`.
fn painted(window: &mut VisualTestContext, color: ColorOf) -> Vec<Quad> {
    let wanted = to_color(color(&Theme::dark().colors));
    let mut quads = window.update(|drawn, _| drawn.painted_quads());
    quads.retain(|quad| quad.background.as_solid() == Some(wanted));
    quads
}

/// Returns whether the menu is open.
fn is_menu_open(shell: &SurfaceShell) -> Option<bool> {
    shell.fixture.state().pointer("/quickActions/isMenuOpen").and_then(Value::as_bool)
}

/// Covers QUICKACT-011: Right goes to the link below the code and Enter opens the dialog there, as a click does. The menu closes, and the dialog has the tree,
/// the text after the change and the buttons, one below the other.
#[test]
fn preview_when_its_link_is_chosen_should_open_the_dialog() {
    for by_click in [false, true] {
        // Arrange
        let (mut shell, service) = shell_with_preview().expect("the preview shows");
        let before = state(&shell);

        // Act
        if by_click {
            click(&mut shell.window, "quick-action-preview-changes");
        } else {
            shell.window.simulate_keystrokes("right enter");
        }
        shell.draw();

        // Assert
        let mut dialog = dialog_window(&mut shell).expect("the dialog has a window");
        let path = active_file(&shell.fixture);
        let rows = json!([
            { "row": 0, "depth": 0, "kind": "changes", "text": "Changes", "isFolded": false },
            { "row": 1, "depth": 1, "kind": "file", "text": "Cart.cs", "path": path.to_string_lossy(), "isFolded": false },
            { "row": 2, "depth": 2, "kind": "place", "text": "// New.", "firstLine": 1, "lastLine": 1 },
            { "row": 3, "depth": 2, "kind": "place", "text": "int count;", "firstLine": 6, "lastLine": 6 },
        ]);
        let code = json!({ "path": path.to_string_lossy(), "text": CHANGED, "line": 1 });
        let expected = json!({ "title": "Preview Changes", "heading": "Fix it", "rows": rows, "rowCount": 4, "row": 0, "code": code });
        assert_eq!(before, Value::Null, "by click: {by_click}");
        assert_eq!(state(&shell), expected, "by click: {by_click}");
        assert_eq!((is_menu_open(&shell), service.quick_action_changes_calls().len()), (Some(false), 1), "by click: {by_click}");
        assert_eq!(shell.fixture.text(), SAMPLE, "by click: {by_click}");
        let parts = ["previewed-changes-heading", "previewed-changes-tree", "previewed-changes-label", "previewed-changes-code", "dialog-button-Apply"];
        let places = parts.map(|name| dialog.debug_bounds(name).unwrap_or_default());
        assert!(places.windows(2).all(|pair| pair[0].size.height > px(0.0) && pair[0].bottom() <= pair[1].top()), "by click: {by_click}, {places:?}");
        let (apply, cancel) = (places[4], dialog.debug_bounds("dialog-button-Cancel").unwrap_or_default());
        let room = dialog.update(|window, _| window.viewport_size());
        assert!(apply.right() < cancel.left() && cancel.right() < room.width && cancel.bottom() < room.height, "{apply:?}, {cancel:?} in {room:?}");
    }
}

/// Covers QUICKACT-010 and QUICKACT-011: the link stays in view below a long change, and is underlined when the keys are at it.
#[test]
fn preview_when_the_change_is_long_should_keep_the_link_in_view() {
    // Arrange
    let (mut shell, service) = shell_with_actions(actions()).expect("the file opens");
    press_and_rest(&mut shell, "ctrl-.");
    let mut change = change_at_start(&active_file(&shell.fixture), text_of_call(&service, 0));
    change.edits.iter_mut().for_each(|edit| edit.text = ADDED.repeat(500));

    // Act
    service.answer_quick_action_changes_with(0, Ok(QuickActionChanges::Files(vec![change])));
    shell.draw();
    shell.draw();

    // Assert
    let [link, ground, all] =
        ["quick-action-preview-changes", "quick-action-preview-ground", "quick-action-preview"].map(|name| shell.window.debug_bounds(name).unwrap_or_default());
    assert!(link.size.height > px(0.0) && ground.bottom() <= link.top() && link.bottom() <= all.bottom(), "{link:?} below {ground:?} in {all:?}");
}

/// Covers QUICKACT-011: the arrows go through the tree from the first row and the code follows; Left folds a row and Right unfolds it.
#[test]
fn dialog_when_the_arrows_are_pressed_should_show_the_selected_place() {
    let cases = [
        ("down", (1, 1), 4),
        ("down down", (2, 1), 4),
        ("down down down", (3, 6), 4),
        ("down down down up", (2, 1), 4),
        ("down left", (1, 1), 2),
        ("left", (0, 1), 1),
        ("left right down", (1, 1), 4),
    ];
    for (keys, (row, line), row_count) in cases {
        // Arrange
        let (mut shell, mut dialog) = shell_with_dialog().expect("the dialog opens");

        // Act
        press(&mut shell, &mut dialog, keys);

        // Assert
        assert_eq!(place(&shell), (json!(row), json!(line)), "keys: {keys}");
        assert_eq!(row_texts(&shell).len(), row_count, "keys: {keys}");
    }
}

/// Covers QUICKACT-011: a click on a row selects it.
#[test]
fn dialog_when_a_row_is_clicked_should_show_its_place() {
    // Arrange
    let (mut shell, mut dialog) = shell_with_dialog().expect("the dialog opens");

    // Act
    click(&mut dialog, "previewed-changes-row-3");
    shell.draw();

    // Assert
    assert_eq!(place(&shell), (json!(3), json!(6)));
}

/// Covers QUICKACT-011 and QUICKACT-012: Enter applies from everywhere but Cancel, Esc and the close button give up, and Tab goes from the tree to the code,
/// Apply, Cancel and back. Applying is one step to undo, and afterwards the text has the keyboard and no menu is open.
#[test]
fn dialog_when_it_is_answered_should_apply_or_give_up() {
    type Answer = fn(&mut VisualTestContext);
    let cases: [(&str, Answer, bool); 13] = [
        ("Enter in the tree", |dialog| dialog.simulate_keystrokes("enter"), true),
        ("Enter in the code", |dialog| dialog.simulate_keystrokes("tab enter"), true),
        ("Enter on Apply", |dialog| dialog.simulate_keystrokes("tab tab enter"), true),
        ("Space on Apply", |dialog| dialog.simulate_keystrokes("tab tab space"), true),
        ("Enter on Cancel", |dialog| dialog.simulate_keystrokes("tab tab tab enter"), false),
        ("Tab around", |dialog| dialog.simulate_keystrokes("tab tab tab tab enter"), true),
        ("Shift+Tab to Cancel", |dialog| dialog.simulate_keystrokes("shift-tab enter"), false),
        ("Shift+Tab from the code to Cancel", |dialog| dialog.simulate_keystrokes("tab shift-tab shift-tab enter"), false),
        ("Esc in the tree", |dialog| dialog.simulate_keystrokes("escape"), false),
        ("Esc in the code", |dialog| dialog.simulate_keystrokes("tab escape"), false),
        ("a click on Apply", |dialog| click(dialog, "dialog-button-Apply"), true),
        ("a click on Cancel", |dialog| click(dialog, "dialog-button-Cancel"), false),
        ("the close button", |dialog| click(dialog, "dialog-close"), false),
    ];
    for (case, answer, is_applied) in cases {
        // Arrange
        let (mut shell, mut dialog) = shell_with_dialog().expect("the dialog opens");

        // Act
        answer(&mut dialog);
        shell.draw();

        // Assert
        assert_eq!(shell.fixture.text(), if is_applied { CHANGED } else { SAMPLE }, "case: {case}, {}", status_bar(&shell.fixture));
        assert_eq!((state(&shell), shell.fixture.context.windows().len()), (Value::Null, 1), "case: {case}");
        assert_ne!(is_menu_open(&shell), Some(true), "case: {case}");
        let caret = shell.fixture.selection();
        assert_eq!(caret, if is_applied { (11, 11) } else { (3, 3) }, "case: {case}: the caret stays at its text");
        if is_applied {
            shell.run("edit.undo", &[]);
            assert_eq!(shell.fixture.text(), SAMPLE, "case: {case}: one step to undo");
        }
        shell.window.update(|window, _| window.activate_window());
        shell.window.simulate_input("x");
        shell.draw();
        assert_eq!(shell.fixture.text(), "\nclxass Cart\n{\n    Cart cart;\n}\n", "case: {case}: the text has the keyboard");
    }
}

/// Covers QUICKACT-011: the code can be read and copied with the keys, and nothing can be typed in it.
#[test]
fn dialog_when_the_code_has_the_keyboard_should_move_and_copy_but_not_edit() {
    // Arrange
    let (mut shell, mut dialog) = shell_with_dialog().expect("the dialog opens");

    // Act
    press(&mut shell, &mut dialog, "tab down down");
    let moved = place(&shell);
    dialog.simulate_input("x");
    press(&mut shell, &mut dialog, "backspace delete ctrl-x ctrl-a ctrl-c");
    let copied = shell.fixture.context.read_from_clipboard().and_then(|item| item.text());

    // Assert
    assert_eq!(moved, (json!(0), json!(3)));
    assert_eq!(copied.as_deref(), Some(CHANGED));
    assert_eq!(state(&shell).pointer("/code/text"), Some(&json!(CHANGED)));
    assert_eq!((shell.fixture.text().as_str(), shell.fixture.selection()), (SAMPLE, (3, 3)));
}

/// Covers QUICKACT-011: the changed places stand on their own ground from their first character on, and nothing else does.
#[test]
fn dialog_when_it_is_drawn_should_mark_the_changed_places() {
    // Arrange
    let (_shell, mut dialog) = shell_with_dialog().expect("the dialog opens");

    // Act
    let marks = painted(&mut dialog, |colors| colors.previewed_change_fill);

    // Assert
    let places: Vec<_> = marks.iter().map(|quad| (quad.bounds.left().as_f32(), quad.bounds.size.width.as_f32())).collect();
    let [(first_left, first_width), (second_left, second_width)] = places.as_slice() else { panic!("two places are marked: {places:?}") };
    assert!(second_left > first_left, "the second one is indented: {places:?}");
    assert!(second_width > first_width, "it has more characters: {places:?}");
}

/// Covers QUICKACT-011: below the code is where the caret is, and nothing else about the text.
#[test]
fn dialog_when_it_is_drawn_should_tell_only_the_place_of_the_caret() {
    // Arrange
    let (_shell, mut dialog) = shell_with_dialog().expect("the dialog opens");

    // Act
    let shown = ["editor-caret-position", "editor-indentation", "editor-line-ending", "editor-zoom-box"].map(|name| dialog.debug_bounds(name).is_some());

    // Assert
    assert_eq!(shown, [true, false, false, false]);
}

/// Covers QUICKACT-011: a place out of view comes into view when its row is selected, also in a long file with very many of them.
#[test]
fn select_previewed_change_when_the_place_is_far_away_should_show_it() {
    // Arrange
    let (mut shell, service) = shell_with_actions(actions()).expect("the file opens");
    press_and_rest(&mut shell, "ctrl-.");
    let mut change = change_at_start(&active_file(&shell.fixture), text_of_call(&service, 0));
    let long = "    // Long.\n".repeat(3_000);
    change.edits.push(ChangedPlace { range: Utf16Place::new(12)..Utf16Place::new(12), text: long });
    change.edits.push(ChangedPlace { range: Utf16Place::new(29)..Utf16Place::new(29), text: "    int count;\n".to_owned() });
    service.answer_quick_action_changes_with(0, Ok(QuickActionChanges::Files(vec![change])));
    shell.draw();
    shell.window.simulate_keystrokes("right enter");
    shell.draw();
    let mut dialog = dialog_window(&mut shell).expect("the dialog has a window");
    let caret_at =
        |shown: &mut VisualTestContext| -> Vec<Pixels> { shown.debug_bounds("previewed-changes-code").map(|bounds| bounds.top()).into_iter().collect() };
    let before = caret_at(&mut dialog);

    // Act
    let outcome = shell.fixture.run(SELECT, &[("row", "4")]);
    shell.draw();
    dialog.run_until_parked();

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(place(&shell), (json!(4), json!(3_006)));
    assert_eq!(caret_at(&mut dialog), before, "only the code scrolls");
    let marks = painted(&mut dialog, |colors| colors.previewed_change_fill);
    let widest = marks.iter().map(|quad| quad.bounds.size.width.as_f32()).fold(0.0, f32::max);
    let last_places = marks.iter().filter(|quad| quad.bounds.size.width.as_f32() >= widest).count();
    assert!(last_places == 1 && marks.len() < 40, "the last place, which is wider than the long one, is in view: {marks:?}");
}

/// Covers QUICKACT-011 and QUICKACT-018: the dialog works by command, without a menu and without a window, and asks for the changes when nobody has yet.
#[test]
fn preview_quick_action_changes_when_no_preview_is_there_should_ask_for_the_changes() {
    // Arrange
    let (mut shell, service) = shell_with_actions(actions()).expect("the file opens");

    // Act
    let outcome = shell.fixture.run(PREVIEW, FIRST);
    shell.draw();
    let while_waiting = state(&shell);
    let change = two_places(&shell, &service, 0);
    service.answer_quick_action_changes_with(0, Ok(QuickActionChanges::Files(vec![change])));
    shell.draw();

    // Assert
    assert_eq!((outcome, while_waiting), (CommandOutcome::Completed, Value::Null));
    assert_eq!(row_texts(&shell), ["Changes", "Cart.cs", "// New.", "int count;"]);
    let again = shell.fixture.run(PREVIEW, FIRST);
    assert!(matches!(&again, CommandOutcome::Failed { message } if message.contains("open already")), "{again:?}");
    assert_eq!(shell.fixture.run(APPLY, &[]), CommandOutcome::Completed);
    shell.draw();
    assert_eq!((shell.fixture.text().as_str(), state(&shell)), (CHANGED, Value::Null));
    assert_eq!(service.quick_action_changes_calls().len(), 1, "the changes that were shown are made");
}

/// Covers QUICKACT-011, QUICKACT-026 and QUICKACT-027: no dialog opens when the user gives it up, the caret goes, the text changes or there is nothing to show.
#[test]
fn preview_quick_action_changes_when_there_is_nothing_to_show_should_open_no_dialog() {
    type Meanwhile = fn(&mut SurfaceShell);
    let cases: [(&str, Meanwhile, Option<QuickActionChanges>, &str); 5] = [
        ("Esc", |shell| shell.window.simulate_keystrokes("escape"), None, ""),
        ("the caret goes", |shell| shell.window.simulate_keystrokes("down"), None, ""),
        ("the text changes", |shell| shell.window.simulate_input("x"), None, ""),
        ("nothing", |_| {}, Some(QuickActionChanges::Nothing), "changes nothing"),
        ("not possible", |_| {}, Some(QuickActionChanges::NotPossible(QuickActionObstacle::Project)), "change a project"),
    ];
    for (case, meanwhile, answer, expected) in cases {
        // Arrange
        let (mut shell, service) = shell_with_actions(actions()).expect("the file opens");
        shell.fixture.run(PREVIEW, FIRST);
        shell.draw();

        // Act
        meanwhile(&mut shell);
        shell.draw();
        let is_given_up = service.is_quick_action_changes_cancelled(0);
        let gives_up = answer.is_none();
        if let Some(answer) = answer {
            service.answer_quick_action_changes_with(0, Ok(answer));
        }
        shell.draw();

        // Assert
        assert_eq!((state(&shell), is_given_up), (Value::Null, gives_up), "case: {case}");
        assert!(status_bar(&shell.fixture).contains(expected), "case: {case}, {}", status_bar(&shell.fixture));
    }
}

/// Covers QUICKACT-011: when the text has changed while the dialog was open, Apply closes it, changes nothing and says so.
#[test]
fn apply_previewed_changes_when_the_text_has_changed_should_change_nothing() {
    // Arrange
    let (mut shell, mut dialog) = shell_with_dialog().expect("the dialog opens");
    let path = active_file(&shell.fixture).to_string_lossy().into_owned();
    shell.run("editor.insert-text", &[("text", "y"), ("path", &path)]);
    let edited = shell.fixture.text();

    // Act
    press(&mut shell, &mut dialog, "enter");

    // Assert
    assert_ne!(edited, SAMPLE);
    assert_eq!((shell.fixture.text(), state(&shell)), (edited, Value::Null));
    assert!(status_bar(&shell.fixture).contains("Fix it"), "{}", status_bar(&shell.fixture));
}

/// Covers QUICKACT-011: when the document was closed while the dialog was open, Apply says so.
#[test]
fn apply_previewed_changes_when_the_document_is_closed_should_say_so() {
    // Arrange
    let (mut shell, _dialog) = shell_with_dialog().expect("the dialog opens");
    shell.run("window.close-document", &[]);

    // Act
    let outcome = shell.fixture.run(APPLY, &[]);

    // Assert
    assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains("not open any more")), "{outcome:?}");
    assert_eq!(state(&shell), Value::Null);
}

/// Covers QUICKACT-011 and QUICKACT-018: the commands for the dialog need it, and rows that it has.
#[test]
fn commands_of_the_dialog_when_they_cannot_do_anything_should_say_why() {
    // Arrange
    let (shell, _) = shell_with_actions(actions()).expect("the file opens");
    let (open, _dialog) = shell_with_dialog().expect("the dialog opens");
    let cases = [(SELECT, "9", "no row with this number"), (SELECT, "x", "whole number"), (TOGGLE, "2", "can be folded"), (TOGGLE, "9", "can be folded")];

    for (command, arguments) in [(SELECT, [("row", "0")].as_slice()), (TOGGLE, &[("row", "0")]), (APPLY, &[]), (CANCEL, &[])] {
        // Act
        let outcome = shell.fixture.run(command, arguments);

        // Assert
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains("is not open")), "{command}: {outcome:?}");
    }
    for (command, row, expected) in cases {
        let outcome = open.fixture.run(command, &[("row", row)]);
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains(expected)), "{command} {row}: {outcome:?}");
        assert_eq!(place(&open), (json!(0), json!(1)), "{command} {row}");
    }
}

/// Covers QUICKACT-011: folding what hides the selected row selects the folded row, and selecting a row inside unfolds it.
#[test]
fn toggle_previewed_change_when_the_selected_row_is_below_should_select_the_folded_one() {
    // Arrange
    let (shell, _dialog) = shell_with_dialog().expect("the dialog opens");
    shell.fixture.run(SELECT, &[("row", "3")]);

    // Act
    let outcome = shell.fixture.run(TOGGLE, &[("row", "1")]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!((row_texts(&shell).len(), place(&shell)), (2, (json!(1), json!(1))));
    shell.fixture.run(SELECT, &[("row", "3")]);
    assert_eq!((row_texts(&shell).len(), place(&shell)), (4, (json!(3), json!(6))));
}

/// Runs `command` on behalf of `origin`, for the row 1 when it is about one.
fn run_for(shell: &SurfaceShell, origin: CommandOrigin, command: &'static str) -> CommandOutcome {
    let arguments = CommandArguments::default();
    let arguments = if [SELECT, TOGGLE].contains(&command) { arguments.with("row", "1") } else { arguments };
    let run = |app: &mut gpui::App| CommandDispatcher::run(CommandId::new(command), &arguments, app);
    let outcome = shell.fixture.context.update(|app| CommandDispatcher::run_for(app, origin, run));
    shell.fixture.settle();
    outcome
}

/// Covers QUICKACT-018 and QUICKACT-030: an agent that may not use one of the files reads neither names nor texts, selects nothing and applies nothing. It can
/// close the dialog. Another agent can do everything.
#[test]
fn dialog_when_an_agent_may_not_use_a_file_should_be_closed_to_it() {
    for is_outside in [false, true] {
        // Arrange
        let (mut shell, service) = shell_with_actions(actions()).expect("the file opens");
        let agent = AgentInFolder::new(&shell.fixture);
        let elsewhere = tempfile::tempdir().expect("a folder can be made");
        let other = if is_outside { elsewhere.path().join("Secret.cs") } else { active_file(&shell.fixture).with_file_name("Shelf.cs") };
        fs::write(&other, "").expect("the file can be written");
        shell.fixture.run(PREVIEW, FIRST);
        shell.draw();
        let files = vec![change_at_start(&other, ChangedText::Closed(HASH_OF_NOTHING.to_owned())), two_places(&shell, &service, 0)];
        service.answer_quick_action_changes_with(0, Ok(QuickActionChanges::Files(files)));
        shell.draw();
        let of_user = state(&shell);

        // Act
        let read = state_for(&shell, agent.origin);
        let outcomes = [SELECT, TOGGLE, APPLY].map(|command| run_for(&shell, agent.origin, command));

        // Assert
        assert_eq!(of_user.pointer("/rows/1/text"), Some(&json!("Cart.cs")), "outside: {is_outside}: the active file comes first");
        assert_eq!(of_user.get("rowCount"), Some(&json!(6)), "outside: {is_outside}");
        if is_outside {
            assert_eq!(read, json!({ "title": "Preview Changes", "isClosedToYou": true }));
            for outcome in outcomes {
                assert!(
                    matches!(&outcome, CommandOutcome::Failed { message } if message.contains("closed to you") && !message.contains("Secret")),
                    "{outcome:?}"
                );
            }
            assert_eq!(state(&shell), of_user, "nothing has changed");
            assert_eq!(run_for(&shell, agent.origin, CANCEL), CommandOutcome::Completed);
        } else {
            assert_eq!(read, of_user);
            assert!(shell.fixture.text().starts_with(ADDED), "{outcomes:?}");
        }
        assert_eq!(state(&shell), Value::Null, "outside: {is_outside}");
        wait(&shell.fixture, 1);
    }
}

/// Covers QUICKACT-011, "An agent and a closed file", and QUICKACT-030: an agent that asks for the dialog itself gets none when it may not use one of the
/// files, and its operation ends in the same words whether that file is there. The user's status bar stays as it was.
#[test]
fn preview_quick_action_changes_when_an_agent_may_not_use_a_file_should_open_no_dialog() {
    for is_there in [true, false] {
        // Arrange
        let (mut shell, service) = shell_with_actions(actions()).expect("the file opens");
        let agent = AgentInFolder::new(&shell.fixture);
        let elsewhere = tempfile::tempdir().expect("a folder can be made");
        let secret = elsewhere.path().join("Secret.cs");
        if is_there {
            fs::write(&secret, "").expect("the file can be written");
        }
        let status = status_bar(&shell.fixture);
        let outcome = agent.run(&shell.fixture, PREVIEW);

        // Act
        let files = vec![two_places(&shell, &service, 0), change_at_start(&secret, ChangedText::Closed(HASH_OF_NOTHING.to_owned()))];
        service.answer_quick_action_changes_with(0, Ok(QuickActionChanges::Files(files)));
        shell.draw();

        // Assert
        let operation = operation_of(&shell.fixture, agent.origin, &outcome);
        let expected = (Some(&json!("failed")), Some(&json!("The action changes a file that you may not use.")));
        assert_eq!((operation.get("status"), operation.get("message")), expected, "there: {is_there}");
        assert_eq!((state(&shell), state_for(&shell, agent.origin)), (Value::Null, Value::Null), "there: {is_there}");
        assert_eq!(status_bar(&shell.fixture), status, "there: {is_there}");
        assert!(matches!(run_for(&shell, agent.origin, CANCEL), CommandOutcome::Failed { .. }), "there: {is_there}: there is nothing to cancel");
    }
}
