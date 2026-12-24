//! Unit tests for [`TextFieldInUse`].

use std::{cell::Cell, rc::Rc};

use gpui::{
    AppContext as _, Context, Entity, Focusable as _, IntoElement, ParentElement as _, Render, Styled as _, TestAppContext, VisualTestContext, Window, div, px,
    white,
};

use super::TextFieldInUse;
use crate::{TextField, TextFieldStyle, popup_layer::PopupFocus};

/// A window with two text fields.
struct TwoFields {
    /// The fields, one above the other.
    fields: [Entity<TextField>; 2],
}

impl Render for TwoFields {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        div().size_full().children(self.fields.iter().cloned())
    }
}

/// A window that shows a text field for a while only.
struct FieldForAWhile {
    /// The field, while it is shown.
    field: Option<Entity<TextField>>,
}

impl Render for FieldForAWhile {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        div().size_full().children(self.field.clone())
    }
}

/// Makes `view` show `field`, or nothing, draws its window again, and returns the field in use then.
fn show(view: &Entity<FieldForAWhile>, field: Option<Entity<TextField>>, window: &mut VisualTestContext) -> Option<Entity<TextField>> {
    view.update(window, |shown, view_context| {
        shown.field = field;
        view_context.notify();
    });
    window.run_until_parked();
    window.read(TextFieldInUse::current)
}

/// Returns a text field that shows `text`.
fn field(text: &str, context: &TestAppContext) -> Entity<TextField> {
    let style = TextFieldStyle { caret: white(), caret_width: px(1.0), selection: white() };
    context.update(|app| app.new(|field_context| TextField::new(text, style, field_context)))
}

#[test]
fn enter_when_the_field_is_in_use_already_should_not_notify_again() {
    // Arrange
    let context = TestAppContext::single();
    let entered = field("a", &context);
    let notifications = Rc::new(Cell::new(0));
    let counter = Rc::clone(&notifications);
    context.update(|app| app.observe_global::<TextFieldInUse>(move |_| counter.set(counter.get() + 1)).detach());

    // Act
    for _ in 0..2 {
        context.update(|app| TextFieldInUse::enter(app, entered.downgrade()));
    }
    let in_use = context.read(TextFieldInUse::current);
    for _ in 0..2 {
        context.update(TextFieldInUse::leave);
    }

    // Assert
    assert_eq!((in_use, context.read(TextFieldInUse::current)), (Some(entered), None));
    assert_eq!(notifications.get(), 2, "once when it is entered and once when it is left");
}

#[test]
fn current_when_the_field_no_longer_exists_should_be_none() {
    // Arrange
    let context = TestAppContext::single();
    let entered = field("a", &context);
    context.update(|app| TextFieldInUse::enter(app, entered.downgrade()));

    // Act
    context.update(|_| drop(entered));

    // Assert
    assert_eq!(context.read(TextFieldInUse::current), None);
}

/// Covers UNDOREDO-010 and MENUBAR-030: the field stays in use while a popup holds the focus or nothing does.
#[test]
fn current_when_the_focus_moves_should_stay_the_field_until_something_else_is_worked_in() {
    // Arrange
    let mut context = TestAppContext::single();
    let fields = ["first", "second"].map(|text| field(text, &context));
    let [first, second] = fields.clone();
    let (view, window) = context.add_window_view(|_, _| TwoFields { fields });
    window.update(|opened, _| opened.activate_window());
    let elsewhere = window.update(|_, app| app.focus_handle());

    // Act
    window.update(|opened, app| opened.focus(&first.focus_handle(app), app));
    window.run_until_parked();
    let focused = window.read(TextFieldInUse::current);
    let popup = view.update_in(window, |_, opened, view_context| PopupFocus::take(opened, view_context));
    window.run_until_parked();
    let in_popup = window.read(TextFieldInUse::current);
    window.update(Window::blur);
    window.update(|opened, app| TextFieldInUse::follow_focus(opened, app));
    let nowhere = window.read(TextFieldInUse::current);
    window.update(|opened, app| popup.give_back(opened, app));
    window.update(|opened, app| opened.focus(&second.focus_handle(app), app));
    window.run_until_parked();
    let in_second = window.read(TextFieldInUse::current);
    window.update(|opened, app| opened.focus(&elsewhere, app));
    window.run_until_parked();

    // Assert
    assert_eq!((&focused, &in_popup, &nowhere), (&Some(first.clone()), &Some(first.clone()), &Some(first)));
    assert_eq!((in_second, window.read(TextFieldInUse::current)), (Some(second), None));
}

/// Covers MENUBAR-030: a window goes on naming a field that it no longer draws as its focus. Such a field is not in use, and it is again once it is drawn.
#[test]
fn current_when_a_field_with_the_focus_is_drawn_again_should_be_that_field() {
    // Arrange
    let mut context = TestAppContext::single();
    let first = field("first", &context);
    let (view, window) = context.add_window_view(|_, _| FieldForAWhile { field: None });
    window.update(|opened, _| opened.activate_window());
    window.update(|opened, app| opened.focus(&first.focus_handle(app), app));
    let at_first = show(&view, Some(first.clone()), window);

    // Act
    window.update(|_, app| TextFieldInUse::leave(app));
    let while_hidden = show(&view, None, window);
    let drawn_again = show(&view, Some(first.clone()), window);

    // Assert
    assert_eq!((at_first, while_hidden, drawn_again), (Some(first.clone()), None, Some(first)));
}

/// Covers MENUBAR-030: a field that keeps the focus of its window is not in use while the user works in another window, however often it is drawn.
#[test]
fn current_when_the_user_works_in_another_window_should_not_be_the_field_with_the_focus_of_this_one() {
    // Arrange
    let mut context = TestAppContext::single();
    let first = field("first", &context);
    let other_window = context.add_window(|_, _| FieldForAWhile { field: None });
    let (view, window) = context.add_window_view(|_, _| FieldForAWhile { field: None });
    window.update(|opened, _| opened.activate_window());
    window.update(|opened, app| opened.focus(&first.focus_handle(app), app));
    show(&view, Some(first.clone()), window);

    // Act
    let activated = other_window.update(window, |_, opened, _| opened.activate_window());
    window.update(|_, app| TextFieldInUse::leave(app));
    let in_the_other = show(&view, Some(first.clone()), window);
    window.update(|opened, _| opened.activate_window());
    let back_in_this = show(&view, Some(first.clone()), window);

    // Assert
    assert!(activated.is_ok(), "the other window is gone");
    assert_eq!((in_the_other, back_in_this), (None, Some(first)));
}
