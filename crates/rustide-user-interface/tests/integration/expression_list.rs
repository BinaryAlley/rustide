//! Integration tests for [`ExpressionList`], drawn in a headless window (FINDFILES-075).

use std::{cell::RefCell, rc::Rc};

use gpui::{Bounds, Modifiers, TestAppContext, VisualTestContext, point, px, size};
use rustide_user_interface::{ExpressionList, ExpressionListEvent, ExpressionTarget};
use serde_json::json;

/// What an [`ExpressionList`] has told its owner, oldest first.
type Events = Rc<RefCell<Vec<ExpressionListEvent>>>;

/// Opens the list for `target` below a button in `context`, with rows named "expression", and returns what it tells and its window.
fn opened(context: &mut TestAppContext, target: ExpressionTarget) -> (Events, &mut VisualTestContext) {
    let button = Bounds::new(point(px(400.0), px(10.0)), size(px(28.0), px(25.0)));
    let (list, window) = context.add_window_view(|window, list_context| ExpressionList::new(target, button, "expression", window, list_context));
    let events = Events::default();
    let recorded = Rc::clone(&events);
    window.update(|_, app| app.subscribe(&list, move |_, event: &ExpressionListEvent, _| recorded.borrow_mut().push(*event)).detach());
    window.run_until_parked();
    (events, window)
}

/// Covers FINDFILES-079: Enter takes the row that the arrows went to, and nothing before they did.
#[test]
fn key_down_when_enter_is_pressed_should_choose_only_a_highlighted_row() {
    // Arrange
    let mut context = TestAppContext::single();
    let (events, window) = opened(&mut context, ExpressionTarget::NewText);

    // Act
    window.simulate_keystrokes("enter");
    let before = events.borrow().clone();
    window.simulate_keystrokes("down down enter");

    // Assert
    assert_eq!((before, events.take()), (Vec::new(), vec![ExpressionListEvent::Chosen("${name}")]));
}

/// Tab leaves the list open and the keys in it.
#[test]
fn key_down_when_tab_is_pressed_should_keep_the_list_open() {
    // Arrange
    let mut context = TestAppContext::single();
    let (events, window) = opened(&mut context, ExpressionTarget::Text);

    // Act
    window.simulate_keystrokes("tab shift-tab");
    let after_tab = events.borrow().clone();
    window.simulate_keystrokes("escape");

    // Assert
    assert_eq!((after_tab, events.take()), (Vec::new(), vec![ExpressionListEvent::Dismissed]));
}

/// A press beside the list closes it, and one on a row chooses it.
#[test]
fn render_when_the_pointer_is_pressed_should_choose_a_row_or_close() {
    for (is_on_row, expected) in [(true, ExpressionListEvent::Chosen(r"\w+")), (false, ExpressionListEvent::Dismissed)] {
        // Arrange
        let mut context = TestAppContext::single();
        let (events, window) = opened(&mut context, ExpressionTarget::Text);
        let row = window.debug_bounds("expression-3").expect("the list has a fourth row");
        let position = if is_on_row { row.center() } else { point(px(5.0), px(5.0)) };

        // Act
        window.simulate_click(position, Modifiers::none());

        // Assert
        assert_eq!(events.take(), [expected]);
    }
}

/// In a window that is too low for the list the keys still bring every row into view.
#[test]
fn render_when_the_window_is_low_should_scroll_to_the_highlighted_row() {
    // Arrange
    let mut context = TestAppContext::single();
    let (_events, window) = opened(&mut context, ExpressionTarget::Text);
    let window_size = size(px(600.0), px(120.0));
    window.simulate_resize(window_size);
    window.run_until_parked();
    let last = "expression-15";
    let before = window.debug_bounds(last).expect("the last row is laid out");

    // Act
    window.simulate_keystrokes("up");
    window.run_until_parked();

    // Assert
    let after = window.debug_bounds(last).expect("the last row is laid out");
    assert!(before.top() >= window_size.height, "the list is not too high: {before:?}");
    assert!(after.top() >= px(0.0) && after.bottom() <= window_size.height, "{after:?}");
}

/// Covers FINDFILES-075: what a window says of its open list is what the list shows.
#[test]
fn state_should_have_the_rows_in_their_order() {
    for target in ExpressionTarget::ALL {
        // Act
        let state = target.state();

        // Assert
        let rows: Vec<_> = target.expressions().iter().map(|row| json!({ "text": row.text, "explanation": row.explanation })).collect();
        assert_eq!(state, json!(rows), "{target:?}");
    }
}
