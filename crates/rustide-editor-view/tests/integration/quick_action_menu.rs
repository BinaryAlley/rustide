//! Integration tests for the menu of the quick actions, for choosing one, and for what automation reads of them (specs/editor/quick-actions.md).

use std::{path::PathBuf, sync::Arc};

use gpui::{Modifiers, point, px};
use rustide_commands::{AgentConnectionId, CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_language::{
    ChangedFile, ChangedPlace, ChangedText, LanguageServiceError, QuickAction, QuickActionChanges, QuickActionId, QuickActionKind, QuickActionList,
    QuickActionListId, QuickActionObstacle, Utf16Place, fixtures::FakeLanguageService,
};
use rustide_text::TextVersion;
use rustide_user_interface::{AgentFolders, CommandDispatcher, FolderPlace, LanguageHostStops, LanguageKnowledge, StatusMessage};
use serde_json::{Value, json};

use crate::{
    agent_operations::operation_of,
    editor_context_menu::right_click,
    editor_fixture::EditorFixture,
    quick_actions::{GLYPH, SAMPLE, action, editor_with_actions, select, shell_with_actions, wait},
    text_surface_shell::{SurfaceShell, place_of},
};

/// The command that opens the menu.
const QUICK_ACTIONS: &str = "edit.quick-actions";

/// The command that applies an action.
const APPLY: &str = "edit.apply-quick-action";

/// What opens the menu in a window.
type OpenMenu<'opener> = &'opener dyn Fn(&mut SurfaceShell);

/// Returns a fix, and a refactoring of another group with a submenu.
fn actions() -> Vec<QuickAction> {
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
fn status_bar(fixture: &EditorFixture) -> String {
    fixture.context.read(|app| StatusMessage::text(app).to_string())
}

/// Returns a change of one file.
fn one_file() -> QuickActionChanges {
    let edits = vec![ChangedPlace { range: Utf16Place::new(1)..Utf16Place::new(2), text: "k".to_owned() }];
    QuickActionChanges::Files(vec![ChangedFile { path: PathBuf::from("Cart.cs"), text: ChangedText::Open(TextVersion::new(1)), edits }])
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

/// Covers QUICKACT-018 and QUICKACT-009: Enter asks for the changes of the chosen row, also one of a submenu, and until they can be applied the status bar says
/// so and the text stays as it is.
#[test]
fn menu_when_a_row_is_chosen_should_say_that_it_cannot_be_applied_yet() {
    for (keys, expected, title) in [("enter", 1, "Fix it"), ("down right down enter", 4, "For all places")] {
        // Arrange
        let (mut shell, service) = shell_with_actions(actions()).expect("the file opens");
        shell.window.simulate_keystrokes("ctrl-.");
        shell.draw();

        // Act
        shell.window.simulate_keystrokes(keys);
        shell.draw();
        let calls = service.quick_action_changes_calls();
        service.answer_quick_action_changes_with(0, Ok(one_file()));
        shell.draw();

        // Assert
        assert_eq!(calls.iter().map(|(_, list, chosen)| (list.get(), chosen.get())).collect::<Vec<_>>(), [(0, expected)], "keys: {keys}");
        assert!(!is_menu_open(&shell.fixture), "keys: {keys}");
        assert_eq!(status_bar(&shell.fixture), format!("\"{title}\" would change 1 file. Rustide cannot apply quick actions yet, so nothing was changed."));
        assert_eq!(shell.fixture.text(), SAMPLE, "keys: {keys}");
    }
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

/// Covers QUICKACT-018 and AGENTS.md rule 30: an agent reads as an operation that its action was not applied, and the user's status bar stays as it was.
#[test]
fn apply_when_an_agent_runs_it_should_end_its_operation_with_the_reason() {
    // Arrange
    let connection = AgentConnectionId::new(1);
    let agent = CommandOrigin::Agent(Some(connection));
    let (fixture, service) = editor_with_known_actions().expect("the file opens");
    let folder = fixture.file("Seed.cs", "").expect("the file can be written").with_file_name("");
    fixture.context.update(|app| AgentFolders::give(app, connection, vec![FolderPlace::new(&folder).follow()]));
    let arguments = CommandArguments::default().with("list", "0").with("action", "1");
    let status = status_bar(&fixture);

    // Act
    let outcome = fixture
        .context
        .update(|app| CommandDispatcher::run_for(app, agent, |origin_app| CommandDispatcher::run(CommandId::new(APPLY), &arguments, origin_app)));
    fixture.settle();
    service.answer_quick_action_changes_with(0, Ok(one_file()));
    fixture.settle();

    // Assert
    let operation = operation_of(&fixture, agent, &outcome);
    assert_eq!(operation.get("status"), Some(&json!("failed")), "{outcome:?}");
    assert!(operation.get("message").and_then(Value::as_str).is_some_and(|message| message.contains("cannot apply quick actions yet")), "{operation}");
    assert_eq!(status_bar(&fixture), status);
}
