//! Integration tests for the preview beside the menu of the quick actions (specs/editor/quick-actions.md).

use std::{fs, io, sync::Arc};

use gpui::{Bounds, Modifiers, Pixels, point, px};
use parking_lot::Mutex;
use rustide_commands::{CommandOrigin, CommandOutcome};
use rustide_language::{
    ChangedText, Diagnostic, DiagnosticSeverity, DocumentDiagnostics, QuickActionChanges, QuickActionKind, QuickActionObstacle, fixtures::FakeLanguageService,
};
use rustide_user_interface::{CommandDispatcher, StateRegistry, WebPageOpener, WebPages};
use serde_json::{Value, json};

use crate::{
    previewed_changes::is_dialog_open,
    quick_action_menu::{ADDED, AgentInFolder, HASH_OF_NOTHING, actions, active_file, change_at_start, open_document, status_bar, text_of_call},
    quick_actions::{SAMPLE, action, shell_with_actions, wait},
    text_surface_shell::{SurfaceShell, offsets},
};

/// What finds the box in a window.
const PREVIEW: &str = "quick-action-preview";

/// The command that selects a row.
const SELECT: &str = "edit.select-quick-action";

/// What finds its heading.
const HEADING: &str = "quick-action-preview-heading";

/// The address of the help in these tests.
const HELP: &str = "https://example.com/help";

/// An opener that only writes down what it is told to open.
#[derive(Debug, Default)]
pub(crate) struct RecordedPages(pub(crate) Mutex<Vec<String>>);

impl WebPageOpener for RecordedPages {
    fn open(&self, address: &str) -> io::Result<()> {
        self.0.lock().push(address.to_owned());
        Ok(())
    }
}

/// What Enter does after some keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Chosen {
    /// It opens the help of the id.
    Help,
    /// It applies the row.
    Row,
    /// It opens the dialog Preview Changes.
    Dialog,
}

/// Presses `keys` and lets the row that is selected then rest long enough.
pub(crate) fn press_and_rest(shell: &mut SurfaceShell, keys: &str) {
    shell.window.simulate_keystrokes(keys);
    shell.draw();
    wait(&shell.fixture, 200);
    shell.draw();
}

/// Answers the call for changes numbered `call` with [`ADDED`] at the start of the active file.
fn answer_with_change(shell: &mut SurfaceShell, service: &FakeLanguageService, call: usize) {
    let change = change_at_start(&active_file(&shell.fixture), text_of_call(service, call));
    service.answer_quick_action_changes_with(call, Ok(QuickActionChanges::Files(vec![change])));
    shell.draw();
}

/// Returns the preview as automation reads it.
fn preview(shell: &SurfaceShell) -> Option<Value> {
    shell.fixture.state().pointer("/quickActions/preview").cloned()
}

/// Returns the bounds of what is called `name`, when it is drawn.
fn bounds(shell: &mut SurfaceShell, name: &'static str) -> Option<Bounds<Pixels>> {
    shell.window.debug_bounds(name)
}

/// Covers QUICKACT-010 and QUICKACT-018: the changes are asked for once a row has been selected for 200 ms, and show beside the menu, below what is wrong.
#[test]
fn menu_when_a_row_rests_should_show_its_preview() {
    // Arrange
    let (mut shell, service) = shell_with_actions(actions()).expect("the file opens");
    let path = active_file(&shell.fixture);

    // Act
    shell.window.simulate_keystrokes("ctrl-.");
    shell.draw();
    wait(&shell.fixture, 199);
    let too_early = service.quick_action_changes_calls().len();
    wait(&shell.fixture, 1);
    shell.draw();
    let asked = service.quick_action_changes_calls().len();
    let while_asked = (preview(&shell), bounds(&mut shell, PREVIEW).is_some());
    answer_with_change(&mut shell, &service, 0);

    // Assert
    assert_eq!((too_early, asked, while_asked), (0, 1, (None, false)));
    let lines = [("added", "// New."), ("same", ""), ("gap", "")]
        .map(|(change, text)| if change == "gap" { json!({ "change": change }) } else { json!({ "change": change, "text": text }) });
    let expected = json!({ "action": 1, "files": [{ "path": path.to_string_lossy(), "lines": lines }], "omittedLineCount": 0 });
    assert_eq!(preview(&shell), Some(expected));
    let (menu, shown) = (bounds(&mut shell, "menu-0").unwrap_or_default(), bounds(&mut shell, PREVIEW).unwrap_or_default());
    assert!((shown.left() - menu.right()).abs() <= px(1.0) && shown.size.width >= px(410.0), "{shown:?} beside {menu:?}");
    let heading = bounds(&mut shell, HEADING).expect("an error has a heading");
    let ground = bounds(&mut shell, "quick-action-preview-ground").unwrap_or_default();
    assert!(heading.bottom() <= ground.top() && ground.bottom() <= shown.bottom(), "{heading:?}, {ground:?} in {shown:?}");
}

/// Covers QUICKACT-010: a refactoring has no heading, also in a submenu, beside which its preview is. A row that opens a submenu has no preview.
#[test]
fn menu_when_a_row_of_a_submenu_rests_should_show_its_preview_without_a_heading() {
    // Arrange
    let (mut shell, service) = shell_with_actions(actions()).expect("the file opens");
    shell.window.simulate_keystrokes("ctrl-.");
    shell.draw();

    // Act
    press_and_rest(&mut shell, "down");
    let of_submenu_row = service.quick_action_changes_calls().len();
    press_and_rest(&mut shell, "right");
    answer_with_change(&mut shell, &service, 0);

    // Assert
    assert_eq!(of_submenu_row, 0);
    assert_eq!(preview(&shell).and_then(|shown| shown.get("action").cloned()), Some(json!(3)));
    let (submenu, shown) = (bounds(&mut shell, "menu-1").unwrap_or_default(), bounds(&mut shell, PREVIEW).unwrap_or_default());
    assert!((shown.left() - submenu.right()).abs() <= px(1.0), "{shown:?} beside {submenu:?}");
    assert!(bounds(&mut shell, HEADING).is_none());
}

/// Covers QUICKACT-010 and QUICKACT-026: with another row the old preview goes at once, and a request that is under way is cancelled, as when the menu closes.
#[test]
fn menu_when_another_row_is_selected_should_give_the_preview_up() {
    for (keys, is_answered) in [("down", true), ("down", false), ("escape", false), ("x", false)] {
        // Arrange
        let (mut shell, service) = shell_with_actions(actions()).expect("the file opens");
        press_and_rest(&mut shell, "ctrl-.");
        if is_answered {
            answer_with_change(&mut shell, &service, 0);
        }
        let was_shown = preview(&shell).is_some();

        // Act
        shell.window.simulate_keystrokes(keys);
        shell.draw();

        // Assert
        assert_eq!(was_shown, is_answered, "keys: {keys}");
        assert_eq!((preview(&shell), bounds(&mut shell, PREVIEW)), (None, None), "keys: {keys}");
        assert_eq!(service.is_quick_action_changes_cancelled(0), !is_answered, "keys: {keys}");
    }
}

/// Covers QUICKACT-026: choosing the row makes the changes that its preview got, and asks for them when they are not there yet.
#[test]
fn menu_when_the_row_with_the_preview_is_chosen_should_use_its_changes() {
    for is_answered in [true, false] {
        // Arrange
        let (mut shell, service) = shell_with_actions(actions()).expect("the file opens");
        press_and_rest(&mut shell, "ctrl-.");
        if is_answered {
            answer_with_change(&mut shell, &service, 0);
        }

        // Act
        shell.window.simulate_keystrokes("enter");
        shell.draw();
        let calls = service.quick_action_changes_calls().len();
        if !is_answered {
            answer_with_change(&mut shell, &service, 1);
        }

        // Assert
        assert_eq!(calls, if is_answered { 1 } else { 2 }, "answered: {is_answered}");
        assert_eq!(shell.fixture.text(), format!("{ADDED}{SAMPLE}"), "answered: {is_answered}, {}", status_bar(&shell.fixture));
        assert_eq!(preview(&shell), None, "answered: {is_answered}");
    }
}

/// Covers QUICKACT-010 and QUICKACT-027: a row that turns out to change nothing or not to be possible has no preview and is disabled while the menu is open.
#[test]
fn menu_when_the_action_of_the_row_is_not_possible_should_disable_it() {
    let cases = [(QuickActionChanges::Nothing, "changes nothing"), (QuickActionChanges::NotPossible(QuickActionObstacle::Project), "change a project")];
    for (answer, expected) in cases {
        // Arrange
        let (mut shell, service) = shell_with_actions(actions()).expect("the file opens");
        press_and_rest(&mut shell, "ctrl-.");

        // Act
        service.answer_quick_action_changes_with(0, Ok(answer));
        shell.draw();
        shell.window.simulate_keystrokes("enter");
        shell.draw();
        wait(&shell.fixture, 1_000);

        // Assert
        let state = shell.fixture.state();
        let message = state.pointer("/quickActions/actions/0/notPossible").and_then(Value::as_str).unwrap_or_default();
        assert!(message.contains(expected), "{expected}: {message}");
        assert_eq!(state.pointer("/quickActions/isMenuOpen"), Some(&json!(true)), "{expected}: Enter does nothing");
        assert_eq!((preview(&shell), service.quick_action_changes_calls().len()), (None, 1), "{expected}");
    }
}

/// Selects the row of the action `action` of the list `list` with [`SELECT`], and lets it rest long enough.
fn select_and_rest(shell: &mut SurfaceShell, list: &str, action: &str) -> CommandOutcome {
    let outcome = shell.fixture.run(SELECT, &[("list", list), ("action", action)]);
    press_and_rest(shell, "");
    outcome
}

/// Covers QUICKACT-018: the command selects any row of the open menu, also one of a submenu, which opens for that and closes again, and shows its preview.
#[test]
fn select_quick_action_when_the_menu_is_open_should_select_the_row_and_show_its_preview() {
    // Arrange
    let (mut shell, service) = shell_with_actions(actions()).expect("the file opens");
    press_and_rest(&mut shell, "ctrl-.");
    answer_with_change(&mut shell, &service, 0);

    for (action, has_submenu, has_preview) in [("4", true, true), ("3", true, true), ("2", false, false), ("1", false, true)] {
        // Act
        let calls = service.quick_action_changes_calls().len();
        let outcome = select_and_rest(&mut shell, "0", action);
        let before_the_answer = preview(&shell);
        let asked =
            service.quick_action_changes_calls().get(calls..).unwrap_or_default().iter().map(|(.., chosen)| chosen.get().to_string()).collect::<Vec<_>>();
        if has_preview {
            answer_with_change(&mut shell, &service, calls);
        }

        // Assert
        assert_eq!((outcome, before_the_answer), (CommandOutcome::Completed, None), "action: {action}");
        assert_eq!(asked, if has_preview { vec![action.to_owned()] } else { Vec::new() }, "action: {action}");
        let shown = preview(&shell).and_then(|shown| shown.get("action").map(ToString::to_string));
        assert_eq!(shown, has_preview.then(|| action.to_owned()), "action: {action}");
        assert_eq!(bounds(&mut shell, "menu-1").is_some(), has_submenu, "action: {action}");
        assert_eq!(shell.fixture.text(), SAMPLE, "action: {action}");
    }
}

/// Covers QUICKACT-018 and QUICKACT-009: the keys go on from the row that the command has selected.
#[test]
fn select_quick_action_when_a_key_follows_should_be_where_the_key_goes_on() {
    // Arrange
    let (mut shell, service) = shell_with_actions(actions()).expect("the file opens");
    press_and_rest(&mut shell, "ctrl-.");
    let selected = select_and_rest(&mut shell, "0", "4");

    // Act
    shell.window.simulate_keystrokes("enter");
    shell.draw();

    // Assert
    assert_eq!(selected, CommandOutcome::Completed);
    assert_eq!(service.quick_action_changes_calls().last().map(|(.., chosen)| chosen.get()), Some(4));
    assert_eq!(shell.fixture.state().pointer("/quickActions/isMenuOpen"), Some(&json!(false)));
}

/// Covers QUICKACT-018 and QUICKACT-027: without the open menu, for an older list, and for an action that is not there or not possible, a sentence says why
/// nothing is selected.
#[test]
fn select_quick_action_when_there_is_no_such_row_should_say_why() {
    let cases = [
        ("a closed menu", false, ("0", "1"), "not open"),
        ("another list", true, ("5", "1"), "does not fit the code any more"),
        ("no such action", true, ("0", "9"), "does not have this action"),
        ("no number", true, ("0", "x"), "action must be a whole number"),
        ("an action that is not possible", true, ("0", "1"), "changes nothing"),
    ];
    for (case, is_open, (list, action), expected) in cases {
        // Arrange
        let (mut shell, service) = shell_with_actions(actions()).expect("the file opens");
        if is_open {
            press_and_rest(&mut shell, "ctrl-.");
            service.answer_quick_action_changes_with(0, Ok(QuickActionChanges::Nothing));
            shell.draw();
        }
        let calls = service.quick_action_changes_calls().len();

        // Act
        let outcome = select_and_rest(&mut shell, list, action);

        // Assert
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains(expected)), "case: {case}, {outcome:?}");
        assert_eq!(service.quick_action_changes_calls().len(), calls, "case: {case}");
    }
}

/// Returns the shell with the preview of the first action, whose diagnostic has the help address `help`, and the pages that are opened.
fn shell_with_help(help: Option<&str>) -> Option<(SurfaceShell, Arc<FakeLanguageService>, Arc<RecordedPages>)> {
    let (mut shell, service) = shell_with_actions(actions()).ok()?;
    let pages = Arc::new(RecordedPages::default());
    let used = Arc::<RecordedPages>::clone(&pages);
    shell.fixture.context.update(|app| WebPages::use_opener(app, used));
    let wrong = Diagnostic {
        range: offsets(1..6),
        severity: DiagnosticSeverity::Error,
        id: "CS0246".into(),
        message: "Something is wrong.".into(),
        help_address: help.map(Into::into),
    };
    service.report_diagnostics(DocumentDiagnostics { diagnostics: vec![wrong], ..DocumentDiagnostics::default() });
    shell.fixture.context.update(rustide_user_interface::LanguageKnowledge::mark_changed);
    wait(&shell.fixture, 2_000);
    shell.draw();
    press_and_rest(&mut shell, "ctrl-.");
    answer_with_change(&mut shell, &service, 0);
    Some((shell, service, pages))
}

/// Covers QUICKACT-009 to QUICKACT-011: Right goes to the id in the heading, where Enter opens its help, and Left goes back to the row, which Enter applies.
/// Without help the id is no link, so Right goes to the one that opens the dialog Preview Changes.
#[test]
fn menu_when_the_keys_go_to_the_id_should_open_its_help() {
    let cases = [
        ("right enter", Some(HELP), Chosen::Help),
        ("right left enter", Some(HELP), Chosen::Row),
        ("right enter", None, Chosen::Dialog),
        // What is no whole address of a web page would not be opened, so there is no link either.
        ("right enter", Some("https://example.com/a b"), Chosen::Dialog),
    ];
    for (keys, help, chosen) in cases {
        // Arrange
        let (mut shell, _, pages) = shell_with_help(help).expect("the file opens");

        // Act
        shell.window.simulate_keystrokes(keys);
        shell.draw();

        // Assert
        assert_eq!(pages.0.lock().as_slice(), if chosen == Chosen::Help { [HELP].as_slice() } else { &[] }, "keys: {keys}, help: {help:?}");
        assert_eq!(shell.fixture.text() != SAMPLE, chosen == Chosen::Row, "keys: {keys}, help: {help:?}: Enter on the row applies it");
        assert_eq!(is_dialog_open(&shell), chosen == Chosen::Dialog, "keys: {keys}, help: {help:?}: Enter on the link below opens the dialog");
    }
}

/// Covers QUICKACT-010: a click on the id opens its help too, and leaves the menu open.
#[test]
fn preview_when_the_id_is_clicked_should_open_its_help() {
    // Arrange
    let (mut shell, _, pages) = shell_with_help(Some(HELP)).expect("the file opens");
    let heading = bounds(&mut shell, HEADING).unwrap_or_default();

    // Act
    shell.window.simulate_click(heading.origin + point(px(40.0), px(12.0)), Modifiers::none());
    shell.draw();

    // Assert
    assert_eq!(pages.0.lock().as_slice(), [HELP]);
    assert!(preview(&shell).is_some());
}

/// Covers AGENTS.md rule 63: opening a browser needs a permission that agents do not have at first.
#[test]
fn open_help_when_an_agent_asks_for_it_should_be_refused() {
    // Arrange
    let (shell, _, pages) = shell_with_help(Some(HELP)).expect("the file opens");
    let agent = AgentInFolder::new(&shell.fixture);

    // Act
    let outcome = agent.run(&shell.fixture, "edit.open-quick-action-help");
    shell.fixture.settle();

    // Assert
    assert!(!matches!(outcome, CommandOutcome::Completed), "{outcome:?}");
    assert!(pages.0.lock().is_empty());
}

/// Returns the preview as somebody with `origin` reads it.
fn preview_for(shell: &SurfaceShell, origin: CommandOrigin) -> Option<Value> {
    let state = shell.fixture.context.update(|app| CommandDispatcher::run_for(app, origin, |origin_app| StateRegistry::read(origin_app, "shell.documents")))?;
    let mut documents = state.get("documents")?.as_array()?.iter();
    documents.find_map(|document| document.pointer("/state/quickActions/preview")).cloned()
}

/// Covers QUICKACT-018 and QUICKACT-030: an agent reads the preview when it may see all of its files, and none otherwise.
#[test]
fn state_when_an_agent_may_not_see_a_file_should_have_no_preview() {
    for is_outside in [false, true] {
        // Arrange
        let (mut shell, service) = shell_with_actions(actions()).expect("the file opens");
        let agent = AgentInFolder::new(&shell.fixture);
        let elsewhere = tempfile::tempdir().expect("a folder can be made");
        let other = if is_outside { elsewhere.path().join("Secret.cs") } else { active_file(&shell.fixture).with_file_name("Shelf.cs") };
        fs::write(&other, "").expect("the file can be written");
        press_and_rest(&mut shell, "ctrl-.");

        // Act
        let own = change_at_start(&active_file(&shell.fixture), text_of_call(&service, 0));
        let files = vec![change_at_start(&other, ChangedText::Closed(HASH_OF_NOTHING.to_owned())), own];
        service.answer_quick_action_changes_with(0, Ok(QuickActionChanges::Files(files)));
        shell.draw();

        // Assert
        let of_user = preview(&shell).expect("the user sees all files");
        let names: Vec<bool> =
            (0..2).map(|index| of_user.pointer(&format!("/files/{index}/path")).is_some_and(|path| path.to_string().contains("Cart.cs"))).collect();
        assert_eq!(names, [true, false], "outside: {is_outside}, the active file comes first");
        assert_eq!(preview_for(&shell, agent.origin), (!is_outside).then_some(of_user), "outside: {is_outside}");
        assert!(open_document(&shell.fixture, "Shelf.cs").is_none(), "outside: {is_outside}, nothing is opened for a preview");
    }
}

/// Covers QUICKACT-010: a long change stays inside the window below the title bar, with a scroll bar for the code and the heading in view.
#[test]
fn preview_when_the_change_is_long_should_stay_in_the_window() {
    // Arrange
    let (mut shell, service) = shell_with_actions(actions()).expect("the file opens");
    press_and_rest(&mut shell, "ctrl-.");
    let mut change = change_at_start(&active_file(&shell.fixture), text_of_call(&service, 0));
    let long_line = "x".repeat(900);
    change.edits.iter_mut().for_each(|edit| edit.text = format!("{long_line}\n{}", ADDED.repeat(2_500)));

    // Act
    service.answer_quick_action_changes_with(0, Ok(QuickActionChanges::Files(vec![change])));
    shell.draw();
    shell.draw();

    // Assert
    let window = shell.window.update(|window, _| window.viewport_size());
    let shown = bounds(&mut shell, PREVIEW).expect("the preview is drawn");
    assert!(shown.top() > px(0.0) && shown.bottom() <= window.height && shown.right() <= window.width, "{shown:?} in {window:?}");
    let heading = bounds(&mut shell, HEADING).unwrap_or_default();
    assert!(shown.top() <= heading.top() && heading.size.height > px(0.0), "{heading:?} in {shown:?}");
    assert!(bounds(&mut shell, "quick-action-preview-scroll-bar").is_some() && bounds(&mut shell, "quick-action-preview-horizontal-scroll-bar").is_some());
    assert_eq!(preview(&shell).and_then(|state| state.get("omittedLineCount").cloned()), Some(json!(2_501 + 1 - 2_000)));
}

/// Covers QUICKACT-010: a long message is cut after three lines, and a button unfolds it.
#[test]
fn preview_when_the_message_is_long_should_unfold_it_with_a_button() {
    // Arrange
    let mut long = action(1, "Fix it", 0, QuickActionKind::Warning);
    if let Some(diagnostic) = &mut long.diagnostic {
        diagnostic.message = "something that is rather long ".repeat(40);
    }
    let (mut shell, service) = shell_with_actions(vec![long]).expect("the file opens");
    press_and_rest(&mut shell, "ctrl-.");
    answer_with_change(&mut shell, &service, 0);
    let folded = bounds(&mut shell, HEADING).unwrap_or_default().size.height;
    let button = bounds(&mut shell, "quick-action-preview-unfold").expect("the message is long");

    // Act
    shell.window.simulate_click(button.origin + point(px(4.0), px(4.0)), Modifiers::none());
    shell.draw();

    // Assert
    let unfolded = bounds(&mut shell, HEADING).unwrap_or_default().size.height;
    assert!(px(0.0) < folded && folded < unfolded, "{folded:?}, then {unfolded:?}");
}
