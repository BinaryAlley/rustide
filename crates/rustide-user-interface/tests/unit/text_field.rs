//! Unit tests for [`TextField`].

use std::{cell::RefCell, ops::Range, rc::Rc};

use gpui::{Entity, Focusable as _, Hsla, Modifiers, MouseButton, Subscription, TestAppContext, VisualTestContext, point, px};

use super::{TextField, TextFieldEvent, TextFieldStyle};

/// The style the tests draw fields in.
const STYLE: TextFieldStyle =
    TextFieldStyle { caret: Hsla { h: 0.0, s: 0.0, l: 1.0, a: 1.0 }, caret_width: px(1.0), selection: Hsla { h: 0.6, s: 0.5, l: 0.3, a: 1.0 } };

/// A window with a field showing `text`, given the focus, and the events it reports.
struct FieldFixture {
    /// The field.
    field: Entity<TextField>,
    /// The window holding it.
    window: VisualTestContext,
    /// What the field reported, in order.
    events: Rc<RefCell<Vec<TextFieldEvent>>>,
    /// Keeps the events coming.
    _subscription: Subscription,
}

impl FieldFixture {
    /// Opens a window holding a field showing `text`, with the focus in it.
    fn new(text: &str) -> Self {
        let mut context = TestAppContext::single();
        let shown = text.to_owned();
        let window_handle = context.add_window(|_, field_context| TextField::new(&shown, STYLE, field_context));
        let mut window = VisualTestContext::from_window(window_handle.into(), &context);
        let field = window_handle.root(&mut window).expect("the window holds the field");
        let events = Rc::new(RefCell::new(Vec::new()));
        let recorded = Rc::clone(&events);
        let subscription = window.update(|_, app| app.subscribe(&field, move |_, event: &TextFieldEvent, _| recorded.borrow_mut().push(event.clone())));
        let focus = window.update(|_, app| field.focus_handle(app));
        window.update(|window, app| window.focus(&focus, app));
        window.run_until_parked();
        Self { field, window, events, _subscription: subscription }
    }

    /// Returns the field's text and selection.
    fn read(&mut self) -> (String, Range<usize>) {
        self.field.read_with(&self.window, |field, _| (field.text().to_owned(), field.selection()))
    }
}

#[test]
fn simulate_input_when_the_field_has_the_focus_should_type_at_the_caret() {
    // Arrange
    let mut fixture = FieldFixture::new("15");

    // Act
    fixture.window.simulate_input("0%");

    // Assert
    assert_eq!(fixture.read(), ("150%".to_owned(), 4..4), "EDITOR-042: typing goes into the zoom box");
}

#[test]
fn key_down_when_editing_keys_are_pressed_should_move_select_and_delete() {
    // Arrange
    let mut fixture = FieldFixture::new("abc");

    // Act
    fixture.window.simulate_keystrokes("left backspace");
    let deleted = fixture.read();
    fixture.window.simulate_keystrokes("home delete");
    let at_start = fixture.read();
    fixture.window.simulate_keystrokes("shift-end");
    let extended = fixture.read();
    fixture.window.simulate_keystrokes("right");
    let collapsed = fixture.read();
    fixture.window.simulate_keystrokes("ctrl-a");
    let all = fixture.read();
    fixture.window.simulate_keystrokes("shift-left left");

    // Assert
    assert_eq!(deleted, ("ac".to_owned(), 1..1));
    assert_eq!(at_start, ("c".to_owned(), 0..0));
    assert_eq!(extended, ("c".to_owned(), 0..1), "Shift extends the selection");
    assert_eq!(collapsed, ("c".to_owned(), 1..1), "Right collapses a selection to its end");
    assert_eq!(all, ("c".to_owned(), 0..1), "Ctrl+A selects all");
    assert_eq!(fixture.read(), ("c".to_owned(), 0..0));
}

#[test]
fn key_down_when_enter_or_esc_is_pressed_should_report_it() {
    // Arrange
    let mut fixture = FieldFixture::new("150");

    // Act
    fixture.window.simulate_keystrokes("enter escape");

    // Assert
    assert_eq!(*fixture.events.borrow(), [TextFieldEvent::Submitted("150".to_owned()), TextFieldEvent::Cancelled], "EDITOR-042");
}

#[test]
fn pointer_down_when_the_field_lacks_the_focus_should_take_it_and_select_all_then_give_it_back_on_esc() {
    // Arrange
    let mut fixture = FieldFixture::new("100 %");
    let other = fixture.window.update(|_, app| app.focus_handle());
    fixture.window.update(|window, app| window.focus(&other, app));
    let inside = point(px(10.0), px(10.0));

    // Act
    fixture.window.simulate_mouse_down(inside, MouseButton::Left, Modifiers::none());
    fixture.window.simulate_mouse_up(inside, MouseButton::Left, Modifiers::none());
    let selected = fixture.read();
    let field = fixture.field.clone();
    let field_focus = fixture.window.update(|_, app| field.focus_handle(app));
    let has_focus = fixture.window.update(|window, _| field_focus.is_focused(window));
    fixture.window.simulate_keystrokes("escape");
    let given_back = fixture.window.update(|window, _| other.is_focused(window));

    // Assert
    assert_eq!(selected, ("100 %".to_owned(), 0..5), "EDITOR-042: a click selects the zoom, so typing replaces it");
    assert!(has_focus);
    assert!(given_back, "EDITOR-042: Esc gives the focus back");
}

#[test]
fn set_text_when_text_has_line_breaks_should_keep_one_line_with_the_caret_at_its_end() {
    // Arrange
    let mut fixture = FieldFixture::new("x");

    // Act
    fixture.field.update(&mut fixture.window, |field, field_context| field.set_text("a\nb", field_context));

    // Assert
    assert_eq!(fixture.read(), ("a b".to_owned(), 3..3));
}

#[test]
fn replace_text_in_range_when_an_input_method_composes_should_mark_then_commit() {
    // Arrange
    let mut fixture = FieldFixture::new("ab");
    let field = fixture.field.clone();

    // Act
    let marked = fixture.window.update(|window, app| {
        field.update(app, |field, field_context| {
            gpui::EntityInputHandler::replace_and_mark_text_in_range(field, None, "é", Some(1..1), window, field_context);
            gpui::EntityInputHandler::marked_text_range(field, window, field_context)
        })
    });
    fixture.window.update(|window, app| {
        field.update(app, |field, field_context| gpui::EntityInputHandler::replace_text_in_range(field, None, "è", window, field_context));
    });

    // Assert
    assert_eq!(marked, Some(2..3), "the composed character is marked");
    assert_eq!(fixture.read().0, "abè", "committing replaces the composed text");
}
