//! Integration tests for [`FileAction`]: its button in the upper line of a comparison (COMPARE-020, COMPARE-022).

use std::{cell::RefCell, path::PathBuf, rc::Rc};

use gpui::{Entity, Modifiers, px, size};
use rustide_commands::{Command, CommandArguments, CommandId, CommandParameter, ParameterKind};
use rustide_editor_view::{ComparisonDocument, DifferenceAction, FileAction};
use rustide_user_interface::{ActiveTheme, CommandDispatcher, StateRegistry};
use serde_json::{Value, json};

use crate::{
    comparison_document::{EARLIER_WITH_THREE, NOW_WITH_THREE, compare, open_main_window},
    editor_fixture::EditorFixture,
};

/// The command of the action that the tests offer.
const TAKE_FILE: CommandId = CommandId::new("sample.take-file");

/// Its button.
const BUTTON: &str = "sample.take-file-button";

/// The input of the command.
const PATH: &[CommandParameter] = &[CommandParameter { name: "path", description: "The file.", kind: ParameterKind::Path, is_required: false }];

/// The paths that the action was run with.
type Runs = Rc<RefCell<Vec<Option<PathBuf>>>>;

/// Lets `comparison` offer an action for the whole file, which notes what it is run with, and one for differences.
///
/// # Errors
///
/// Returns that the command is there already.
fn offer(fixture: &EditorFixture, comparison: &Entity<ComparisonDocument>) -> Result<Runs, String> {
    let runs = Runs::default();
    let noted = Rc::clone(&runs);
    fixture.context.update(|app| {
        let run = Rc::new(move |arguments: &CommandArguments, _: &mut gpui::App| {
            noted.borrow_mut().push(arguments.get("path").map(PathBuf::from));
            Ok(())
        });
        CommandDispatcher::register(app, Command::new(TAKE_FILE, "Take All").with_parameters(PATH), Some(run)).map_err(|error| error.to_string())?;
        let action = FileAction { command: TAKE_FILE, text: "Take All", icon: "undo", tooltip: "Take All of It" };
        let of_a_difference = DifferenceAction { command: TAKE_FILE, verb: "Take", icon: "undo", tooltip: "Take It" };
        comparison.update(app, |view, context| {
            view.offer_file_actions(vec![action], true, context);
            view.offer_actions(vec![of_a_difference], context);
        });
        Ok::<_, String>(())
    })?;
    Ok(runs)
}

/// Returns the commands for the whole file that the state of the active comparison tells.
fn told(fixture: &EditorFixture) -> Value {
    fixture.context.read(|app| StateRegistry::read(app, "comparison.active")).and_then(|state| state.get("fileActions").cloned()).unwrap_or_default()
}

/// Covers COMPARE-020 and COMPARE-101: the button stands after the counts and before the free room, and acts on the file at the right. Without an action there
/// is none.
#[test]
fn offer_file_actions_when_called_should_show_a_button_that_acts_on_the_file() {
    // Arrange
    let mut fixture = EditorFixture::new().expect("the shell can be set up");
    let (file, comparison) = compare(&fixture, EARLIER_WITH_THREE, NOW_WITH_THREE).expect("the comparison opens");
    let mut window = open_main_window(&mut fixture, &comparison).expect("the window opens");
    let before = (window.debug_bounds(BUTTON), told(&fixture));

    // Act
    let runs = offer(&fixture, &comparison).expect("the action can be offered");
    window.run_until_parked();

    // Assert
    let button = window.debug_bounds(BUTTON).expect("the button is there");
    let counts = window.debug_bounds("comparison-added-lines").expect("the counts are drawn");
    let switch = window.debug_bounds("comparison.toggle-staging-controls-button").expect("the switch is drawn");
    assert!(button.left() >= counts.right() && button.right() < switch.left(), "{button:?} between {counts:?} and {switch:?}");
    assert_eq!((before, told(&fixture)), ((None, json!([])), json!(["sample.take-file"])));
    window.simulate_click(button.center(), Modifiers::none());
    window.run_until_parked();
    assert_eq!(*runs.borrow(), [Some(file)]);
}

/// Covers COMPARE-020 and COMPARE-101: an action that cannot be run now keeps its button, which does nothing when it is pressed, and the state says so.
#[test]
fn offer_file_actions_when_they_are_not_available_should_disable_the_button() {
    // Arrange
    let mut fixture = EditorFixture::new().expect("the shell can be set up");
    let (_, comparison) = compare(&fixture, EARLIER_WITH_THREE, NOW_WITH_THREE).expect("the comparison opens");
    let mut window = open_main_window(&mut fixture, &comparison).expect("the window opens");
    let runs = offer(&fixture, &comparison).expect("the action can be offered");
    let can_run = |of: &EditorFixture| of.context.read(|app| StateRegistry::read(app, "comparison.active")).unwrap_or_default()["canRunFileActions"].clone();
    let at_first = can_run(&fixture);
    let action = FileAction { command: TAKE_FILE, text: "Take All", icon: "undo", tooltip: "Take All of It" };

    // Act
    fixture.context.update(|app| comparison.update(app, |view, context| view.offer_file_actions(vec![action], false, context)));
    window.run_until_parked();
    let button = window.debug_bounds(BUTTON).expect("the button stays");
    window.simulate_click(button.center(), Modifiers::none());
    window.run_until_parked();

    // Assert
    assert_eq!((at_first, can_run(&fixture), told(&fixture)), (json!(true), json!(false), json!(["sample.take-file"])));
    assert_eq!(*runs.borrow(), Vec::<Option<PathBuf>>::new());
}

/// Covers COMPARE-022: when it gets narrow, the texts of the buttons go before the number of hidden lines and the counts do, and the buttons stay.
#[test]
fn upper_line_when_it_gets_narrow_should_leave_the_texts_of_the_buttons_out_first() {
    // Arrange
    let mut fixture = EditorFixture::new().expect("the shell can be set up");
    let (_, comparison) = compare(&fixture, "start\nother", "\tstart\nnew").expect("the comparison opens");
    offer(&fixture, &comparison).expect("the action can be offered");
    let metrics = fixture.context.read(|app| ActiveTheme::of(app).metrics);
    let (texts, hidden) = (metrics.comparison_least_width_with_staging_texts.get(), metrics.comparison_least_width_with_hidden_count.get());
    // The tab is somewhat narrower than the window.
    let widths = [texts + 100.0, f32::midpoint(texts, hidden)];
    let mut window = fixture.open_window();

    // Act
    let [wide, narrow] = widths.map(|width| {
        window.simulate_resize(size(px(width), px(500.0)));
        window.refresh().expect("the window is open");
        window.run_until_parked();
        [BUTTON, "comparison.toggle-staging-controls-button", "comparison.toggle-summary-button", "comparison-hidden-lines", "comparison-added-lines"]
            .map(|part| window.debug_bounds(part).unwrap_or_default())
    });

    // Assert
    let changes = |part: usize| (narrow[part].size.width > px(0.0), narrow[part].size.width < wide[part].size.width);
    assert_eq!([0, 1, 2, 3, 4].map(changes), [(true, true), (true, true), (true, true), (true, false), (true, false)], "{narrow:?} and {wide:?}");
    let [take, switch, summary, hidden_lines, _] = narrow;
    assert!(take.left() >= hidden_lines.right() && take.right() < switch.left() && summary.right() < px(widths[1]), "{narrow:?}");
}
