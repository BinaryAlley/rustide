//! Integration tests for a [`ColumnList`] whose cells have a check box or an explanation (DEBUGRUN-064, THEMEDARK-641, REFS-009).

use std::{cell::RefCell, rc::Rc, time::Duration};

use gpui::{Modifiers, MouseButton, TestAppContext, px};
use rustide_theme::Theme;
use rustide_user_interface::{CheckState, ColumnListContent, ColumnListEvent, ColumnListLook, ColumnWidth, ListCell, ListColumn};

use crate::column_list_columns::{Lines, open_with};

/// Returns a list of one column, whose rows have the cells that `cells` returns.
fn content(cells: fn(&Lines, usize) -> Vec<ListCell>) -> ColumnListContent<Lines> {
    ColumnListContent {
        columns: vec![ListColumn { id: "name", heading: "Name", width: ColumnWidth::Rest, has_tooltip: false }],
        cells,
        full_text: |_, _, _| None,
    }
}

/// Covers THEMEDARK-641: the box of a row shows whether the row is checked, only partly or not at all, stands before the text, and a cell without one has
/// none.
#[test]
fn cell_when_it_has_a_check_box_should_show_its_state_before_the_text() {
    let checked_and_not: fn(&Lines, usize) -> Vec<ListCell> =
        |_, position| vec![ListCell::text("Cart").with_check(if position == 0 { CheckState::Checked } else { CheckState::Unchecked })];
    let mixed_and_none: fn(&Lines, usize) -> Vec<ListCell> =
        |_, position| vec![if position == 0 { ListCell::text("Cart").with_check(CheckState::Mixed) } else { ListCell::text("Cart") }];
    // For each of the two rows: whether there is a box, the mark of a checked one and the square of a partly checked one.
    for (cells, expected) in [(checked_and_not, [[true, true, false], [true, false, false]]), (mixed_and_none, [[true, false, true], [false, false, false]])] {
        // Arrange
        let mut context = TestAppContext::single();
        let (list, window) = open_with(&mut context, false, |list| list);

        // Act
        window.update(|_, app| list.update(app, |shown, list_context| shown.set_content(content(cells), ColumnListLook::Table, list_context)));
        window.run_until_parked();

        // Assert
        let drawn = [
            ["lines-row-0-check", "lines-row-0-check-check", "lines-row-0-check-some"],
            ["lines-row-1-check", "lines-row-1-check-check", "lines-row-1-check-some"],
        ]
        .map(|names| names.map(|name| window.debug_bounds(name).is_some()));
        assert_eq!(drawn, expected);
        let [check_box, text] = ["lines-row-0-check", "lines-row-0-name-text"].map(|name| window.debug_bounds(name).expect("it is drawn"));
        let metrics = Theme::dark().metrics;
        assert_eq!(check_box.size.width, px(metrics.list_check_box_size.get()));
        assert_eq!((text.left() - check_box.right()).round(), px(metrics.list_check_box_gap.get()));
    }
}

/// Covers DEBUGRUN-064: a click on the box tells the owner that, and the row is neither selected nor opened by it, also with a second click right after.
#[test]
fn check_box_when_clicked_should_tell_only_that() {
    // Arrange
    let mut context = TestAppContext::single();
    let (list, window) = open_with(&mut context, false, |list| list);
    let cells: fn(&Lines, usize) -> Vec<ListCell> = |_, _| vec![ListCell::text("Cart").with_check(CheckState::Unchecked)];
    window.update(|_, app| list.update(app, |shown, list_context| shown.set_content(content(cells), ColumnListLook::Table, list_context)));
    window.run_until_parked();
    let told = Rc::new(RefCell::new(Vec::new()));
    let events = Rc::clone(&told);
    window.update(|_, app| app.subscribe(&list, move |_, event: &ColumnListEvent<usize>, _| events.borrow_mut().push(*event)).detach());

    // Act
    let place = window.debug_bounds("lines-row-1-check").expect("the box is drawn").center();
    for _ in 0..2 {
        window.simulate_mouse_down(place, MouseButton::Left, Modifiers::none());
        window.simulate_mouse_up(place, MouseButton::Left, Modifiers::none());
    }
    window.run_until_parked();

    // Assert
    assert_eq!(told.take(), [ColumnListEvent::CheckClicked(1), ColumnListEvent::CheckClicked(1)]);
}

/// Covers REFS-009: a cell with an explanation shows it as its tooltip although its text fits, and one without has none.
#[test]
fn cell_when_it_is_explained_should_have_the_explanation_as_its_tooltip() {
    // Arrange
    let mut context = TestAppContext::single();
    let (list, window) = open_with(&mut context, false, |list| list);
    let cells: fn(&Lines, usize) -> Vec<ListCell> = |_, position| {
        let cell = ListCell::text("Cart");
        vec![if position == 0 { cell.explained("Another project needs it.") } else { cell }]
    };
    window.update(|_, app| list.update(app, |shown, list_context| shown.set_content(content(cells), ColumnListLook::Table, list_context)));
    window.run_until_parked();

    for (row, is_explained) in [("lines-row-0-name-text", true), ("lines-row-1-name-text", false)] {
        // Act
        let place = window.debug_bounds(row).expect("the text is drawn").center();
        window.simulate_mouse_move(place, None, Modifiers::none());
        window.executor().advance_clock(Duration::from_secs(1));
        window.run_until_parked();

        // Assert
        assert_eq!(window.debug_bounds("tooltip").is_some(), is_explained, "case: {row}");
    }
}

/// Covers MEMPROF-008: a number at the right of its column and a link can be explained too, and have no tooltip otherwise.
#[test]
fn cell_when_it_is_at_the_right_or_a_link_should_have_its_explanation_as_its_tooltip() {
    // Arrange
    let mut context = TestAppContext::single();
    let (list, window) = open_with(&mut context, false, |list| list);
    let cells: fn(&Lines, usize) -> Vec<ListCell> = |_, position| {
        let cell = ListCell::text("1.5 KB").aligned_right();
        vec![if position == 0 { cell.explained("1,536 bytes") } else { cell }]
    };
    let links: fn(&Lines, usize) -> Vec<ListCell> = |_, position| {
        let cell = ListCell::text("1.5 KB").aligned_right().linked();
        vec![if position == 0 { cell.explained("1,536 bytes") } else { cell }]
    };

    for (kind, shown_cells) in [("text", cells), ("link", links)] {
        window.update(|_, app| list.update(app, |shown, list_context| shown.set_content(content(shown_cells), ColumnListLook::Table, list_context)));
        window.run_until_parked();
        for (row, is_explained) in [("lines-row-0-name-text", true), ("lines-row-1-name-text", false)] {
            // Act
            let place = window.debug_bounds(row).expect("the text is drawn").center();
            window.simulate_mouse_move(place, None, Modifiers::none());
            window.executor().advance_clock(Duration::from_secs(1));
            window.run_until_parked();

            // Assert
            assert_eq!(window.debug_bounds("tooltip").is_some(), is_explained, "case: {kind} in {row}");
        }
    }
}
