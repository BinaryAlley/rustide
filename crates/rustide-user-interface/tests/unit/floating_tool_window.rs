//! Unit tests for how the window of a floating group opens where floating groups are panels inside the main window.

use gpui::{Bounds, TestAppContext, WindowBounds, WindowDecorations, WindowKind, point, px, size};
use rustide_theme::Theme;

use super::undocked_window_options;
use crate::FloatingWindowSize;

/// Covers DOCK-071: the window is a proper one of the desktop, without a frame from there, at least as large as a panel.
#[test]
fn undocked_window_options_when_called_should_ask_for_a_window_beside_the_main_one() {
    // Arrange
    let context = TestAppContext::single();
    let metrics = Theme::dark().metrics;

    for is_in_front in [true, false] {
        // Act
        let options = context.read(|app| undocked_window_options(FloatingWindowSize { width: 640.0, height: 480.0 }, is_in_front, &metrics, app));

        // Assert
        assert_eq!(options.kind, WindowKind::Normal, "it would be kept above the main window, without an entry in the taskbar");
        assert_eq!(options.window_decorations, Some(WindowDecorations::Client));
        assert!(options.titlebar.is_none() && options.is_resizable && options.is_movable && options.is_minimizable);
        assert_eq!(options.window_bounds, Some(WindowBounds::Windowed(Bounds::new(point(px(0.0), px(0.0)), size(px(640.0), px(480.0))))));
        assert_eq!((options.focus, options.app_id.is_some()), (is_in_front, true), "without a name, Wayland brings no window forward");
        let least = options.window_min_size.expect("there is a smallest size");
        assert_eq!(least, size(px(metrics.floating_panel_smallest_width.get()), px(metrics.slid_out_smallest_size.get())));
    }
}
