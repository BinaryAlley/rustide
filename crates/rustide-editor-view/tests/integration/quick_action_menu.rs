//! Integration tests for the menu of the quick actions, for choosing one, and for what automation reads of them (specs/editor/quick-actions.md).

use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::{App, Entity, Focusable as _, Modifiers, VisualTestContext, point, px};
use rustide_commands::{AgentConnectionId, CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_editor::EditorModel;
use rustide_editor_view::ComparisonDocument;
use rustide_language::{
    ChangedFile, ChangedPlace, ChangedText, LanguageServiceError, QuickAction, QuickActionChanges, QuickActionId, QuickActionKind, QuickActionList,
    QuickActionListId, QuickActionObstacle, Utf16Place, fixtures::FakeLanguageService,
};
use rustide_testkit::link_folder;
use rustide_text::{ComparedSide, TextVersion};
use rustide_user_interface::{
    AgentFolders, ClosedFolder, ClosedFolders, CommandDispatcher, FolderPlace, LanguageHostStops, LanguageKnowledge, StateRegistry, StatusMessage,
};
use serde_json::{Value, json};

use crate::{
    agent_operations::operation_of,
    comparison_document::{compare, open_main_window, side},
    editor_context_menu::right_click,
    editor_fixture::EditorFixture,
    quick_actions::{GLYPH, SAMPLE, action, editor_with_actions, select, shell_with_actions, wait},
    text_surface_shell::{SurfaceShell, place_of},
};

/// The command that opens the menu.
const QUICK_ACTIONS: &str = "edit.quick-actions";

/// The command that applies an action.
const APPLY: &str = "edit.apply-quick-action";

/// The SHA-256 of an empty text.
pub(crate) const HASH_OF_NOTHING: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

/// What opens the menu in a window.
type OpenMenu<'opener> = &'opener dyn Fn(&mut SurfaceShell);

/// Returns a fix, and a refactoring of another group with a submenu.
pub(crate) fn actions() -> Vec<QuickAction> {
    let constant = QuickAction {
        children: vec![action(3, "For this place", 0, QuickActionKind::Refactoring), action(4, "For all places", 0, QuickActionKind::Refactoring)],
        ..action(2, "Introduce constant", 1, QuickActionKind::Refactoring)
    };
    vec![action(1, "Fix it", 0, QuickActionKind::Error), constant]
}

/// Returns whether the menu is open, as automation reads it.
fn is_menu_open(fixture: &EditorFixture) -> bool {
    fixture.state().pointer("/quickActions/isMenuOpen") == Some(&json!(true))
}

/// Returns what the status bar says.
pub(crate) fn status_bar(fixture: &EditorFixture) -> String {
    fixture.context.read(|app| StatusMessage::text(app).to_string())
}

/// The line that the changes of these tests put at the start of a file.
pub(crate) const ADDED: &str = "// New.\n";

/// Returns a change of the file at `path` that puts [`ADDED`] at its start, for its `text`.
pub(crate) fn change_at_start(path: &Path, text: ChangedText) -> ChangedFile {
    ChangedFile { path: path.to_path_buf(), text, edits: vec![ChangedPlace { range: Utf16Place::new(0)..Utf16Place::new(0), text: ADDED.to_owned() }] }
}

/// Returns which text the call for changes numbered `call` was made for.
pub(crate) fn text_of_call(service: &FakeLanguageService, call: usize) -> ChangedText {
    ChangedText::Open(service.quick_action_changes_calls().get(call).map_or(TextVersion::new(0), |(snapshot, ..)| snapshot.version()))
}

/// Returns the path of the active document.
pub(crate) fn active_file(fixture: &EditorFixture) -> PathBuf {
    PathBuf::from(fixture.active_path().unwrap_or_default())
}

/// Returns the text of the open document called `name` and whether it has unsaved changes, or `None` when it is not open.
pub(crate) fn open_document(fixture: &EditorFixture, name: &str) -> Option<(String, bool)> {
    let state = fixture.context.read(|app| StateRegistry::read(app, "shell.documents"))?;
    let has_name = |document: &&Value| document.get("path").and_then(Value::as_str).is_some_and(|path| Path::new(path).ends_with(name));
    // The path of a comparison's tab ends with the name of its file too.
    let is_document = |document: &&Value| has_name(document) && document.get("isFile") != Some(&Value::Bool(false));
    // One that only comparisons show has no tab, and is listed apart (COMPARE-109).
    let find_in = |list: &str| state.get(list)?.as_array()?.iter().find(is_document);
    let document = find_in("documents").or_else(|| find_in("withoutTab"))?;
    Some((document.pointer("/state/text")?.as_str()?.to_owned(), document.get("isDirty")?.as_bool()?))
}

/// Covers QUICKACT-004, QUICKACT-006 and QUICKACT-007: the keys, the glyph and the context menu open the menu below the glyph.
#[test]
fn quick_actions_when_asked_for_should_open_the_menu_below_the_glyph() {
    let by_glyph = |shell: &mut SurfaceShell| {
        let glyph = shell.window.debug_bounds(GLYPH).unwrap_or_default().center();
        shell.window.simulate_click(glyph, Modifiers::none());
    };
    let by_context_menu = |shell: &mut SurfaceShell| {
        let place = place_of(shell, 3..4);
        right_click(shell, place);
        shell.draw();
        let row = shell.window.debug_bounds("menu-0-row-0").unwrap_or_default().center();
        shell.window.simulate_click(row, Modifiers::none());
    };
    let cases: [(&str, OpenMenu<'_>); 4] = [
        ("Ctrl+.", &|shell| shell.window.simulate_keystrokes("ctrl-.")),
        ("Alt+Enter", &|shell| shell.window.simulate_keystrokes("alt-enter")),
        ("the glyph", &by_glyph),
        ("the context menu", &by_context_menu),
    ];
    for (case, open) in cases {
        // Arrange
        let (mut shell, _) = shell_with_actions(actions()).expect("the file opens");
        let was_open = is_menu_open(&shell.fixture);

        // Act
        open(&mut shell);
        shell.draw();
        wait(&shell.fixture, 250);
        shell.draw();

        // Assert
        assert!(!was_open && is_menu_open(&shell.fixture), "case: {case}");
        let menu = shell.window.debug_bounds("menu-0").expect("the menu is drawn");
        let glyph = shell.window.debug_bounds(GLYPH).expect("the glyph is drawn");
        assert!((menu.left() - glyph.left()).abs() < px(2.0) && (menu.top() - glyph.bottom()).abs() < px(2.0), "case: {case}, {menu:?} below {glyph:?}");
        assert!(shell.window.debug_bounds("menu-0-row-2").is_some(), "case: {case}, a line is between the two groups");
        assert!(shell.window.debug_bounds("menu-0-row-3").is_none(), "case: {case}");
    }
}

/// Covers QUICKACT-006: while the answer is on its way nothing opens, and then the menu does, without waiting for the caret to rest.
#[test]
fn quick_actions_when_nothing_is_known_yet_should_open_the_menu_with_the_answer() {
    // Arrange
    let (fixture, service) = editor_with_actions(actions()).expect("the file opens");
    service.hold_quick_actions();
    select(&fixture, 3, 3);

    // Act
    fixture.run(QUICK_ACTIONS, &[]);
    fixture.settle();
    let (asked, was_open) = (service.quick_action_calls().len(), is_menu_open(&fixture));
    service.answer_quick_actions(0);
    fixture.settle();

    // Assert
    assert_eq!((asked, was_open), (1, false));
    assert!(is_menu_open(&fixture));
}

/// Covers QUICKACT-006 and QUICKACT-026: the caret, the text and Escape give the request up, so that no menu opens later.
#[test]
fn quick_actions_when_the_user_goes_on_should_give_the_request_up() {
    let cases: [(&str, &str); 3] = [("the caret", "right"), ("the text", "x"), ("Escape", "escape")];
    for (case, key) in cases {
        // Arrange
        let (mut shell, service) = shell_with_actions(actions()).expect("the file opens");
        service.hold_quick_actions();
        select(&shell.fixture, 4, 4);
        shell.draw();
        shell.window.simulate_keystrokes("ctrl-.");
        shell.draw();
        let calls = service.quick_action_calls().len();

        // Act
        shell.window.simulate_keystrokes(key);
        shell.draw();
        service.answer_quick_actions(calls - 1);
        shell.draw();

        // Assert
        assert_eq!(calls, 2, "case: {case}");
        assert!(!is_menu_open(&shell.fixture), "case: {case}");
        assert!(shell.window.debug_bounds("menu-0").is_none(), "case: {case}");
    }
}

/// Covers QUICKACT-006 and QUICKACT-017: the status bar says why no menu opens.
#[test]
fn quick_actions_when_there_is_nothing_to_show_should_say_so_in_the_status_bar() {
    let away = || LanguageServiceError::Unavailable { reason: "it is away".to_owned() };
    let empty = |version| Ok(QuickActionList { id: QuickActionListId::new(0), version, actions: Vec::new() });
    for (case, is_away, expected) in [("nothing", false, "No quick actions here"), ("no host", true, "it is away")] {
        // Arrange
        let (fixture, service) = editor_with_actions(actions()).expect("the file opens");
        service.hold_quick_actions();
        fixture.run(QUICK_ACTIONS, &[]);
        fixture.settle();
        let version = service.quick_action_calls().first().map_or(TextVersion::new(0), |(snapshot, _)| snapshot.version());

        // Act
        service.answer_quick_actions_with(0, if is_away { Err(away()) } else { empty(version) });
        fixture.settle();

        // Assert
        assert!(status_bar(&fixture).contains(expected), "case: {case}, status: {}", status_bar(&fixture));
        assert_eq!(fixture.state().get("quickActions"), Some(&Value::Null), "case: {case}");
    }
}

/// Covers QUICKACT-020: the command is disabled in a file whose language has no quick actions.
#[test]
fn quick_actions_when_the_file_has_no_language_service_should_be_disabled() {
    // Arrange
    let (fixture, _) = editor_with_actions(actions()).expect("the file opens");
    let is_enabled = |editor: &EditorFixture| editor.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new(QUICK_ACTIONS)));
    let in_code = is_enabled(&fixture);

    // Act
    fixture.open("Notes.txt", SAMPLE).expect("the file opens");

    // Assert
    assert!(in_code && !is_enabled(&fixture));
}

/// Covers QUICKACT-009: a character closes the menu and is typed, and a press beside it puts the caret there.
#[test]
fn menu_when_the_user_goes_on_in_the_text_should_close() {
    // Arrange
    let (mut shell, _) = shell_with_actions(actions()).expect("the file opens");
    let beside_menu = place_of(&mut shell, 18..19) + point(px(600.0), px(0.0));
    shell.window.simulate_keystrokes("ctrl-.");
    shell.draw();

    // Act
    shell.window.simulate_keystrokes("x");
    shell.draw();
    let after_typing = (is_menu_open(&shell.fixture), shell.window.debug_bounds("menu-0").is_some(), shell.fixture.text());
    shell.window.simulate_keystrokes("ctrl-.");
    shell.draw();
    wait(&shell.fixture, 250);
    shell.draw();
    let was_open = is_menu_open(&shell.fixture);
    shell.window.simulate_click(beside_menu, Modifiers::none());
    shell.draw();

    // Assert
    assert_eq!(after_typing, (false, false, SAMPLE.replacen("cl", "clx", 1)));
    assert!(was_open && !is_menu_open(&shell.fixture));
    assert_eq!(shell.fixture.state().pointer("/caret/line"), Some(&json!(4)));
}

/// Covers QUICKACT-026: the menu goes when the host stops, and stays with its list when the services only know more.
#[test]
fn menu_when_the_host_stops_should_close() {
    // Arrange
    let (mut shell, service) = shell_with_actions(actions()).expect("the file opens");
    shell.run(QUICK_ACTIONS, &[]);

    // Act
    shell.fixture.context.update(LanguageKnowledge::mark_changed);
    wait(&shell.fixture, 250);
    let after_knowledge = (is_menu_open(&shell.fixture), service.quick_action_calls().len());
    shell.fixture.context.update(LanguageHostStops::mark_stopped);
    shell.draw();

    // Assert
    assert_eq!(after_knowledge, (true, 1));
    assert!(shell.window.debug_bounds("menu-0").is_none());
    assert_eq!(shell.fixture.state().get("quickActions"), Some(&Value::Null));
}

/// Covers QUICKACT-009, QUICKACT-012 and QUICKACT-028: Enter applies the chosen row, also one of a submenu. The caret stays at its place in the code, nothing
/// is written, and one undo takes the change back.
#[test]
fn menu_when_a_row_is_chosen_should_apply_it_in_one_step() {
    for (keys, expected) in [("enter", 1), ("down right down enter", 4)] {
        // Arrange
        let (mut shell, service) = shell_with_actions(actions()).expect("the file opens");
        let path = active_file(&shell.fixture);
        let caret = shell.fixture.selection().1;
        shell.window.simulate_keystrokes("ctrl-.");
        shell.draw();

        // Act
        shell.window.simulate_keystrokes(keys);
        shell.draw();
        let calls = service.quick_action_changes_calls();
        service.answer_quick_action_changes_with(0, Ok(QuickActionChanges::Files(vec![change_at_start(&path, text_of_call(&service, 0))])));
        shell.draw();

        // Assert
        assert_eq!(calls.iter().map(|(_, list, chosen)| (list.get(), chosen.get())).collect::<Vec<_>>(), [(0, expected)], "keys: {keys}");
        assert!(!is_menu_open(&shell.fixture), "keys: {keys}");
        assert_eq!(open_document(&shell.fixture, "Cart.cs"), Some((format!("{ADDED}{SAMPLE}"), true)), "keys: {keys}, {}", status_bar(&shell.fixture));
        assert_eq!(shell.fixture.selection().1, caret + u64::try_from(ADDED.len()).unwrap_or_default(), "keys: {keys}");
        assert_eq!(fs::read_to_string(&path).ok().as_deref(), Some(SAMPLE), "keys: {keys}");
        shell.run("edit.undo", &[]);
        assert_eq!((shell.fixture.text().as_str(), shell.fixture.selection().1), (SAMPLE, caret), "keys: {keys}");
    }
}

/// Covers QUICKACT-003 and QUICKACT-012: what is offered in the changed code is asked for once the action was applied.
#[test]
fn apply_when_the_change_is_made_should_ask_what_the_new_code_offers() {
    // Arrange
    let (fixture, service) = editor_with_known_actions().expect("the file opens");
    choose_first(&fixture);

    // Act
    let change = change_at_start(&active_file(&fixture), text_of_call(&service, 0));
    service.answer_quick_action_changes_with(0, Ok(QuickActionChanges::Files(vec![change])));
    fixture.settle();
    wait(&fixture, 250);

    // Assert
    assert_eq!(service.quick_action_calls().last().map(|(snapshot, _)| snapshot.to_text()), Some(format!("{ADDED}{SAMPLE}")));
    assert_eq!(fixture.state().pointer("/quickActions/line"), Some(&json!(3)));
}

/// Covers QUICKACT-012 and QUICKACT-028: a file that is not open is opened behind the editor and changed unsaved, and one global undo takes all of it back.
#[test]
fn apply_when_a_closed_file_changes_too_should_open_it_unsaved() {
    // Arrange
    let (fixture, service) = editor_with_known_actions().expect("the file opens");
    let path = active_file(&fixture);
    let other = fixture.file("Shelf.cs", "").expect("the file can be written");
    choose_first(&fixture);

    // Act
    let files = vec![change_at_start(&path, text_of_call(&service, 0)), change_at_start(&other, ChangedText::Closed(HASH_OF_NOTHING.to_owned()))];
    service.answer_quick_action_changes_with(0, Ok(QuickActionChanges::Files(files)));
    fixture.settle();

    // Assert
    assert_eq!(open_document(&fixture, "Shelf.cs"), Some((ADDED.to_owned(), true)), "{}", status_bar(&fixture));
    assert_eq!(open_document(&fixture, "Cart.cs"), Some((format!("{ADDED}{SAMPLE}"), true)));
    assert_eq!((active_file(&fixture), fs::read_to_string(&other).ok()), (path, Some(String::new())));
    fixture.run("edit.undo-last-global-action", &[]);
    fixture.settle();
    assert_eq!(open_document(&fixture, "Shelf.cs"), Some((String::new(), false)));
    assert_eq!(fixture.text(), SAMPLE);
}

/// Covers QUICKACT-003: an action that only changes a file behind the active one can change what is offered in this one, so that is
/// asked for again.
#[test]
fn apply_when_only_another_file_changes_should_ask_about_this_one_again() {
    // Arrange
    let (fixture, service) = editor_with_known_actions().expect("the file opens");
    let other = fixture.file("Shelf.cs", "").expect("the file can be written");
    let asked_about_this = || service.quick_action_calls().iter().filter(|(snapshot, _)| snapshot.to_text() == SAMPLE).count();
    wait(&fixture, 2_000);
    choose_first(&fixture);
    let before = asked_about_this();

    // Act
    service.answer_quick_action_changes_with(0, Ok(QuickActionChanges::Files(vec![change_at_start(&other, ChangedText::Closed(HASH_OF_NOTHING.to_owned()))])));
    fixture.settle();
    wait(&fixture, 2_000);

    // Assert
    let after = asked_about_this();
    assert_eq!(open_document(&fixture, "Shelf.cs"), Some((ADDED.to_owned(), true)));
    assert!(before > 0 && after > before, "{before}, then {after}");
}

/// Covers QUICKACT-012 and QUICKACT-028: when the change does not go through, the status bar says why, and nothing is changed or left open.
#[test]
fn apply_when_the_change_does_not_go_through_should_say_why_and_change_nothing() {
    let another_hash = "0".repeat(64);
    let cases = [("another text", 1, "'Shelf0.cs' has changed"), ("too many", 101, "This would open 101 files. Choose a smaller scope.")];
    for (case, count, expected) in cases {
        // Arrange
        let (fixture, service) = editor_with_known_actions().expect("the file opens");
        let path = active_file(&fixture);
        choose_first(&fixture);
        let paths: Result<Vec<_>, _> = (0..count).map(|number| fixture.file(&format!("Shelf{number}.cs"), "")).collect();
        let others = paths.expect("the files can be written").into_iter().map(|other| change_at_start(&other, ChangedText::Closed(another_hash.clone())));
        let files = [change_at_start(&path, text_of_call(&service, 0))].into_iter().chain(others).collect();

        // Act
        service.answer_quick_action_changes_with(0, Ok(QuickActionChanges::Files(files)));
        fixture.settle();

        // Assert
        assert!(status_bar(&fixture).contains(expected), "case: {case}, status: {}", status_bar(&fixture));
        assert_eq!((fixture.text().as_str(), open_document(&fixture, "Shelf0.cs")), (SAMPLE, None), "case: {case}");
    }
}

/// Covers QUICKACT-027: an action that turned out not to be possible is disabled in its menu, says why, and is not asked for again. Another list has it anew.
#[test]
fn menu_when_an_action_was_not_possible_should_keep_it_disabled() {
    // Arrange
    let (mut shell, service) = shell_with_actions(actions()).expect("the file opens");
    choose_first(&shell.fixture);
    service.answer_quick_action_changes_with(0, Ok(QuickActionChanges::NotPossible(QuickActionObstacle::Project)));
    shell.draw();
    let told = shell.fixture.state().pointer("/quickActions/actions/0/notPossible").cloned();
    shell.window.simulate_keystrokes("ctrl-.");
    shell.draw();

    // Act
    let row = shell.window.debug_bounds("menu-0-row-0").unwrap_or_default().center();
    shell.window.simulate_click(row, Modifiers::none());
    shell.draw();
    let again = choose_first(&shell.fixture);
    let calls = service.quick_action_changes_calls().len();
    shell.window.simulate_keystrokes("escape");
    shell.draw();
    select(&shell.fixture, 4, 4);
    wait(&shell.fixture, 250);
    let anew = shell.fixture.state().pointer("/quickActions/actions/0/notPossible").cloned();

    // Assert
    assert_eq!(told.and_then(|reason| reason.as_str().map(|text| text.contains("change a project"))), Some(true));
    assert!(matches!(&again, CommandOutcome::Failed { message } if message.contains("change a project")), "{again:?}");
    assert_eq!((calls, anew), (1, None));
}
/// Runs [`APPLY`] for the action 1 and returns the service with the request for its changes.
fn choose_first(fixture: &EditorFixture) -> CommandOutcome {
    let list = fixture.state().pointer("/quickActions/list").and_then(Value::as_str).unwrap_or_default().to_owned();
    let outcome = fixture.run(APPLY, &[("list", &list), ("action", "1")]);
    fixture.settle();
    outcome
}

/// Returns the editor in which the actions at the caret are known.
fn editor_with_known_actions() -> Result<(EditorFixture, Arc<FakeLanguageService>), String> {
    let (fixture, service) = editor_with_actions(actions())?;
    select(&fixture, 3, 3);
    wait(&fixture, 250);
    Ok((fixture, service))
}

/// Covers QUICKACT-018 and QUICKACT-028: whatever the answer is, the status bar has the reason why nothing has changed.
#[test]
fn apply_when_there_are_no_changes_should_say_why() {
    let cases = [
        (Ok(QuickActionChanges::Nothing), "changes nothing"),
        (Ok(QuickActionChanges::NotPossible(QuickActionObstacle::Files)), "create, move or delete files"),
        (Ok(QuickActionChanges::NotPossible(QuickActionObstacle::Project)), "change a project"),
        (Ok(QuickActionChanges::NotPossible(QuickActionObstacle::Other)), "more than change code"),
        (Ok(QuickActionChanges::NotPossible(QuickActionObstacle::TooMany)), "too much at once"),
        (Err(LanguageServiceError::Failed { message: "out of ideas".to_owned() }), "out of ideas"),
    ];
    for (answer, expected) in cases {
        // Arrange
        let (fixture, service) = editor_with_known_actions().expect("the file opens");

        // Act
        choose_first(&fixture);
        service.answer_quick_action_changes_with(0, answer);
        fixture.settle();

        // Assert
        let status = status_bar(&fixture);
        assert!(status.contains("\"Fix it\"") && status.contains(expected), "{expected}: {status}");
    }
}

/// Covers QUICKACT-028: a list that the host has forgotten is asked for once more, and the same action is taken from it, or none.
#[test]
fn apply_when_the_list_has_expired_should_look_for_the_same_action_once() {
    let cases = [
        ("there again", vec![action(7, "Fix it", 0, QuickActionKind::Error)], true),
        ("another title", vec![action(1, "Fix that", 0, QuickActionKind::Error)], false),
        ("another kind", vec![action(1, "Fix it", 0, QuickActionKind::Warning)], false),
        ("twice", vec![action(7, "Fix it", 0, QuickActionKind::Error), action(8, "Fix it", 1, QuickActionKind::Error)], false),
        ("gone", Vec::new(), false),
    ];
    for (case, offered, is_found) in cases {
        // Arrange
        let (fixture, service) = editor_with_known_actions().expect("the file opens");
        choose_first(&fixture);
        service.offer_quick_actions(offered);

        // Act
        service.answer_quick_action_changes_with(0, Ok(QuickActionChanges::Expired));
        fixture.settle();
        let again: Vec<_> = service.quick_action_changes_calls().into_iter().skip(1).map(|(_, list, chosen)| (list, chosen)).collect();
        service.answer_quick_action_changes_with(1, Ok(QuickActionChanges::Expired));
        fixture.settle();

        // Assert
        let expected = is_found.then(|| (QuickActionListId::new(1), QuickActionId::new(7)));
        assert_eq!(again, expected.into_iter().collect::<Vec<_>>(), "case: {case}");
        assert_eq!(service.quick_action_calls().len(), 2, "case: {case}");
        assert_eq!(status_bar(&fixture), "This action does not fit the code any more.", "case: {case}");
    }
}

/// Covers QUICKACT-026: moving the caret and Escape cancel the request for the changes.
#[test]
fn apply_when_the_user_goes_on_should_cancel_the_request() {
    for by_escape in [true, false] {
        // Arrange
        let (fixture, service) = editor_with_known_actions().expect("the file opens");
        choose_first(&fixture);
        let before = service.is_quick_action_changes_cancelled(0);

        // Act
        if by_escape {
            fixture.run("edit.cancel-quick-actions", &[]);
        } else {
            select(&fixture, 15, 15);
        }

        // Assert
        assert!(!before && service.is_quick_action_changes_cancelled(0), "by Escape: {by_escape}");
    }
}

/// Covers QUICKACT-018: a wrong number, a row that only opens a submenu and a list from before are refused with the reason, and nothing is asked for.
#[test]
fn apply_when_the_action_cannot_be_chosen_should_be_refused() {
    let cases = [
        (("0", "9"), "does not have this action"),
        (("0", "2"), "only opens a submenu"),
        (("5", "1"), "does not fit the code any more"),
        (("x", "1"), "list must be a whole number"),
        (("0", "-1"), "action must be a whole number"),
    ];
    for ((list, number), expected) in cases {
        // Arrange
        let (fixture, service) = editor_with_known_actions().expect("the file opens");

        // Act
        let outcome = fixture.run(APPLY, &[("list", list), ("action", number)]);

        // Assert
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains(expected)), "{expected}: {outcome:?}");
        assert!(service.quick_action_changes_calls().is_empty(), "{expected}");
    }
}

/// Covers QUICKACT-018: automation reads every action with its submenu, and whether they are for the very place of the caret.
#[test]
fn state_when_actions_are_offered_should_list_them() {
    // Arrange
    let (fixture, service) = editor_with_known_actions().expect("the file opens");
    let row = |number: u32, title: &str| json!({ "action": number, "title": title, "group": 0, "kind": "refactoring", "diagnostic": null, "rows": [] });

    // Act
    let state = fixture.state().get("quickActions").cloned().unwrap_or_default();
    service.hold_quick_actions();
    select(&fixture, 5, 5);
    let after_moving = fixture.state().pointer("/quickActions/isCurrent").cloned();

    // Assert
    assert_eq!(
        state,
        json!({
            "line": 2, "glyph": "error", "isCurrent": true, "isMenuOpen": false, "list": "0",
            "actions": [
                { "action": 1, "title": "Fix it", "group": 0, "kind": "error", "diagnostic": "CS0246", "rows": [] },
                { "action": 2, "title": "Introduce constant", "group": 1, "kind": "refactoring", "diagnostic": null, "rows": [row(3, "For this place"), row(4, "For all places")] },
            ],
        })
    );
    assert_eq!(after_moving, Some(json!(false)));
}

/// An agent with its connection, which may use the folder of a fixture.
pub(crate) struct AgentInFolder {
    /// The agent.
    pub(crate) origin: CommandOrigin,
}

impl AgentInFolder {
    /// Lets an agent into the folder of `fixture`.
    pub(crate) fn new(fixture: &EditorFixture) -> Self {
        let connection = AgentConnectionId::new(1);
        let folder = active_file(fixture).with_file_name("");
        fixture.context.update(|app| AgentFolders::give(app, connection, vec![FolderPlace::new(&folder).follow()]));
        Self { origin: CommandOrigin::Agent(Some(connection)) }
    }

    /// Runs [`APPLY`] for the action 1 as this agent.
    fn choose_first(&self, fixture: &EditorFixture) -> CommandOutcome {
        self.run(fixture, APPLY)
    }

    /// Runs `command` for the action 1 as this agent.
    pub(crate) fn run(&self, fixture: &EditorFixture, command: &'static str) -> CommandOutcome {
        let arguments = CommandArguments::default().with("list", "0").with("action", "1");
        let run = |app: &mut App| CommandDispatcher::run(CommandId::new(command), &arguments, app);
        let outcome = fixture.context.update(|app| CommandDispatcher::run_for(app, self.origin, run));
        fixture.settle();
        outcome
    }
}

/// Covers QUICKACT-018: the operation of an agent goes on until the change is made, and the user's status bar stays as it was.
#[test]
fn apply_when_an_agent_runs_it_should_end_its_operation_with_the_change() {
    // Arrange
    let (fixture, service) = editor_with_known_actions().expect("the file opens");
    let agent = AgentInFolder::new(&fixture);
    let status = status_bar(&fixture);

    // Act
    let outcome = agent.choose_first(&fixture);
    let before = operation_of(&fixture, agent.origin, &outcome);
    let change = change_at_start(&active_file(&fixture), text_of_call(&service, 0));
    service.answer_quick_action_changes_with(0, Ok(QuickActionChanges::Files(vec![change])));
    fixture.settle();

    // Assert
    let after = operation_of(&fixture, agent.origin, &outcome);
    assert_eq!([&before, &after].map(|operation| operation.get("status")), [Some(&json!("running")), Some(&json!("finished"))], "{after}");
    assert_eq!((fixture.text(), status_bar(&fixture)), (format!("{ADDED}{SAMPLE}"), status));
}

/// Covers QUICKACT-018 and QUICKACT-030: a change of a file outside the agent's folders is refused as a whole when the answer comes, without its name.
#[test]
fn apply_when_a_file_is_outside_the_folders_of_the_agent_should_change_nothing() {
    // Arrange
    let (fixture, service) = editor_with_known_actions().expect("the file opens");
    let agent = AgentInFolder::new(&fixture);
    let elsewhere = tempfile::tempdir().expect("a folder can be made");
    let secret = elsewhere.path().join("Secret.cs");
    fs::write(&secret, "").expect("the file can be written");

    // Act
    let outcome = agent.choose_first(&fixture);
    let own = change_at_start(&active_file(&fixture), text_of_call(&service, 0));
    let other = change_at_start(&secret, ChangedText::Closed(HASH_OF_NOTHING.to_owned()));
    service.answer_quick_action_changes_with(0, Ok(QuickActionChanges::Files(vec![own, other])));
    fixture.settle();

    // Assert
    let operation = operation_of(&fixture, agent.origin, &outcome);
    assert_eq!(operation.get("status"), Some(&json!("failed")), "{operation}");
    assert!(!operation.to_string().contains("Secret") && !status_bar(&fixture).contains("Secret"), "{operation}");
    assert_eq!((fixture.text().as_str(), open_document(&fixture, "Secret.cs")), (SAMPLE, None));
}

/// Covers QUICKACT-018 and AGENTS.md rule 30: an agent reads as an operation why its action was not applied, also when the document closes before the answer.
#[test]
fn apply_when_nothing_is_changed_for_an_agent_should_end_its_operation_with_the_reason() {
    for (case, expected) in [("closed", "closed"), ("not possible", "change a project")] {
        // Arrange
        let (fixture, service) = editor_with_known_actions().expect("the file opens");
        let agent = AgentInFolder::new(&fixture);
        let status = status_bar(&fixture);
        let outcome = agent.choose_first(&fixture);

        // Act
        if case == "closed" {
            fixture.run("file.close", &[]);
        } else {
            service.answer_quick_action_changes_with(0, Ok(QuickActionChanges::NotPossible(QuickActionObstacle::Project)));
        }
        fixture.settle();

        // Assert
        let operation = operation_of(&fixture, agent.origin, &outcome);
        assert_eq!(operation.get("status"), Some(&json!("failed")), "case: {case}, {operation}");
        assert!(operation.get("message").and_then(Value::as_str).is_some_and(|message| message.contains(expected)), "case: {case}, {operation}");
        assert_eq!(status_bar(&fixture), status, "case: {case}");
    }
}

/// Returns what whoever has `origin` reads in the status bar.
fn status_bar_for(fixture: &EditorFixture, origin: CommandOrigin) -> String {
    fixture.context.update(|app| CommandDispatcher::run_for(app, origin, |origin_app| StatusMessage::text_for_reader(origin_app).to_string()))
}

/// Covers QUICKACT-030 with FILECMD-053: a person's action does not go through because of a file. The person reads its name in the status bar, and an agent
/// only when the file is in its folders, also behind a link that leads out of them.
#[test]
fn apply_when_a_file_stops_the_action_of_a_person_should_name_it_only_to_whom_may_use_it() {
    for (case, is_named) in [("inside", true), ("outside", false), ("behind a link", false)] {
        // Arrange
        let (fixture, service) = editor_with_known_actions().expect("the file opens");
        let agent = AgentInFolder::new(&fixture);
        let elsewhere = tempfile::tempdir().expect("a folder can be made");
        let own_folder = active_file(&fixture).with_file_name("");
        let folder = match case {
            "inside" => own_folder,
            "outside" => elsewhere.path().to_path_buf(),
            _ => {
                let link = own_folder.join("passage");
                link_folder(elsewhere.path(), &link).expect("the folder can be linked");
                link
            }
        };
        let other = folder.join("Shelf.cs");
        fs::write(&other, "").expect("the file can be written");
        choose_first(&fixture);

        // Act
        let change = change_at_start(&other, ChangedText::Closed("0".repeat(64)));
        service.answer_quick_action_changes_with(0, Ok(QuickActionChanges::Files(vec![change])));
        fixture.settle();

        // Assert
        let (told, of_agent) = (status_bar(&fixture), status_bar_for(&fixture, agent.origin));
        assert!(told.contains("'Shelf.cs' has changed"), "case: {case}, status: {told}");
        assert_eq!(of_agent == told, is_named, "case: {case}, the agent reads: {of_agent}");
        assert!(of_agent.contains("\"Fix it\" cannot be applied") && of_agent.contains("Shelf") == is_named, "case: {case}, the agent reads: {of_agent}");
    }
}

/// Covers QUICKACT-030: nobody knows which files the words of the language service name, so an agent reads none of them, and a person all.
#[test]
fn apply_when_the_language_service_fails_for_a_person_should_not_repeat_its_words_to_an_agent() {
    let failures = [
        LanguageServiceError::Failed { message: "'Secret.cs' is broken".to_owned() },
        LanguageServiceError::Unavailable { reason: "'Secret.cs' is broken".to_owned() },
    ];
    for failure in failures {
        // Arrange
        let (fixture, service) = editor_with_known_actions().expect("the file opens");
        let agent = AgentInFolder::new(&fixture);
        choose_first(&fixture);

        // Act
        service.answer_quick_action_changes_with(0, Err(failure.clone()));
        fixture.settle();

        // Assert
        let (told, of_agent) = (status_bar(&fixture), status_bar_for(&fixture, agent.origin));
        assert!(told.contains("Secret.cs"), "{failure:?}, status: {told}");
        assert!(of_agent.contains("\"Fix it\" cannot be applied") && !of_agent.contains("Secret"), "{failure:?}, the agent reads: {of_agent}");
    }
}

/// Covers QUICKACT-030: an answer that is wrong as a whole can name any file, so an agent reads only that it is wrong.
#[test]
fn apply_when_the_answer_for_a_person_is_wrong_should_name_no_file_to_an_agent() {
    // Arrange
    let (fixture, service) = editor_with_known_actions().expect("the file opens");
    let agent = AgentInFolder::new(&fixture);
    let elsewhere = tempfile::tempdir().expect("a folder can be made");
    let secret = change_at_start(&elsewhere.path().join("Secret.cs"), ChangedText::Closed(HASH_OF_NOTHING.to_owned()));
    choose_first(&fixture);

    // Act
    service.answer_quick_action_changes_with(0, Ok(QuickActionChanges::Files(vec![secret.clone(), secret])));
    fixture.settle();

    // Assert
    let (told, of_agent) = (status_bar(&fixture), status_bar_for(&fixture, agent.origin));
    assert!(told.contains("Secret.cs"), "status: {told}");
    assert!(of_agent.contains("\"Fix it\" cannot be applied") && !of_agent.contains("Secret"), "the agent reads: {of_agent}");
}

/// Covers QUICKACT-006 and QUICKACT-030: the same holds when the menu does not open because the language service fails, whoever asked for it.
#[test]
fn quick_actions_when_the_language_service_fails_should_not_repeat_its_words_to_an_agent() {
    for is_by_the_agent in [false, true] {
        // Arrange
        let (fixture, service) = editor_with_actions(actions()).expect("the file opens");
        let agent = AgentInFolder::new(&fixture);
        service.hold_quick_actions();
        let origin = if is_by_the_agent { agent.origin } else { CommandOrigin::User };
        let open = |app: &mut App| CommandDispatcher::run(CommandId::new(QUICK_ACTIONS), &CommandArguments::default(), app);
        let outcome = fixture.context.update(|app| CommandDispatcher::run_for(app, origin, open));
        fixture.settle();

        // Act
        service.answer_quick_actions_with(0, Err(LanguageServiceError::Failed { message: "'Secret.cs' is broken".to_owned() }));
        fixture.settle();

        // Assert
        let of_agent = if is_by_the_agent { operation_of(&fixture, agent.origin, &outcome).to_string() } else { status_bar_for(&fixture, agent.origin) };
        assert_eq!(status_bar(&fixture).contains("Secret.cs"), !is_by_the_agent, "by the agent: {is_by_the_agent}");
        assert!(of_agent.contains("No quick actions") && !of_agent.contains("Secret"), "by the agent: {is_by_the_agent}, it reads: {of_agent}");
    }
}

/// Covers QUICKACT-030 with FILECMD-053: an agent reads the name of a file in its folders that stopped its action, and no longer once the folder is closed to
/// it.
#[test]
fn apply_when_a_file_stops_the_action_of_an_agent_should_judge_its_name_when_it_reads() {
    // Arrange
    let (fixture, service) = editor_with_known_actions().expect("the file opens");
    let agent = AgentInFolder::new(&fixture);
    let other = fixture.file("Shelf.cs", "").expect("the file can be written");
    let folder = other.with_file_name("");
    let outcome = agent.choose_first(&fixture);

    // Act
    service.answer_quick_action_changes_with(0, Ok(QuickActionChanges::Files(vec![change_at_start(&other, ChangedText::Closed("0".repeat(64)))])));
    fixture.settle();

    // Assert
    let before = operation_of(&fixture, agent.origin, &outcome).to_string();
    fixture.context.update(|app| ClosedFolders::close(app, ClosedFolder::new(folder, "This folder is closed.")));
    let after = operation_of(&fixture, agent.origin, &outcome).to_string();
    assert!(before.contains("'Shelf.cs' has changed"), "{before}");
    assert!(after.contains("failed") && after.contains("cannot be applied") && !after.contains("Shelf"), "{after}");
}

/// Covers QUICKACT-006: a menu that was asked for while the keyboard was elsewhere, as in a tool window, opens with a late answer when the keyboard is still
/// there. So does one that was asked for by a click on the glyph, which brings the keyboard into the text.
#[test]
fn quick_actions_when_asked_for_from_elsewhere_should_open_the_late_menu() {
    let by_command = |shell: &mut SurfaceShell| shell.run(QUICK_ACTIONS, &[]);
    let by_glyph = |shell: &mut SurfaceShell| {
        let glyph = shell.window.debug_bounds(GLYPH).unwrap_or_default().center();
        shell.window.simulate_click(glyph, Modifiers::none());
        shell.draw();
    };
    let cases: [(&str, OpenMenu<'_>); 2] = [("the command", &by_command), ("the glyph", &by_glyph)];
    for (case, open) in cases {
        // Arrange
        let (mut shell, service) = shell_with_actions(actions()).expect("the file opens");
        let elsewhere = shell.put_box();
        shell.window.update(|window, app| window.focus(&elsewhere, app));
        shell.draw();
        service.hold_quick_actions();
        shell.fixture.context.update(LanguageKnowledge::mark_changed);

        // Act
        open(&mut shell);
        let was_open = is_menu_open(&shell.fixture);
        service.answer_quick_actions(service.quick_action_calls().len() - 1);
        shell.draw();

        // Assert
        assert!(!was_open, "case: {case}, the answer is awaited");
        assert!(is_menu_open(&shell.fixture) && shell.window.debug_bounds("menu-0").is_some(), "case: {case}");
    }
}

/// Covers QUICKACT-006 and QUICKACT-018: when the keyboard has gone elsewhere, no menu is open for automation either, the operation of an agent does not end as
/// if one were, and what is offered is kept, so that the menu opens at once the next time.
#[test]
fn quick_actions_when_the_keyboard_has_gone_elsewhere_should_say_so_to_an_agent() {
    // Arrange
    let (mut shell, service) = shell_with_actions(actions()).expect("the file opens");
    let agent = AgentInFolder::new(&shell.fixture);
    let elsewhere = shell.put_box();
    service.hold_quick_actions();
    select(&shell.fixture, 4, 4);
    let open = |app: &mut App| CommandDispatcher::run(CommandId::new(QUICK_ACTIONS), &CommandArguments::default(), app);
    let outcome = shell.fixture.context.update(|app| CommandDispatcher::run_for(app, agent.origin, open));
    shell.draw();
    shell.window.update(|window, app| window.focus(&elsewhere, app));
    shell.draw();

    // Act
    service.answer_quick_actions(service.quick_action_calls().len() - 1);
    shell.draw();

    // Assert
    let operation = operation_of(&shell.fixture, agent.origin, &outcome);
    assert_eq!((operation.get("status"), is_menu_open(&shell.fixture)), (Some(&json!("failed")), false), "{operation}");
    shell.run(QUICK_ACTIONS, &[]);
    assert!(is_menu_open(&shell.fixture), "the actions are known");
}

/// Covers QUICKACT-026: after Escape the actions are not asked for again by themselves, and the command asks for them.
#[test]
fn quick_actions_when_cancelled_should_be_asked_for_only_by_the_next_command() {
    // Arrange
    let (mut shell, service) = shell_with_actions(actions()).expect("the file opens");
    service.hold_quick_actions();
    select(&shell.fixture, 4, 4);
    shell.run(QUICK_ACTIONS, &[]);
    let call_count = service.quick_action_calls().len();

    // Act
    shell.window.simulate_keystrokes("escape");
    shell.draw();
    wait(&shell.fixture, 1_000);
    let after_waiting = service.quick_action_calls().len();
    shell.run(QUICK_ACTIONS, &[]);
    let after_asking = service.quick_action_calls().len();
    service.answer_quick_actions(after_asking - 1);
    shell.draw();

    // Assert
    assert_eq!((after_waiting, after_asking), (call_count, call_count + 1));
    assert!(is_menu_open(&shell.fixture));
}

/// The text of the file in a comparison.
const COMPARED: &str = "\nclass New\n{\n}\n";

/// A comparison with the keyboard, of a file without a tab for which actions are offered.
struct ComparedActions {
    /// The editor.
    fixture: EditorFixture,
    /// The language service.
    service: Arc<FakeLanguageService>,
    /// The window.
    window: VisualTestContext,
    /// The file.
    file: PathBuf,
    /// The comparison.
    comparison: Entity<ComparisonDocument>,
}

impl ComparedActions {
    /// Opens the comparison of [`COMPARED`] with an earlier text.
    fn new() -> Result<Self, String> {
        let mut fixture = EditorFixture::new()?;
        let service = Arc::new(FakeLanguageService::default());
        service.offer_quick_actions(actions());
        fixture.classify_csharp_semantically_with(&service);
        let (file, comparison) = compare(&fixture, "\nclass Old\n{\n}\n", COMPARED)?;
        let window = open_main_window(&mut fixture, &comparison)?;
        fixture.wait_for_structure();
        wait(&fixture, 250);
        Ok(Self { fixture, service, window, file, comparison })
    }

    /// Opens the menu, chooses its first action, and answers with `changes`.
    fn choose_first(&mut self, changes: Vec<ChangedFile>) {
        for key in ["ctrl-.", "enter"] {
            self.window.simulate_keystrokes(key);
            self.window.run_until_parked();
        }
        self.answer(changes);
    }

    /// Answers the request for the changes of the action with `changes`.
    fn answer(&self, changes: Vec<ChangedFile>) {
        self.service.answer_quick_action_changes_with(0, Ok(QuickActionChanges::Files(changes)));
        self.fixture.settle();
    }

    /// Returns which text of the file the language service was told of.
    fn version(&self) -> ChangedText {
        let version = self.fixture.context.read(|app| self.comparison.read(app).document().read(app).model().map(EditorModel::version));
        ChangedText::Open(version.unwrap_or_default())
    }

    /// Returns whether the file has a tab of its own.
    fn has_tab(&self) -> bool {
        self.fixture.context.read(|app| self.fixture.documents.read(app).has_tab(&self.file))
    }

    /// Returns the text of the file's document and whether it has unsaved changes, or `None` when it is not open other than in the comparison.
    fn in_tab(&self) -> Option<(String, bool)> {
        self.fixture.context.read(|app| {
            let entry = self.fixture.documents.read(app).find(&self.file)?;
            Some((entry.text_snapshot(app)?.to_text(), entry.is_dirty(app)))
        })
    }

    /// Returns the text at the right.
    fn text(&self) -> String {
        side(&self.fixture, &self.comparison, ComparedSide::Right).map_or_default(|(text, ..)| text)
    }

    /// Returns whether the comparison is the active tab and has the keyboard.
    fn is_in_front(&mut self) -> bool {
        let id = self.comparison.entity_id();
        let is_active = self.fixture.context.read(|app| self.fixture.documents.read(app).active().is_some_and(|entry| entry.view().entity_id() == id));
        is_active && self.window.update(|window, app| self.comparison.focus_handle(app).contains_focused(window, app))
    }
}

/// Covers QUICKACT-012 with COMPARE-049: an action in a comparison changes the document and gives it no tab, and the comparison keeps the keyboard. Undo there
/// takes the action back.
#[test]
fn apply_when_a_comparison_has_the_keyboard_should_change_the_document_without_a_tab() {
    // Arrange
    let mut shell = ComparedActions::new().expect("the comparison opens");
    let change = change_at_start(&shell.file, shell.version());

    // Act
    shell.choose_first(vec![change]);
    let (in_tab, text, is_in_front) = (shell.in_tab(), shell.text(), shell.is_in_front());
    let has_tab = shell.has_tab();
    shell.window.simulate_keystrokes("ctrl-z");
    shell.window.run_until_parked();

    // Assert
    let changed = format!("{ADDED}{COMPARED}");
    assert!(!has_tab && is_in_front, "has a tab: {has_tab}, is in front: {is_in_front}");
    assert_eq!((in_tab, text), (Some((changed.clone(), true)), changed), "{}", status_bar(&shell.fixture));
    assert_eq!((shell.text().as_str(), shell.in_tab()), (COMPARED, Some((COMPARED.to_owned(), false))));
    assert!(shell.is_in_front());
}

/// Covers QUICKACT-028 with COMPARE-049: an action in a comparison that does not go through leaves the document without a tab, and the comparison goes on.
#[test]
fn apply_when_a_change_in_a_comparison_does_not_fit_should_leave_no_tab() {
    // Arrange
    let mut shell = ComparedActions::new().expect("the comparison opens");
    let edits = vec![ChangedPlace { range: Utf16Place::new(900)..Utf16Place::new(901), text: String::new() }];
    let change = ChangedFile { edits, ..change_at_start(&shell.file, shell.version()) };

    // Act
    shell.choose_first(vec![change]);

    // Assert
    assert!(status_bar(&shell.fixture).contains("cannot be applied"), "{}", status_bar(&shell.fixture));
    assert_eq!((shell.text().as_str(), shell.in_tab()), (COMPARED, None));
    assert!(shell.is_in_front());
    shell.fixture.type_text("ab");
    assert_ne!(shell.text(), COMPARED, "the text can still be edited");
}

/// Covers QUICKACT-012 with COMPARE-049: an action in another file changes a document that only a comparison behind it has open. The file in front stays there,
/// and one Undo takes back both.
#[test]
fn apply_when_another_file_is_only_compared_should_change_it_and_stay_in_front() {
    // Arrange
    let shell = ComparedActions::new().expect("the comparison opens");
    let cart = shell.fixture.open("Cart.cs", SAMPLE).expect("the file opens");
    select(&shell.fixture, 3, 3);
    wait(&shell.fixture, 250);
    let list = shell.fixture.state().pointer("/quickActions/list").and_then(Value::as_str).unwrap_or_default().to_owned();
    let compared = change_at_start(&shell.file, shell.version());

    // Act
    shell.fixture.run(APPLY, &[("list", &list), ("action", "1")]);
    shell.answer(vec![change_at_start(&cart, text_of_call(&shell.service, 0)), compared]);
    let (in_front, text, in_tab) = (active_file(&shell.fixture), shell.fixture.text(), shell.in_tab());
    shell.fixture.run("edit.undo", &[]);
    shell.fixture.settle();

    // Assert
    assert_eq!((in_front, text), (cart, format!("{ADDED}{SAMPLE}")), "{}", status_bar(&shell.fixture));
    assert_eq!(in_tab, Some((format!("{ADDED}{COMPARED}"), true)));
    assert!(!shell.has_tab());
    assert_eq!((shell.fixture.text().as_str(), shell.text().as_str()), (SAMPLE, COMPARED));
}
