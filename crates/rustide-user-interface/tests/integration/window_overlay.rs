//! Integration tests for the window overlay extension point: views that features draw over the main window.

use gpui::{AppContext as _, Context, InteractiveElement as _, IntoElement, ParentElement as _, Render, Styled as _, Window, div, px};
use rustide_user_interface::{RegistrationError, register_window_overlay};

use crate::file_command_shell::FileCommandShell;

/// A view that draws a box known by its debug selector while `is_shown` is true, and nothing otherwise.
#[derive(Debug)]
struct TestOverlay {
    /// The debug selector of the box.
    selector: &'static str,
    /// Whether the box is drawn.
    is_shown: bool,
}

impl Render for TestOverlay {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        let selector = self.selector;
        div().children(self.is_shown.then(|| div().debug_selector(move || selector.to_owned()).size(px(20.0))))
    }
}

#[test]
fn register_window_overlay_when_called_should_draw_the_view_in_the_main_window_and_follow_its_changes() {
    // Arrange
    let mut shell = FileCommandShell::new().expect("the shell can be set up");
    let overlay = shell.context.update(|app| {
        let overlay = app.new(|_| TestOverlay { selector: "test.window-overlay", is_shown: false });
        register_window_overlay(app, "test.overlay", overlay.clone()).expect("the overlay id is new");
        overlay
    });
    let mut window = shell.open_window();
    let before = window.debug_bounds("test.window-overlay");

    // Act
    overlay.update(&mut shell.context, |this, context| {
        this.is_shown = true;
        context.notify();
    });
    window.run_until_parked();
    let after = window.debug_bounds("test.window-overlay");

    // Assert
    assert!(before.is_none(), "the view draws nothing while it has nothing to show");
    assert!(after.is_some(), "the main window draws the view of the overlay");
}

#[test]
fn register_window_overlay_when_the_id_is_registered_already_should_fail() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");

    // Act
    let result: Result<(), RegistrationError> = shell.context.update(|app| {
        let first = app.new(|_| TestOverlay { selector: "test.first", is_shown: false });
        let second = app.new(|_| TestOverlay { selector: "test.second", is_shown: false });
        register_window_overlay(app, "test.overlay", first)?;
        register_window_overlay(app, "test.overlay", second)
    });

    // Assert
    assert_eq!(result, Err(RegistrationError::DuplicateOverlay { id: "test.overlay" }));
}
