//! Integration tests for the columns, headings and sorting marks of [`TreeView`] (GITCHANGES-081).

use std::{cell::RefCell, rc::Rc};

use gpui::{Modifiers, TestAppContext};
use rustide_theme::LogicalPixels;
use rustide_user_interface::{RowExpansion, TreeColumn, TreeColumns, TreeRow, TreeView, TreeViewEvent};

/// Returns the two columns of the tests: Name and Path, the Path column 150 pixels after Name.
fn columns() -> TreeColumns {
    TreeColumns {
        first: TreeColumn { id: "name", heading: "Name" },
        second: TreeColumn { id: "path", heading: "Path" },
        first_width: LogicalPixels::new(150.0),
    }
}

/// Returns two rows, each with a second text in the Path column.
fn rows() -> Vec<TreeRow> {
    vec![
        TreeRow { expansion: RowExpansion::None, ..TreeRow::new(1, "Cart.cs", "file") }.with_second_text("Shop\\src"),
        TreeRow { expansion: RowExpansion::None, ..TreeRow::new(1, "Readme.md", "file") }.with_second_text("Shop"),
    ]
}

/// Covers GITCHANGES-081: a tree shown with columns draws its headings above the rows, the second text in a second column the configured width away,
/// reports clicks on a heading, and shows the arrow of the sort with its direction.
#[test]
fn tree_view_with_columns_should_draw_headings_the_second_text_and_report_heading_clicks() {
    // Arrange
    let mut context = TestAppContext::single();
    let (tree_view, window) = context.add_window_view(|_, _| TreeView::new().with_name("list").with_columns(columns()));
    let events = Rc::new(RefCell::new(Vec::new()));
    let recorded = Rc::clone(&events);
    window.update(|_, app| {
        app.subscribe(&tree_view, move |_, event: &TreeViewEvent, _| recorded.borrow_mut().push(*event)).detach();
        tree_view.update(app, |view, view_context| {
            view.set_rows(rows(), None, view_context);
            view.set_columns_shown(true, view_context);
            view.set_sorting(Some(("path", true)), view_context);
        });
    });
    window.run_until_parked();

    // Act
    let headings = window.debug_bounds("list-headings").expect("the headings are drawn");
    let name_heading = window.debug_bounds("list-heading-name").expect("the Name heading is drawn");
    let path_heading = window.debug_bounds("list-heading-path").expect("the Path heading is drawn");
    let first_row = window.debug_bounds("list-row-0").expect("the row is drawn");
    let first_name = window.debug_bounds("list-row-0-text").expect("the name is drawn");
    let first_path = window.debug_bounds("list-row-0-path").expect("the path is drawn");
    let sorted_up = window.debug_bounds("list-heading-path-sorted-up").is_some();
    window.simulate_click(name_heading.center(), Modifiers::none());
    window.run_until_parked();
    let clicked = events.borrow().clone();

    // Act: turn the sort around and see the arrow point down
    window.update(|_, app| tree_view.update(app, |view, view_context| view.set_sorting(Some(("name", false)), view_context)));
    window.run_until_parked();
    let sorted_down = window.debug_bounds("list-heading-name-sorted-down").is_some();
    let sorted_up_after = window.debug_bounds("list-heading-name-sorted-up").is_some();

    // Act: hide the columns
    window.update(|_, app| tree_view.update(app, |view, view_context| view.set_columns_shown(false, view_context)));
    window.run_until_parked();
    let hidden =
        (window.debug_bounds("list-headings").is_some(), window.debug_bounds("list-row-0-text").is_some(), window.debug_bounds("list-row-0-path").is_some());

    // Assert
    assert!(headings.bottom() <= first_row.top() + gpui::px(1.0), "the headings stand above the rows: {headings:?}, {first_row:?}");
    assert!((path_heading.left() - name_heading.left()).abs() == gpui::px(150.0), "the Path heading is 150 px after Name: {name_heading:?}, {path_heading:?}");
    assert!((first_path.left() - first_name.left()).abs() == gpui::px(150.0), "the Path text is 150 px after Name: {first_name:?}, {first_path:?}");
    assert!(sorted_up, "the arrow points up for ascending order");
    assert_eq!(clicked, [TreeViewEvent::HeadingClicked("name")], "a click on a heading tells which one");
    assert!(sorted_down && !sorted_up_after, "the arrow points down for descending order");
    assert_eq!(hidden, (false, true, false), "without the columns the headings and the second column are gone, and the name stays");
}
