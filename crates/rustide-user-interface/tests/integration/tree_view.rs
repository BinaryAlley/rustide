//! Integration tests for [`TreeView`], drawn in a headless window.

use std::{cell::RefCell, rc::Rc};

use gpui::{Modifiers, MouseButton, TestAppContext, point, px};
use rustide_theme::Theme;
use rustide_user_interface::{RowExpansion, TreeRow, TreeView, TreeViewEvent};

/// Returns `count` rows at alternating depths.
fn rows(count: usize) -> Vec<TreeRow> {
    (0..count)
        .map(|index| TreeRow {
            depth: index % 3,
            text: format!("Row {index}").into(),
            icon: "file",
            expansion: if index % 2 == 0 { RowExpansion::Collapsed } else { RowExpansion::Expanded },
            is_bold: index == 0,
        })
        .collect()
}

/// Returns the vertical middle of row `index`, in window coordinates, when the list is not scrolled.
fn row_middle(index: u16) -> gpui::Pixels {
    let height = Theme::dark().metrics.tree_row_height.get();
    px(f32::from(index).mul_add(height, height / 2.0))
}

#[test]
fn render_when_rows_are_clicked_should_report_which_row_and_how() {
    // Arrange
    let mut context = TestAppContext::single();
    let (tree_view, window) = context.add_window_view(|_, _| TreeView::new());
    let events = Rc::new(RefCell::new(Vec::new()));
    let recorded = Rc::clone(&events);
    window.update(|_, app| {
        app.subscribe(&tree_view, move |_, event: &TreeViewEvent, _| recorded.borrow_mut().push(*event)).detach();
        tree_view.update(app, |view, view_context| view.set_rows(rows(10_000), Some(3), view_context));
    });
    window.run_until_parked();

    // Act
    window.simulate_click(point(px(120.0), row_middle(2)), Modifiers::none());
    window.simulate_mouse_down(point(px(120.0), row_middle(4)), MouseButton::Right, Modifiers::none());
    window.simulate_click(point(px(10.0), row_middle(0)), Modifiers::none());
    window.run_until_parked();

    // Assert
    let events = events.borrow();
    assert!(events.contains(&TreeViewEvent::Selected(2)), "events: {events:?}");
    assert!(events.iter().any(|event| matches!(event, TreeViewEvent::ContextMenuRequested { index: 4, .. })), "events: {events:?}");
    assert!(events.contains(&TreeViewEvent::Toggled(0)), "events: {events:?}");
}

#[test]
fn set_rows_when_selection_is_out_of_range_should_select_nothing_and_still_draw() {
    // Arrange
    let mut context = TestAppContext::single();
    let (tree_view, window) = context.add_window_view(|_, _| TreeView::new());

    // Act
    window.update(|_, app| {
        tree_view.update(app, |view, view_context| {
            view.set_rows(rows(50), Some(500), view_context);
            view.set_context_row(Some(7), view_context);
            view.set_selected(Some(60), view_context);
            view.scroll_to_row(40);
        });
    });
    window.run_until_parked();

    // Assert
    let description = window.update(|_, app| format!("{:?}", tree_view.read(app)));
    assert!(description.contains("selected: None"), "view: {description}");
    assert!(description.contains("context_row: Some(7)"), "view: {description}");
}
