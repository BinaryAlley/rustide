//! Integration tests for sorting a [`ColumnList`] by a column (FINDFILES-090, ERRORLIST-016): what the headings show and tell, and the order of the items.
//!
//! What the tests had to settle: [`ColumnSorting`], [`SortDirection`] and [`SortValue`], that a list has headings to click only once its owner asks for it,
//! and that the triangle has the debug selectors of [`triangles`]. The owner sorts its rows itself, because only it knows which of them are groups.

use std::{cell::RefCell, rc::Rc};

use gpui::{Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext, point, px};
use rustide_user_interface::{ColumnArrangement, ColumnList, ColumnListEvent, ColumnSorting, SortDirection, SortValue};

use crate::column_list_columns::{Lines, arrange, drag, open_with};

/// Everything that a list told its owner.
type Told = Rc<RefCell<Vec<ColumnListEvent<usize>>>>;

/// Returns what `list` tells its owner from now on.
fn listen(list: &Entity<ColumnList<Lines>>, window: &mut VisualTestContext) -> Told {
    let told = Told::default();
    let events = Rc::clone(&told);
    window.update(|_, app| app.subscribe(list, move |_, event: &ColumnListEvent<usize>, _| events.borrow_mut().push(*event)).detach());
    told
}

/// Shows that `list` is sorted by `sorting`.
fn set_sorting(list: &Entity<ColumnList<Lines>>, sorting: Option<ColumnSorting>, window: &mut VisualTestContext) {
    window.update(|_, app| list.update(app, |shown, list_context| shown.set_sorting(sorting, list_context)));
    window.run_until_parked();
}

/// Returns the triangles that are drawn, each as its column and its direction.
fn triangles(window: &mut VisualTestContext) -> Vec<&'static str> {
    let all = ["name-sorted-up", "name-sorted-down", "size-sorted-up", "size-sorted-down", "age-sorted-up", "age-sorted-down"];
    all.into_iter().filter(|triangle| window.debug_bounds(Box::leak(format!("lines-heading-{triangle}").into_boxed_str())).is_some()).collect()
}

/// Covers FINDFILES-090 and ERRORLIST-016: clicks on the same heading sort upwards, downwards and not at all, and one on another heading begins upwards.
#[test]
fn after_click_when_called_should_return_the_next_sorting() {
    let by = |column, direction| Some(ColumnSorting { column, direction });
    let cases = [
        (None, "size", by("size", SortDirection::Up)),
        (by("size", SortDirection::Up), "size", by("size", SortDirection::Down)),
        (by("size", SortDirection::Down), "size", None),
        (by("size", SortDirection::Up), "age", by("age", SortDirection::Up)),
        (by("size", SortDirection::Down), "age", by("age", SortDirection::Up)),
    ];
    for (current, column, expected) in cases {
        // Act
        let next = ColumnSorting::after_click(current, column);

        // Assert
        assert_eq!(next, expected, "{current:?}, {column}");
    }
}

/// Covers FINDFILES-090 and ERRORLIST-016: texts are compared without regard to capitals, and equal ones keep their order, also downwards.
#[test]
fn sort_by_key_when_the_values_are_texts_should_ignore_capitals_and_keep_equal_ones_in_order() {
    let items = ["beta 1", "Alpha 2", "alpha 3", " 4", "BETA 5"];
    let cases =
        [(SortDirection::Up, [" 4", "Alpha 2", "alpha 3", "beta 1", "BETA 5"]), (SortDirection::Down, ["beta 1", "BETA 5", "Alpha 2", "alpha 3", " 4"])];
    for (direction, expected) in cases {
        // Arrange
        let mut sorted = items;

        // Act
        direction.sort_by_key(&mut sorted, |item| SortValue::Text(item.rsplit_once(' ').map_or(*item, |(text, _)| text)));

        // Assert
        assert_eq!(sorted, expected, "{direction:?}");
    }
}

/// Covers FINDFILES-090 and ERRORLIST-016: numbers are compared by their value, and equal ones keep their order, also downwards.
#[test]
fn sort_by_key_when_the_values_are_numbers_should_compare_them_by_value() {
    let items = [(10, 'a'), (9, 'b'), (u64::MAX, 'c'), (9, 'd'), (0, 'e'), (10, 'f')];
    for (direction, expected) in [(SortDirection::Up, "ebdafc"), (SortDirection::Down, "cafbde")] {
        // Arrange
        let mut sorted = items;

        // Act
        direction.sort_by_key(&mut sorted, |(number, _)| SortValue::Number(*number));

        // Assert
        assert_eq!(sorted.iter().map(|(_, name)| name).collect::<String>(), expected, "{direction:?}");
    }
}

/// Covers FINDFILES-090: no items, a single one and texts that differ only in capitals, also in other alphabets, stay as they are.
#[test]
fn sort_by_key_when_there_is_nothing_to_compare_should_change_nothing() {
    for items in [&[][..], &["only"], &["\u{c4}rger", "\u{e4}rger", "\u{c4}RGER"]] {
        // Arrange
        let mut sorted = items.to_vec();

        // Act
        SortDirection::Down.sort_by_key(&mut sorted, |item| SortValue::Text(item));

        // Assert
        assert_eq!(sorted, items);
    }
}

/// Covers FINDFILES-090 and AGENTS.md rule 22: a click on a heading tells the owner its column once, and changes nothing by itself.
#[test]
fn heading_when_clicked_should_tell_its_column_and_change_nothing() {
    // Arrange
    let mut context = TestAppContext::single();
    let (list, window) = open_with(&mut context, true, ColumnList::with_sortable_headings);
    let told = listen(&list, window);

    for (left, column) in [(100.0, "name"), (280.0, "size"), (280.0, "size"), (360.0, "age")] {
        // Act
        window.simulate_click(point(px(left), px(10.0)), Modifiers::none());
        window.run_until_parked();

        // Assert
        assert_eq!(told.take(), [ColumnListEvent::HeadingClicked(column)]);
        assert_eq!(triangles(window), Vec::<&str>::new(), "{column}");
    }
}

/// Covers FINDFILES-090: dragging the line between two headings and a right click on a heading do not sort, and neither does a click on a row.
#[test]
fn heading_when_its_line_is_dragged_or_it_is_right_clicked_should_not_sort() {
    // Arrange
    let mut context = TestAppContext::single();
    let (list, window) = open_with(&mut context, true, ColumnList::with_sortable_headings);
    let told = listen(&list, window);
    let heading = point(px(280.0), px(10.0));

    // Act
    drag(window, point(px(320.0), px(10.0)), 30.0);
    let after_dragging = told.take();
    window.simulate_mouse_down(heading, MouseButton::Right, Modifiers::none());
    window.simulate_mouse_up(heading, MouseButton::Right, Modifiers::none());
    let after_right_click = told.take();
    let row = window.debug_bounds("lines-row-0").expect("the row is drawn").center();
    window.simulate_click(row, Modifiers::none());
    let after_row = told.take();

    // Assert
    assert_eq!(after_dragging, [ColumnListEvent::WidthsChanged]);
    assert_eq!(after_right_click, [ColumnListEvent::ContextMenuRequested { key: None, position: heading }]);
    assert!(!after_row.iter().any(|event| matches!(event, ColumnListEvent::HeadingClicked(_))), "{after_row:?}");
}

/// Covers AGENTS.md rule 30: a list whose owner does not sort says nothing when a heading is clicked.
#[test]
fn heading_when_the_owner_does_not_sort_should_tell_nothing() {
    // Arrange
    let mut context = TestAppContext::single();
    let (list, window) = open_with(&mut context, true, |list| list);
    let told = listen(&list, window);

    // Act
    window.simulate_click(point(px(280.0), px(10.0)), Modifiers::none());
    window.run_until_parked();

    // Assert
    assert_eq!(told.take(), Vec::new());
}

/// Covers FINDFILES-090: the triangle stands behind the name in the heading of the sorted column, points as the sorting goes, and is there only once. The rows
/// stay as their owner gave them.
#[test]
fn set_sorting_when_called_should_show_one_triangle() {
    // Arrange
    let mut context = TestAppContext::single();
    let (list, window) = open_with(&mut context, true, ColumnList::with_sortable_headings);
    let rows = |drawn: &mut VisualTestContext| drawn.update(|_, app| list.read(app).rows_state(app));
    let before = rows(window);
    let cases = [
        (Some(ColumnSorting { column: "name", direction: SortDirection::Up }), vec!["name-sorted-up"]),
        (Some(ColumnSorting { column: "name", direction: SortDirection::Down }), vec!["name-sorted-down"]),
        (Some(ColumnSorting { column: "age", direction: SortDirection::Up }), vec!["age-sorted-up"]),
        (None, Vec::new()),
        (Some(ColumnSorting { column: "weight", direction: SortDirection::Up }), Vec::new()),
    ];

    for (sorting, expected) in cases {
        // Act
        set_sorting(&list, sorting, window);

        // Assert
        assert_eq!(triangles(window), expected, "{sorting:?}");
        assert_eq!(rows(window), before);
    }
    set_sorting(&list, Some(ColumnSorting { column: "size", direction: SortDirection::Up }), window);
    let [triangle, heading] = ["lines-heading-size-sorted-up", "lines-heading-size"].map(|name| window.debug_bounds(name).expect("it is drawn"));
    assert!(triangle.left() > heading.left() && triangle.right() <= heading.right(), "{triangle:?} in {heading:?}");
}

/// Covers FINDFILES-090: a hidden column shows no triangle, and has it again when it comes back.
#[test]
fn set_sorting_when_the_column_is_hidden_should_show_the_triangle_once_it_is_back() {
    // Arrange
    let mut context = TestAppContext::single();
    let (list, window) = open_with(&mut context, true, ColumnList::with_sortable_headings);
    set_sorting(&list, Some(ColumnSorting { column: "size", direction: SortDirection::Down }), window);

    // Act
    arrange(&list, ColumnArrangement::DEFAULT.with_toggled("size"), window);

    // Assert
    assert_eq!(triangles(window), Vec::<&str>::new());
    arrange(&list, ColumnArrangement::DEFAULT, window);
    assert_eq!(triangles(window), ["size-sorted-down"]);
}
