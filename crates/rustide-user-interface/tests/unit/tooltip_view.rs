//! Unit tests for where [`TooltipView`] opens near the window's edges.

use std::time::Duration;

use gpui::{Context, IntoElement, Modifiers, ParentElement as _, Render, Styled as _, TestAppContext, Window, div, px};
use rustide_commands::CommandId;
use rustide_theme::Theme;

use crate::{ActiveTheme, ToolbarButton};

/// A view with one toolbar button in its bottom right corner.
struct CornerButton;

impl Render for CornerButton {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        let button = ToolbarButton::new(CommandId::new("test.corner"), "save", "A tooltip wider than its button");
        div().size_full().relative().child(div().absolute().right(px(0.0)).bottom(px(0.0)).child(button))
    }
}

/// Covers MAINWIN-042: where the window ends right below the button, the tooltip opens above the button, and it stays inside
/// the window's right edge.
#[test]
fn builder_below_when_the_button_is_in_the_windows_corner_should_keep_the_tooltip_in_the_window_and_off_the_button() {
    // Arrange
    let mut context = TestAppContext::single();
    context.update(|app| app.set_global(ActiveTheme(Theme::dark())));
    let (_view, window) = context.add_window_view(|_, _| CornerButton);
    window.run_until_parked();
    let button = window.debug_bounds("test.corner-button").expect("the button is drawn");

    // Act
    window.simulate_mouse_move(button.center(), None, Modifiers::none());
    window.executor().advance_clock(Duration::from_secs(1));
    window.run_until_parked();

    // Assert
    let tooltip = window.debug_bounds("tooltip").expect("the tooltip shows");
    let size = window.update(|drawn, _| drawn.viewport_size());
    assert!(tooltip.size.width > button.size.width);
    assert!(tooltip.right() <= size.width && tooltip.left() >= px(0.0), "{tooltip:?} in {size:?}");
    assert!(tooltip.bottom() < button.top() && tooltip.top() >= px(0.0), "{tooltip:?} above {button:?}");
}
