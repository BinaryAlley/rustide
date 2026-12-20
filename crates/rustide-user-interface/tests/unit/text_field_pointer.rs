//! Unit tests for how selecting with the mouse ends.

use gpui::{Focusable as _, Modifiers, MouseButton, TestAppContext, hsla, point, px, size};

use crate::{TextField, TextFieldStyle};

/// Covers TEXTFIELD-003 and the disabled field among the edge cases of specs/shell/text-field.md: the pointer stops selecting when the button came up where the
/// window did not hear of it, and when the field is disabled, which also ends the selection.
#[test]
fn drag_to_when_the_drag_is_over_should_select_nothing_more() {
    let black = hsla(0.0, 0.0, 0.0, 1.0);
    let style = TextFieldStyle { caret: black, caret_width: px(1.0), selection: black };
    for (is_disabled, held) in [(false, None), (true, Some(MouseButton::Left))] {
        // Arrange
        let mut context = TestAppContext::single();
        let (field, window) = context.add_window_view(|_, field_context| TextField::new("some words to select", style, field_context));
        window.simulate_resize(size(px(300.0), px(20.0)));
        window.update(|shown, app| shown.focus(&field.focus_handle(app), app));
        window.simulate_mouse_down(point(px(5.0), px(10.0)), MouseButton::Left, Modifiers::none());
        window.simulate_mouse_move(point(px(60.0), px(10.0)), Some(MouseButton::Left), Modifiers::none());
        let dragged = field.read_with(window, |shown, _| shown.selection());

        // Act
        if is_disabled {
            field.update(window, |shown, field_context| shown.set_enabled(false, field_context));
        }
        window.simulate_mouse_move(point(px(90.0), px(10.0)), held, Modifiers::none());
        window.simulate_mouse_move(point(px(120.0), px(10.0)), Some(MouseButton::Left), Modifiers::none());

        // Assert
        let selection = field.read_with(window, |shown, _| shown.selection());
        assert!(!dragged.is_empty());
        assert_eq!(selection, if is_disabled { dragged.end..dragged.end } else { dragged }, "disabled: {is_disabled}");
    }
}
