//! Integration tests for a [`ColumnList`] whose columns the user moves by dragging their headings (LISTCOL-002 to LISTCOL-009, LISTCOL-012).

use std::{cell::RefCell, rc::Rc};

use gpui::{Entity, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext, point, px};
use rustide_user_interface::{ColumnArrangement, ColumnList, ColumnListEvent, Setting, SettingsRegistry, follow_column_setting};
use serde_json::{Value, json};

use crate::column_list_columns::{Lines, arrange, drag, open_with};

/// Everything that a list told its owner.
type Told = Rc<RefCell<Vec<ColumnListEvent<usize>>>>;

/// The middle of the heading of `size`, which stands from 240 to 320.
const SIZE: f32 = 280.0;

/// The middle of the heading of `age`, which stands from 320 to 400.
const AGE: f32 = 360.0;

/// Returns the point in the headings that is `left` from the left edge.
fn heading_at(left: f32) -> Point<Pixels> {
    point(px(left), px(10.0))
}

/// Returns what `list` tells its owner from now on.
fn listen(list: &Entity<ColumnList<Lines>>, window: &mut VisualTestContext) -> Told {
    let told = Told::default();
    let events = Rc::clone(&told);
    window.update(|_, app| app.subscribe(list, move |_, event: &ColumnListEvent<usize>, _| events.borrow_mut().push(*event)).detach());
    told
}

/// Returns the ids of the columns as the state lists them.
fn order(list: &Entity<ColumnList<Lines>>, window: &mut VisualTestContext) -> Vec<String> {
    let state = window.update(|_, app| list.read(app).columns_state());
    let columns = state.as_array().cloned().unwrap_or_default();
    columns.iter().filter_map(|column| column.get("column").and_then(Value::as_str)).map(str::to_owned).collect()
}

/// Returns the ids of the columns from left to right as `part` of them is drawn: `heading` or `row-0`.
fn drawn_order(part: &str, window: &mut VisualTestContext) -> Vec<&'static str> {
    let mut drawn: Vec<(Pixels, &'static str)> = ["name", "size", "age"]
        .into_iter()
        .filter_map(|id| Some((window.debug_bounds(Box::leak(format!("lines-{part}-{id}").into_boxed_str()))?.left(), id)))
        .collect();
    drawn.sort_by(|(left, _), (right, _)| f32::from(*left).total_cmp(&f32::from(*right)));
    drawn.into_iter().map(|(_, id)| id).collect()
}

/// Presses the left button at `from` and moves the pointer to `to` without releasing it.
fn begin_drag(window: &mut VisualTestContext, from: f32, to: f32) {
    window.simulate_mouse_down(heading_at(from), MouseButton::Left, Modifiers::none());
    window.run_until_parked();
    window.simulate_mouse_move(heading_at(to), MouseButton::Left, Modifiers::none());
    window.run_until_parked();
}

/// Covers LISTCOL-002: a column lands before the heading whose left half the pointer is over and after the one whose right half it is over, with its cells, and
/// the owner is told once.
#[test]
fn heading_when_dragged_should_move_its_column() {
    let cases = [
        (AGE, 250.0, ["name", "age", "size"]),
        (AGE, 50.0, ["age", "name", "size"]),
        (AGE, 200.0, ["name", "age", "size"]),
        (SIZE, 390.0, ["name", "age", "size"]),
        (100.0, 300.0, ["size", "name", "age"]),
        (100.0, 900.0, ["size", "age", "name"]),
    ];
    for (from, to, expected) in cases {
        // Arrange
        let mut context = TestAppContext::single();
        let (list, window) = open_with(&mut context, true, ColumnList::with_sortable_headings);
        let told = listen(&list, window);

        // Act
        drag(window, heading_at(from), to - from);

        // Assert
        assert_eq!(order(&list, window), expected, "{from} to {to}");
        assert_eq!([drawn_order("heading", window), drawn_order("row-0", window)], [expected.to_vec(), expected.to_vec()], "{from} to {to}");
        assert_eq!(told.take(), [ColumnListEvent::ColumnMoved], "{from} to {to}");
        let rows = window.update(|_, app| list.read(app).rows_state(app));
        assert_eq!(rows.get(0), Some(&json!({ "name": "Cart.cs", "size": "12", "age": "3" })));
    }
}

/// Covers LISTCOL-010: a list that follows a setting is arranged as it says from the beginning and when it changes, and what the user drags goes into it,
/// until the owner gives the subscriptions up.
#[test]
fn follow_column_setting_when_either_side_changes_should_change_the_other() {
    // Arrange
    let setting = Setting { name: "lines.columns", default: ColumnArrangement::DEFAULT, description: "The columns." };
    let ordered = |names: [&str; 3]| serde_json::from_value::<ColumnArrangement>(json!({ "order": names })).expect("it is an arrangement");
    let mut context = TestAppContext::single();
    let (list, window) = open_with(&mut context, false, ColumnList::with_sortable_headings);

    // Act
    let subscriptions = window.update(|_, app| {
        SettingsRegistry::register(app, &setting).expect("the setting is new");
        SettingsRegistry::set(app, &setting, ordered(["name", "age", "size"]));
        follow_column_setting(&list, setting.clone(), app)
    });
    window.run_until_parked();
    let at_first = order(&list, window);
    window.update(|_, app| SettingsRegistry::set(app, &setting, ordered(["size", "age", "name"])));
    window.run_until_parked();
    let after_a_change = order(&list, window);
    let target = window.debug_bounds("lines-heading-size").expect("the first heading is drawn").left() + px(5.0);
    let start = window.debug_bounds("lines-heading-name").expect("the last heading is drawn").center();
    drag(window, start, f32::from(target - start.x));
    let kept = window.update(|_, app| SettingsRegistry::get(app, &setting));
    drop(subscriptions);
    window.update(|_, app| SettingsRegistry::set(app, &setting, ColumnArrangement::default()));
    window.run_until_parked();

    // Assert
    assert_eq!((at_first, after_a_change), (["name", "age", "size"].map(str::to_owned).to_vec(), ["size", "age", "name"].map(str::to_owned).to_vec()));
    assert_eq!(kept, ordered(["name", "size", "age"]));
    assert_eq!(order(&list, window), ["name", "size", "age"]);
}

/// Covers LISTCOL-004: a press that hardly moves is a click, and a drag that ends where its column stands changes nothing and does not sort.
#[test]
fn heading_when_the_column_stays_in_its_place_should_sort_only_without_a_drag() {
    for (distance, expected) in [(0.0, vec![ColumnListEvent::HeadingClicked("size")]), (2.0, vec![ColumnListEvent::HeadingClicked("size")]), (20.0, vec![])] {
        // Arrange
        let mut context = TestAppContext::single();
        let (list, window) = open_with(&mut context, true, ColumnList::with_sortable_headings);
        let told = listen(&list, window);

        // Act
        drag(window, heading_at(SIZE), distance);

        // Assert
        assert_eq!((told.take(), order(&list, window)), (expected, ["name", "size", "age"].map(str::to_owned).to_vec()), "{distance}");
    }
}

/// Covers LISTCOL-003: a mark stands where the column would land, and only while it would land in another place.
#[test]
fn heading_when_dragged_should_show_where_its_column_lands() {
    for (to, expected) in [(250.0, Some(240.0)), (50.0, Some(0.0)), (300.0, None), (390.0, None)] {
        // Arrange
        let mut context = TestAppContext::single();
        let (_list, window) = open_with(&mut context, true, |list| list);

        // Act
        begin_drag(window, AGE, to);

        // Assert
        let mark = window.debug_bounds("lines-landing-mark");
        assert_eq!(mark.map(|bounds| bounds.left().round()), expected.map(px), "{to}");
        window.simulate_mouse_up(heading_at(to), MouseButton::Left, Modifiers::none());
        window.run_until_parked();
        assert!(window.debug_bounds("lines-landing-mark").is_none(), "{to}");
    }
}

/// Covers LISTCOL-003: beyond the last heading the mark stands at the end of it.
#[test]
fn heading_when_dragged_behind_the_last_one_should_show_the_mark_at_the_end() {
    // Arrange
    let mut context = TestAppContext::single();
    let (_list, window) = open_with(&mut context, true, |list| list);

    // Act
    begin_drag(window, SIZE, 395.0);

    // Assert
    let [mark, last] = ["lines-landing-mark", "lines-heading-age"].map(|name| window.debug_bounds(name).expect("it is drawn"));
    assert!(mark.left() > last.center().x && mark.right() <= last.right(), "{mark:?} in {last:?}");
}

/// Covers LISTCOL-005 and DOCK-059: Esc gives the drag up. Moving on and releasing the button, also on the heading itself, neither moves nor sorts.
#[test]
fn heading_when_escape_is_pressed_during_the_drag_should_stay() {
    for released_at in [250.0, AGE] {
        // Arrange
        let mut context = TestAppContext::single();
        let (list, window) = open_with(&mut context, true, ColumnList::with_sortable_headings);
        let told = listen(&list, window);
        begin_drag(window, AGE, 250.0);

        // Act
        window.simulate_keystrokes("escape");
        window.run_until_parked();
        let mark = window.debug_bounds("lines-landing-mark");
        window.simulate_mouse_move(heading_at(released_at), MouseButton::Left, Modifiers::none());
        window.simulate_mouse_up(heading_at(released_at), MouseButton::Left, Modifiers::none());
        window.run_until_parked();

        // Assert
        assert_eq!((mark, told.take(), order(&list, window)), (None, Vec::new(), ["name", "size", "age"].map(str::to_owned).to_vec()));
        window.simulate_click(heading_at(AGE), Modifiers::none());
        assert_eq!(told.take(), [ColumnListEvent::HeadingClicked("age")], "the next click is one again");
    }
}

/// Covers the edge case of a button that is released outside of the window: the drag is given up.
#[test]
fn heading_when_the_button_is_no_longer_pressed_should_stay() {
    // Arrange
    let mut context = TestAppContext::single();
    let (list, window) = open_with(&mut context, true, |list| list);
    let told = listen(&list, window);
    begin_drag(window, AGE, 250.0);

    // Act
    window.simulate_mouse_move(heading_at(245.0), None, Modifiers::none());
    window.simulate_mouse_up(heading_at(245.0), MouseButton::Left, Modifiers::none());
    window.run_until_parked();

    // Assert
    assert_eq!((told.take(), order(&list, window)), (Vec::new(), ["name", "size", "age"].map(str::to_owned).to_vec()));
}

/// Covers LISTCOL-002: the headings of a list whose columns are not for the user to arrange stay.
#[test]
fn heading_when_the_list_has_no_arrangement_should_stay() {
    // Arrange
    let mut context = TestAppContext::single();
    let (list, window) = open_with(&mut context, false, |list| list);
    let told = listen(&list, window);

    // Act
    drag(window, heading_at(AGE), -110.0);

    // Assert
    assert_eq!((told.take(), order(&list, window)), (Vec::new(), ["name", "size", "age"].map(str::to_owned).to_vec()));
}

/// Covers LISTCOL-006 and LISTCOL-008: the column that takes the rest does so in its new place, and locked widths do not lock the order.
#[test]
fn heading_when_the_widths_are_locked_should_move_and_the_rest_stay_the_rest() {
    // Arrange
    let mut context = TestAppContext::single();
    let (list, window) = open_with(&mut context, true, |list| list);
    arrange(&list, ColumnArrangement::DEFAULT.with_toggled_lock(), window);

    // Act
    drag(window, heading_at(100.0), 800.0);

    // Assert
    let places = ["lines-heading-size", "lines-heading-age", "lines-heading-name"].map(|name| {
        let bounds = window.debug_bounds(name).expect("it is drawn");
        (bounds.left().round(), bounds.size.width.round())
    });
    assert_eq!(places, [(px(0.0), px(80.0)), (px(80.0), px(80.0)), (px(160.0), px(240.0))]);
}

/// Covers LISTCOL-007: a hidden column keeps its place while others move.
#[test]
fn heading_when_a_column_is_hidden_should_leave_that_one_in_its_place() {
    // Arrange
    let mut context = TestAppContext::single();
    let (list, window) = open_with(&mut context, true, |list| list);
    arrange(&list, ColumnArrangement::DEFAULT.with_toggled("size"), window);

    // Act
    drag(window, heading_at(AGE), -350.0);
    let while_hidden = order(&list, window);
    let kept = window.update(|_, app| list.read(app).arrangement().cloned()).expect("the list has an arrangement");
    arrange(&list, kept.with_toggled("size"), window);

    // Assert
    assert_eq!((while_hidden, order(&list, window)), (vec!["age".to_owned(), "name".to_owned()], ["age", "name", "size"].map(str::to_owned).to_vec()));
}

/// Covers LISTCOL-009: the first column of a list with a strip for groups stays, and no other lands before it.
#[test]
fn heading_when_the_list_has_groups_should_leave_the_first_column_in_its_place() {
    for (from, to, expected) in [
        (100.0, 390.0, ["name", "size", "age"]),
        (AGE, 10.0, ["name", "age", "size"]),
        (SIZE, 10.0, ["name", "size", "age"]),
        (SIZE, 390.0, ["name", "age", "size"]),
    ] {
        // Arrange
        let mut context = TestAppContext::single();
        let (list, window) = open_with(&mut context, true, ColumnList::with_groups);

        // Act
        drag(window, heading_at(from), to - from);

        // Assert
        assert_eq!(order(&list, window), expected, "{from} to {to}");
    }
}

/// Covers LISTCOL-012: the widths are those of the columns shown, and the one that takes the rest has none until it is dragged.
#[test]
fn column_widths_state_when_a_column_is_hidden_should_have_the_others() {
    // Arrange
    let mut context = TestAppContext::single();
    let (list, window) = open_with(&mut context, true, |list| list);
    drag(window, point(px(320.0), px(10.0)), 30.0);
    let kept = window.update(|_, app| list.read(app).arrangement().cloned()).expect("the list has an arrangement");

    // Act
    arrange(&list, kept.with_toggled("age"), window);
    let dragged = window.update(|_, app| list.read(app).column_widths_state(app));
    arrange(&list, ColumnArrangement::DEFAULT, window);
    let at_first = window.update(|_, app| list.read(app).column_widths_state(app));

    // Assert
    assert_eq!((dragged, at_first), (json!({ "name": 240, "size": 110 }), json!({ "name": null, "size": 80, "age": 80 })));
}
