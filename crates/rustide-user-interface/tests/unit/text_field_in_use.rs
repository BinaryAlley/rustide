//! Unit tests for [`TextFieldInUse`].

use std::{cell::Cell, rc::Rc};

use gpui::{AppContext as _, Context, Entity, Focusable as _, IntoElement, ParentElement as _, Render, Styled as _, TestAppContext, Window, div, px, white};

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
