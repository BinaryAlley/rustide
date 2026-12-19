//! Integration tests for [`ExpressionList`], drawn in a headless window (FINDFILES-075).

use std::{cell::RefCell, rc::Rc};

use gpui::{AppContext as _, Bounds, Entity, Focusable as _, Modifiers, TestAppContext, VisualTestContext, black, point, px, size, white};
use rustide_editor::ZoomLevel;
use rustide_user_interface::{ExpressionList, ExpressionTarget, MenuPopupEvent, TextField, TextFieldStyle};
use serde_json::json;

/// What happened in an open [`ExpressionList`].
struct ShownList<'context> {
    /// What the list has told its owner, oldest first.
    events: Rc<RefCell<Vec<MenuPopupEvent>>>,
    /// The field that the expressions go into.
    field: Entity<TextField>,
    /// The list.
    list: Entity<ExpressionList>,
    /// The window.
    window: &'context mut VisualTestContext,
}

impl ShownList<'_> {
    /// Returns what the list has told since the last call, and the text in the field.
    fn told(&self) -> (Vec<MenuPopupEvent>, String) {
        (self.events.take(), self.window.read(|app| self.field.read(app).text().to_owned()))
    }
}

/// Opens the list for `target` below a button in `context`, called "expression", with a field that has no text.
fn opened(context: &mut TestAppContext, target: ExpressionTarget) -> ShownList<'_> {
    opened_at(context, target, ZoomLevel::default())
}

/// Opens the same list as large as a text at `zoom`.
fn opened_at(context: &mut TestAppContext, target: ExpressionTarget, zoom: ZoomLevel) -> ShownList<'_> {
    let button = Bounds::new(point(px(400.0), px(10.0)), size(px(28.0), px(25.0)));
    let style = TextFieldStyle { caret: white(), caret_width: px(1.0), selection: black() };
    let field = context.new(|field_context| TextField::new("", style, field_context));
    let typed = (target, field.clone());
    let (list, window) = context.add_window_view(|window, list_context| ExpressionList::new(typed, button, "expression", window, list_context).at_zoom(zoom));
    let events = Rc::new(RefCell::new(Vec::new()));
    let recorded = Rc::clone(&events);
    window.update(|_, app| app.subscribe(&list, move |_, event: &MenuPopupEvent, _| recorded.borrow_mut().push(*event)).detach());
    window.run_until_parked();
    ShownList { events, field, list, window }
}

/// Covers FINDFILES-079: Enter takes the row that the arrows went to, and nothing before they did.
#[test]
fn key_down_when_enter_is_pressed_should_choose_only_a_highlighted_row() {
    // Arrange
    let mut context = TestAppContext::single();
    let shown = opened(&mut context, ExpressionTarget::NewText);

    // Act
    shown.window.simulate_keystrokes("enter");
    let before = shown.told();
    shown.window.simulate_keystrokes("down down enter");

    // Assert
    assert_eq!((before, shown.told()), ((Vec::new(), String::new()), (vec![MenuPopupEvent::Dismissed], "${name}".to_owned())));
}

/// Tab leaves the list open and the keys in it.
#[test]
fn key_down_when_tab_is_pressed_should_keep_the_list_open() {
    // Arrange
    let mut context = TestAppContext::single();
    let shown = opened(&mut context, ExpressionTarget::Text);

    // Act
    shown.window.simulate_keystrokes("tab shift-tab");
    let after_tab = shown.told();
    shown.window.simulate_keystrokes("escape");

    // Assert
    assert_eq!((after_tab, shown.told()), ((Vec::new(), String::new()), (vec![MenuPopupEvent::Dismissed], String::new())));
}

/// A press beside the list closes it, and one on a row chooses it.
#[test]
fn render_when_the_pointer_is_pressed_should_choose_a_row_or_close() {
    for (is_on_row, expected) in [(true, r"\w+"), (false, "")] {
        // Arrange
        let mut context = TestAppContext::single();
        let shown = opened(&mut context, ExpressionTarget::Text);
        let row = shown.window.debug_bounds("expression-row-3").expect("the list has a fourth row");
        let position = if is_on_row { row.center() } else { point(px(5.0), px(5.0)) };

        // Act
        shown.window.simulate_click(position, Modifiers::none());

        // Assert
        assert_eq!(shown.told(), (vec![MenuPopupEvent::Dismissed], expected.to_owned()));
    }
}

/// In a window that is too low for the list the keys still bring every row into view.
#[test]
fn render_when_the_window_is_low_should_scroll_to_the_highlighted_row() {
    // Arrange
    let mut context = TestAppContext::single();
    let ShownList { window, .. } = opened(&mut context, ExpressionTarget::Text);
    let window_size = size(px(600.0), px(120.0));
    window.simulate_resize(window_size);
    window.run_until_parked();
    let last = "expression-row-15";
    let before = window.debug_bounds(last).expect("the last row is laid out");

    // Act
    window.simulate_keystrokes("up");
    window.run_until_parked();

    // Assert
    let after = window.debug_bounds(last).expect("the last row is laid out");
    assert!(before.top() >= window_size.height, "the list is not too high: {before:?}");
    assert!(after.top() >= px(0.0) && after.bottom() <= window_size.height, "{after:?}");
}

/// Covers QUICKFIND-039: the list of a box over a zoomed text is as much larger.
#[test]
fn render_when_the_text_is_zoomed_should_draw_larger_rows() {
    // Arrange
    let row_size = |zoom| {
        let mut context = TestAppContext::single();
        let shown = opened_at(&mut context, ExpressionTarget::Text, zoom);
        shown.window.debug_bounds("expression-row-0").expect("the list has a first row").size
    };
    let plain = row_size(ZoomLevel::default());

    // Act
    let zoomed = row_size(ZoomLevel::new(200));

    // Assert
    assert!((zoomed.height - plain.height * 2.0).abs() <= px(1.0), "{zoomed:?} beside {plain:?}");
    assert!(zoomed.width > plain.width * 1.5, "{zoomed:?} beside {plain:?}");
}

/// When expressions are not offered any more, the list closes without putting anything in, and the focus is in the field.
#[test]
fn withdraw_when_the_list_has_the_focus_should_close_it_and_focus_the_field() {
    // Arrange
    let mut context = TestAppContext::single();
    let shown = opened(&mut context, ExpressionTarget::Text);

    // Act
    shown.list.update(shown.window, |list, list_context| list.withdraw(list_context));
    shown.window.run_until_parked();

    // Assert
    let is_focused = shown.window.update(|window, app| shown.field.focus_handle(app).is_focused(window));
    assert_eq!((shown.told(), is_focused), ((vec![MenuPopupEvent::Dismissed], String::new()), true));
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
