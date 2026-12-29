//! Integration tests for [`TreeNameField`], the field in which a [`TreeView`] has the name of a row edited (FILEOP-070, FILEOP-073, FILEOP-084).

use std::{cell::Cell, rc::Rc};

use gpui::{AppContext as _, Entity, Focusable as _, Modifiers, TestAppContext, VisualTestContext, point, px, size};
use rustide_theme::Theme;
use rustide_user_interface::{ActiveTheme, TextField, TreeNameField, TreeRow, TreeView, dialog_text_field_style, text_width};

/// The row whose name is edited in these tests.
const EDITED_ROW: usize = 2;

/// Returns a window with a tree of `count` rows, the field for the name of [`EDITED_ROW`], which has the focus and shows `message`, and how often the mouse was
/// pressed outside of it.
fn tree_with_field<'context>(
    context: &'context mut TestAppContext,
    count: usize,
    message: Option<&'static str>,
) -> (Entity<TreeView>, Entity<TextField>, Rc<Cell<usize>>, &'context mut VisualTestContext) {
    context.update(|app| app.set_global(ActiveTheme(Theme::dark())));
    let (tree_view, window) = context.add_window_view(|_, _| TreeView::new());
    window.simulate_resize(size(px(400.0), px(200.0)));
    let presses = Rc::new(Cell::new(0));
    let counted = Rc::clone(&presses);
    let field = window.update(|opened, app| {
        let style = dialog_text_field_style(app);
        let field = app.new(|field_context| TextField::new("Row 2", style, field_context).keeping_focus());
        let on_press_outside = Rc::new(move |_: &mut gpui::App| counted.set(counted.get() + 1));
        let name_field = TreeNameField { row: EDITED_ROW, field: field.clone(), message: message.map(Into::into), on_press_outside };
        tree_view.update(app, |view, view_context| {
            view.set_rows((0..count).map(|index| TreeRow::new(0, format!("Row {index}"), "file")).collect(), None, view_context);
            view.set_name_field(Some(name_field), view_context);
        });
        let focus_handle = field.focus_handle(app);
        opened.focus(&focus_handle, app);
        field
    });
    window.run_until_parked();
    (tree_view, field, presses, window)
}

/// Returns whether `field` has the focus in `window`.
fn has_focus(field: &Entity<TextField>, window: &mut VisualTestContext) -> bool {
    window.update(|drawn, app| field.focus_handle(app).is_focused(drawn))
}

/// Covers FILEOP-070 and FILEOP-073: the field stands in its row in the place of the name, with the message below it, and both go when the owner takes them
/// away.
#[test]
fn set_name_field_when_a_row_is_edited_should_show_the_field_in_the_place_of_its_name() {
    // Arrange
    let mut context = TestAppContext::single();

    // Act
    let (tree_view, _field, _presses, window) = tree_with_field(&mut context, 5, Some("Enter a name."));
    let drawn = ["tree-row-2", "tree-name-field", "tree-name-field-message"].map(|selector| window.debug_bounds(selector));
    let is_name_drawn = ["tree-row-1-text", "tree-row-2-text"].map(|selector| window.debug_bounds(selector).is_some());
    window.update(|_, app| tree_view.update(app, |view, view_context| view.set_name_field(None, view_context)));
    window.run_until_parked();

    // Assert
    let [Some(row), Some(field), Some(message)] = drawn else { panic!("everything is drawn: {drawn:?}") };
    assert!(row.contains(&field.center()) && field.size.height <= row.size.height, "{field:?} in {row:?}");
    assert!(message.top() >= field.center().y, "{message:?} below {field:?}");
    assert_eq!(is_name_drawn, [true, false]);
    assert_eq!((window.debug_bounds("tree-name-field"), window.debug_bounds("tree-row-2-text").is_some()), (None, true));
}

/// Covers FILEOP-070: the name in the field begins where the name in the row begins, and the frame of the field stands around it.
#[test]
fn set_name_field_when_a_row_is_edited_should_leave_the_name_where_it_was() {
    // Arrange
    let mut context = TestAppContext::single();
    let (tree_view, _field, _presses, window) = tree_with_field(&mut context, 5, None);
    let inset = px(Theme::dark().metrics.tree_name_field_text_inset.get());

    // Act
    let frame = window.debug_bounds("tree-name-field").expect("the field is drawn");
    window.update(|_, app| tree_view.update(app, |view, view_context| view.set_name_field(None, view_context)));
    window.run_until_parked();
    let name = window.debug_bounds("tree-row-2-text").expect("the name is drawn");
    let text = window.update(|drawn, _| text_width(drawn, &Theme::dark(), "Row 2")).ceil();

    // Assert
    let border = px(1.0);
    assert_eq!(frame.left() + border + inset, name.left(), "{frame:?} around {name:?}");
    assert_eq!(frame.right() - name.left(), text + px(7.0), "{frame:?} around {name:?}");
}

/// Covers FILEOP-070: the field begins at the upper edge of the row, over the frame that the selected row keeps, and leaves some of the row free below it.
#[test]
fn set_name_field_when_the_edited_row_is_selected_should_stand_at_the_top_of_the_row_and_keep_its_frame() {
    // Arrange
    let mut context = TestAppContext::single();
    let (tree_view, _field, _presses, window) = tree_with_field(&mut context, 5, None);

    // Act
    window.update(|_, app| tree_view.update(app, |view, view_context| view.set_selected(Some(EDITED_ROW), view_context)));
    window.run_until_parked();

    // Assert
    let row = window.debug_bounds("tree-row-2").expect("the row is drawn");
    let field = window.debug_bounds("tree-name-field").expect("the field is drawn");
    assert_eq!(window.debug_bounds("tree-row-2-frame"), Some(row), "the frame of the row stays, around all of it");
    assert_eq!(field.top(), row.top());
    assert!(field.bottom() < row.bottom(), "{field:?} in {row:?}");
}

/// Covers FILEOP-070: the field is as wide as its text needs, and at the edge of the tree it is cut off without its right frame.
#[test]
fn set_text_when_the_name_is_longer_than_the_tree_is_wide_should_end_the_field_behind_the_edge() {
    // Arrange
    let mut context = TestAppContext::single();
    let (_tree_view, field, _presses, window) = tree_with_field(&mut context, 5, None);
    let widths = ["", "R", "Row"].map(|text| {
        window.update(|_, app| field.update(app, |edited, field_context| edited.set_text(text, field_context)));
        window.run_until_parked();
        window.debug_bounds("tree-name-field").map(|bounds| bounds.size.width)
    });

    // Act
    window.update(|_, app| field.update(app, |edited, field_context| edited.set_text(&"Long".repeat(100), field_context)));
    window.run_until_parked();

    // Assert
    let row = window.debug_bounds("tree-row-2").expect("the row is drawn");
    let cut = window.debug_bounds("tree-name-field").expect("the field is drawn");
    assert!(widths.is_sorted_by(|before, after| before < after), "it grows with every letter: {widths:?}");
    assert_eq!(cut.right(), row.right() + px(1.0), "only its frame is behind the edge");
}

/// Covers FILEOP-084: while its row is out of view the field has the focus and takes what is typed, without being seen.
#[test]
fn render_when_the_edited_row_is_out_of_view_should_keep_the_focus_and_the_keys_of_the_field() {
    // Arrange
    let mut context = TestAppContext::single();
    let (tree_view, field, _presses, window) = tree_with_field(&mut context, 200, None);

    // Act
    window.update(|_, app| {
        tree_view.update(app, |view, view_context| {
            view.scroll_to_row(150);
            view_context.notify();
        });
    });
    window.run_until_parked();
    let is_seen = window.debug_bounds("tree-name-field").is_some();
    window.simulate_input("x");
    window.run_until_parked();

    // Assert
    assert!(!is_seen);
    assert!(has_focus(&field, window));
    assert!(window.update(|_, app| field.read(app).text().contains('x')));
}

/// Covers FILEOP-072: a press outside of the field is reported, also while its row is out of view, and one in it is not.
#[test]
fn simulate_click_when_the_mouse_is_pressed_should_report_only_presses_outside_of_the_field() {
    // Arrange
    let mut context = TestAppContext::single();
    let (tree_view, _field, presses, window) = tree_with_field(&mut context, 200, None);
    let inside = window.debug_bounds("tree-name-field").expect("the field is drawn").center();
    let outside = point(px(200.0), px(5.0));

    // Act
    window.simulate_click(inside, Modifiers::none());
    let after_inside = presses.get();
    window.simulate_click(outside, Modifiers::none());
    let after_outside = presses.get();
    window.update(|_, app| {
        tree_view.update(app, |view, view_context| {
            view.scroll_to_row(150);
            view_context.notify();
        });
    });
    window.run_until_parked();
    window.simulate_click(outside, Modifiers::none());

    // Assert
    assert_eq!((after_inside, after_outside, presses.get()), (0, 1, 2));
}
