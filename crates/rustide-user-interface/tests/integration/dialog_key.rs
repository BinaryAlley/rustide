//! Integration tests for [`move_focus`]: dialogs with fewer controls than there are ways to go.

use gpui::{Empty, FocusHandle, TestAppContext, px, size};
use rustide_user_interface::move_focus;

#[test]
fn move_focus_when_there_are_hardly_any_controls_should_stay_among_them() {
    for count in [0, 1] {
        for is_forward in [true, false] {
            // Arrange
            let mut context = TestAppContext::single();
            let window = context.open_window(size(px(100.0), px(100.0)), |_, _| Empty);
            let controls: Vec<FocusHandle> = context.update(|app| (0..count).map(|_| app.focus_handle()).collect());

            // Act
            let focused = window.update(&mut context, |_, window, window_context| {
                // Once to get there, and once to go around.
                move_focus(&controls, is_forward, window, window_context);
                move_focus(&controls, is_forward, window, window_context);
                controls.iter().filter(|control| control.is_focused(window)).count()
            });

            // Assert
            assert_eq!(focused.ok(), Some(count), "controls: {count}, forward: {is_forward}");
        }
    }
}
