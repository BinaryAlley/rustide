//! Integration tests for what can be done with a difference of a comparison: its buttons, "Show Staging Controls" and the context menu (COMPARE-080 to
//! COMPARE-085, COMPARE-090, COMPARE-093).

use std::{cell::RefCell, rc::Rc};

use gpui::{Entity, Modifiers, Pixels, VisualTestContext, point, px};
use rustide_commands::{Command, CommandArguments, CommandId, CommandOutcome};
use rustide_editor_view::{ComparisonDocument, DIFFERENCE_ARGUMENTS, DifferenceAction};
use rustide_text::ComparedSide;
use rustide_user_interface::{CommandDispatcher, StateRegistry};
use serde_json::{Value, json};

use crate::{
    comparison_document::{compare_three, open_main_window},
    editor_fixture::EditorFixture,
};

/// The command of the action that the tests offer.
const TAKE: CommandId = CommandId::new("sample.take-difference");

/// Switches the buttons.
const TOGGLE: &str = "comparison.toggle-staging-controls";

/// The buttons at a difference.
const ACTIONS: &str = "comparison-difference-actions";

/// How far the places are apart that the pointer is moved to. It is no more than the height of a row.
const ROW_HEIGHT: Pixels = px(18.0);

/// What the action was run with, each time.
type Runs = Rc<RefCell<Vec<CommandArguments>>>;

/// Lets `comparison` offer an action that notes what it is run with.
///
/// # Errors
///
/// Returns that the command is there already.
fn offer(fixture: &EditorFixture, comparison: &Entity<ComparisonDocument>) -> Result<Runs, String> {
    let runs = Runs::default();
    let noted = Rc::clone(&runs);
    fixture.context.update(|app| {
        let command = Command::new(TAKE, "Take Change").with_parameters(DIFFERENCE_ARGUMENTS);
        let run = Rc::new(move |arguments: &CommandArguments, _: &mut gpui::App| {
            noted.borrow_mut().push(arguments.clone());
            Ok(())
        });
        CommandDispatcher::register(app, command, Some(run)).map_err(|error| error.to_string())?;
        let action = DifferenceAction { command: TAKE, verb: "Take", icon: "undo", tooltip: "Take It" };
        comparison.update(app, |view, context| view.offer_actions(vec![action], context));
        Ok::<_, String>(())
    })?;
    Ok(runs)
}

/// Moves the pointer to the row `row` of the text on the right, counted from 0.
fn point_at_row(window: &mut VisualTestContext, row: u8) {
    let text = window.debug_bounds("comparison-text-right").unwrap_or_default();
    let position = point(text.origin.x + text.size.width / 2.0, text.origin.y + ROW_HEIGHT * (f32::from(row) + 0.5));
    window.simulate_mouse_move(position, None, Modifiers::none());
    window.run_until_parked();
}

/// Moves the pointer down over the text on the right until the buttons are there, and returns whether they came.
fn point_at_a_difference(window: &mut VisualTestContext) -> bool {
    (0..12).any(|row| {
        point_at_row(window, row);
        window.debug_bounds(ACTIONS).is_some()
    })
}

/// Returns the labels of the rows that the context menu begins with for the difference with the caret.
fn menu_labels(fixture: &EditorFixture) -> Vec<String> {
    let rows = told(fixture).get("contextMenuStart").and_then(Value::as_array).cloned().unwrap_or_default();
    rows.iter().filter_map(|row| row.get("label")?.as_str().map(str::to_owned)).collect()
}
/// Returns the state of the active comparison.
fn told(fixture: &EditorFixture) -> Value {
    fixture.context.read(|app| StateRegistry::read(app, "comparison.active")).unwrap_or_default()
}

/// Covers COMPARE-080 and COMPARE-086: pointing at a difference shows the button at its first line, at the right end, and a click names the difference and the
/// versions that it was drawn for.
#[test]
fn pointing_when_a_difference_is_there_should_show_a_button_that_acts_on_it() {
    // Arrange
    let mut fixture = EditorFixture::new().expect("the shell can be set up");
    let comparison = compare_three(&fixture).expect("the comparison opens");
    let runs = offer(&fixture, &comparison).expect("the action can be offered");
    let mut window = open_main_window(&mut fixture, &comparison).expect("the window opens");
    point_at_row(&mut window, 0);
    let at_an_equal_line = window.debug_bounds(ACTIONS);

    // Act
    let is_shown = point_at_a_difference(&mut window);
    let (button, text) = (window.debug_bounds("sample.take-difference-button"), window.debug_bounds("comparison-text-right"));
    let (button, text) = (button.unwrap_or_default(), text.unwrap_or_default());
    window.simulate_click(button.center(), Modifiers::none());
    window.run_until_parked();

    // Assert
    assert_eq!(at_an_equal_line, None);
    assert!(is_shown);
    assert!(button.left() > text.center().x && button.right() <= text.right() && button.top() > text.top(), "{button:?} in {text:?}");
    let state = told(&fixture);
    let runs = runs.borrow();
    let argument = |name: &str| runs.first().and_then(|run| run.get(name)).map(str::to_owned);
    assert_eq!(argument("index").as_deref(), Some("0"));
    assert_eq!(argument("leftVersion"), Some(state["left"]["snapshotVersion"].to_string()));
    assert_eq!(argument("rightVersion"), Some(state["right"]["snapshotVersion"].to_string()));
    assert_eq!(argument("firstLine"), None);
}

/// Covers COMPARE-080: a difference whose lines were only removed has its button where the other text has them.
#[test]
fn pointing_when_lines_were_only_removed_should_show_the_button_at_their_room() {
    // Arrange
    let mut fixture = EditorFixture::new().expect("the shell can be set up");
    let comparison = compare_three(&fixture).expect("the comparison opens");
    let runs = offer(&fixture, &comparison).expect("the action can be offered");
    let mut window = open_main_window(&mut fixture, &comparison).expect("the window opens");
    let mut shown = Vec::new();

    // Act
    for row in 0..12 {
        point_at_row(&mut window, row);
        if let Some(button) = window.debug_bounds("sample.take-difference-button") {
            window.simulate_click(button.center(), Modifiers::none());
            window.run_until_parked();
            shown.push(button.top());
        }
    }

    // Assert
    let mut indexes: Vec<String> = runs.borrow().iter().filter_map(|run| run.get("index").map(str::to_owned)).collect();
    indexes.dedup();
    assert_eq!(indexes, ["0", "1", "2"]);
    assert!(shown.is_sorted(), "{shown:?}");
}

/// Covers COMPARE-020, COMPARE-084, COMPARE-090 and COMPARE-093: the switch takes the buttons over the text away and brings them back, and a comparison in
/// which nothing can be staged has no switch. The command of the action works either way.
#[test]
fn toggle_staging_controls_when_run_should_switch_the_buttons_only() {
    // Arrange
    let mut fixture = EditorFixture::new().expect("the shell can be set up");
    let comparison = compare_three(&fixture).expect("the comparison opens");
    let mut window = open_main_window(&mut fixture, &comparison).expect("the window opens");
    let without_actions = window.debug_bounds("comparison.toggle-staging-controls-button");
    let runs = offer(&fixture, &comparison).expect("the action can be offered");
    let is_shown_at_first = point_at_a_difference(&mut window);

    // Act
    let outcome = fixture.run(TOGGLE, &[]);
    window.run_until_parked();
    let (switched_off, state) = (window.debug_bounds(ACTIONS), told(&fixture));
    let by_command = fixture.run("sample.take-difference", &[]);
    fixture.run(TOGGLE, &[]);
    window.run_until_parked();

    // Assert
    assert_eq!(without_actions, None);
    assert!(window.debug_bounds("comparison.toggle-staging-controls-button").is_some());
    assert!(is_shown_at_first);
    assert_eq!((outcome, by_command), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert_eq!(switched_off, None);
    assert_eq!((&state["showsStagingControls"], &state["actions"]), (&json!(false), &json!(["sample.take-difference"])), "{state}");
    assert_eq!(runs.borrow().len(), 1);
    assert!(window.debug_bounds(ACTIONS).is_some(), "the buttons are back");
}

/// Covers COMPARE-083 and COMPARE-085: the context menu begins with the actions for the difference with the caret, which name the selected lines, and has none
/// where there is no difference.
#[test]
fn context_menu_when_the_caret_is_in_a_difference_should_begin_with_its_actions() {
    // Arrange
    let mut fixture = EditorFixture::new().expect("the shell can be set up");
    let comparison = compare_three(&fixture).expect("the comparison opens");
    let runs = offer(&fixture, &comparison).expect("the action can be offered");
    let mut window = open_main_window(&mut fixture, &comparison).expect("the window opens");

    // Act
    let at_the_difference = menu_labels(&fixture);
    window.simulate_keystrokes("shift-end");
    window.run_until_parked();
    let with_a_selection = menu_labels(&fixture);
    window.simulate_keystrokes("shift-f10");
    window.run_until_parked();
    let first_row = window.debug_bounds("menu-0-row-0").unwrap_or_default();
    window.simulate_click(first_row.center(), Modifiers::none());
    window.run_until_parked();
    window.simulate_keystrokes("up");
    window.run_until_parked();
    let above = menu_labels(&fixture);

    // Assert
    let keyboard = fixture.context.read(|app| comparison.read(app).keyboard_side());
    assert_eq!(keyboard, ComparedSide::Right);
    assert_eq!(at_the_difference.first().map(String::as_str), Some("Take Change"));
    assert_eq!(with_a_selection.first().map(String::as_str), Some("Take Line 2"));
    assert_eq!(runs.borrow().first().and_then(|run| run.get("firstLine")), Some("2"), "the first row of the open menu acts on the selected line");
    assert_eq!(above, Vec::<String>::new());
}
