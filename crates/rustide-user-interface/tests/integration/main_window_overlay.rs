//! Integration tests for the main window overlay extension point: views that features draw over the main window.

use std::rc::Rc;

use gpui::{AnyElement, App, AppContext as _, Context, InteractiveElement as _, IntoElement, ParentElement as _, Render, Styled as _, Window, div, px};
use rustide_user_interface::{GroupPlace, MainWindowOverlay, refresh_main_window_overlays, register_main_window_overlay};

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
fn register_main_window_overlay_when_called_should_draw_the_view_in_the_main_window_and_follow_its_changes() {
    // Arrange
    let mut shell = FileCommandShell::new().expect("the shell can be set up");
    let overlay = shell.context.update(|app| {
        let overlay = app.new(|_| TestOverlay { selector: "test.main-window-overlay", is_shown: false });
        let drawn = overlay.clone();
        let draw = Rc::new(move |_window: &mut Window, draw_app: &App| -> Option<AnyElement> {
            let is_shown = drawn.read(draw_app).is_shown;
            is_shown.then(|| drawn.clone().into_any_element())
        });
        register_main_window_overlay(app, MainWindowOverlay { id: "test.overlay", place: GroupPlace::new(200), draw }).expect("the overlay id is new");
        overlay
    });
    let mut window = shell.open_window();
    let before = window.debug_bounds("test.main-window-overlay");

    // Act
    overlay.update(&mut shell.context, |this, _context| this.is_shown = true);
    shell.context.update(refresh_main_window_overlays);
    window.run_until_parked();
    let after = window.debug_bounds("test.main-window-overlay");

    // Assert
    assert!(before.is_none(), "the view draws nothing while it has nothing to show");
    assert!(after.is_some(), "the main window draws the view of the overlay once it has something to show");
}
