//! Unit tests for [`TooltipMemory`].

use std::time::Duration;

use gpui::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, Modifiers, MouseExitEvent, ParentElement as _, Pixels, Point, Render,
    StatefulInteractiveElement, Styled as _, TestAppContext, VisualTestContext, Window, div, point, prelude::FluentBuilder as _, px,
};
use rustide_theme::Theme;

use crate::{ActiveTheme, ToolbarButtonBounds, TooltipMemory};

/// A position on the control of [`open_control`].
const INSIDE: Point<Pixels> = point(px(20.0), px(10.0));

/// A position beside the control.
const OUTSIDE: Point<Pixels> = point(px(20.0), px(300.0));

/// A view with one control in its top left corner that has a tooltip.
struct Control {
    /// What the control remembers.
    memory: Entity<TooltipMemory>,
}

impl Render for Control {
    fn render(&mut self, _window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let tooltip = self.memory.read(context).tooltip("A tooltip");
        let control = div()
            .id("control")
            .relative()
            .w(px(40.0))
            .h(px(20.0))
            .border_1()
            .when_some(tooltip, StatefulInteractiveElement::tooltip)
            .child(TooltipMemory::render_recorder(&self.memory, context));
        div().size_full().child(control)
    }
}

/// Opens a window with a [`Control`], and returns what the control remembers.
fn open_control(context: &mut TestAppContext) -> (Entity<TooltipMemory>, &mut VisualTestContext) {
    context.update(|app| app.set_global(ActiveTheme(Theme::dark())));
    let (control, window) = context.add_window_view(|_, view_context| {
        let memory = view_context.new(|_| TooltipMemory::new(ToolbarButtonBounds::default()));
        view_context.observe(&memory, |_, _, observe_context| observe_context.notify()).detach();
        Control { memory }
    });
    window.run_until_parked();
    let memory = window.read(|app| control.read(app).memory.clone());
    (memory, window)
}

/// Moves the pointer to `position` and returns whether a tooltip shows after it has rested there.
fn shows_tooltip_at(window: &mut VisualTestContext, position: Point<Pixels>) -> bool {
    window.simulate_mouse_move(position, None, Modifiers::none());
    window.executor().advance_clock(Duration::from_secs(1));
    window.run_until_parked();
    window.debug_bounds("tooltip").is_some()
}

/// Covers MAINWIN-042.
#[test]
fn keep_away_when_the_pointer_is_on_the_control_should_hide_the_tooltip_until_the_pointer_has_left() {
    // Arrange
    let mut context = TestAppContext::single();
    let (memory, window) = open_control(&mut context);
    let shown_before = shows_tooltip_at(window, INSIDE);

    // Act
    window.update(|_, app| TooltipMemory::keep_away(&memory, app));

    // Assert
    window.run_until_parked();
    let right_after = window.debug_bounds("tooltip").is_some();
    let still_inside = shows_tooltip_at(window, INSIDE + point(px(2.0), px(2.0)));
    let outside = shows_tooltip_at(window, OUTSIDE);
    assert_eq!((shown_before, right_after, still_inside, outside), (true, false, false, false));
    assert!(shows_tooltip_at(window, INSIDE), "the pointer came back and rested");
}

#[test]
fn keep_away_when_the_pointer_is_elsewhere_should_change_nothing() {
    // Arrange
    let mut context = TestAppContext::single();
    let (memory, window) = open_control(&mut context);
    window.simulate_mouse_move(OUTSIDE, None, Modifiers::none());

    // Act
    window.update(|_, app| TooltipMemory::keep_away(&memory, app));

    // Assert
    assert!(shows_tooltip_at(window, INSIDE));
}

/// Covers MAINWIN-042: a press is on the control even when no movement of the pointer came before it.
#[test]
fn press_when_the_pointer_has_not_moved_should_keep_the_tooltip_away() {
    // Arrange
    let mut context = TestAppContext::single();
    let (memory, window) = open_control(&mut context);

    // Act
    window.update(|_, app| TooltipMemory::press(&memory, app));

    // Assert
    assert!(!shows_tooltip_at(window, INSIDE));
}

/// Covers MAINWIN-042: leaving the window counts as leaving the control.
#[test]
fn tooltip_when_the_pointer_left_the_window_after_a_press_should_show_again() {
    // Arrange
    let mut context = TestAppContext::single();
    let (memory, window) = open_control(&mut context);
    window.update(|_, app| TooltipMemory::press(&memory, app));
    window.run_until_parked();

    // Act
    window.simulate_event(MouseExitEvent { position: INSIDE, pressed_button: None, modifiers: Modifiers::none() });

    // Assert
    assert!(shows_tooltip_at(window, INSIDE));
}
