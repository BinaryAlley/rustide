//! Integration tests for a [`ColumnList`] whose rows can be dragged and whose cells can be opened, typed in and explained (VARIABLES-083, VARIABLES-085,
//! VARIABLES-117, VARIABLES-131, VARIABLES-132).

use std::{cell::RefCell, rc::Rc, time::Duration};

use gpui::{
    AppContext as _, Context, Entity, IntoElement, Modifiers, MouseButton, ParentElement as _, Pixels, Point, Render, Styled as _, TestAppContext,
    VisualTestContext, Window, div, point, px,
};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, ColumnList, ColumnListContent, ColumnListEvent, ColumnListPointerEvent, ColumnWidth, ListCell, ListColumn, ListRows, ListSelection, TextField,
    dialog_text_field_style,
};

/// Rows with a letter as their key. Those with a capital one can be moved, a small one belongs to the capital one before it, and a dot stands behind all.
#[derive(Debug, Clone)]
struct Letters(Vec<char>);

impl ListRows for Letters {
    type Key = char;

    fn row_count(&self) -> usize {
        self.0.len()
    }

    fn key_at(&self, position: usize) -> Option<char> {
        self.0.get(position).copied()
    }

    fn position(&self, key: char) -> Option<usize> {
        self.0.iter().position(|letter| *letter == key)
    }

    fn can_be_moved(&self, key: char) -> bool {
        key.is_uppercase()
    }

    fn stands_behind_all(&self, position: usize) -> bool {
        self.key_at(position) == Some('.')
    }
}

/// A window with a list of [`Letters`].
struct LettersWindow {
    /// The list.
    list: Entity<ColumnList<Letters>>,
    /// What is selected.
    _selection: Entity<ListSelection<Letters>>,
    /// What the list has told about the mouse.
    told: Rc<RefCell<Vec<ColumnListPointerEvent<char>>>>,
}

impl Render for LettersWindow {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        div().w(px(400.0)).h(px(300.0)).child(self.list.clone())
    }
}

/// What the list has told about the mouse.
type Told = Rc<RefCell<Vec<ColumnListPointerEvent<char>>>>;

/// Opens a window with a list of `letters` in one column, each with a button.
fn open<'context>(test_context: &'context mut TestAppContext, letters: &str) -> (Entity<ColumnList<Letters>>, Told, &'context mut VisualTestContext) {
    test_context.update(|app| app.set_global(ActiveTheme(Theme::dark())));
    let rows = Letters(letters.chars().collect());
    let (view, window) = test_context.add_window_view(move |_, view_context| {
        let selection = view_context.new(|_| ListSelection::default());
        let (selected, focus_handle) = (selection.clone(), view_context.focus_handle());
        let content = ColumnListContent {
            columns: vec![ListColumn { id: "name", heading: "Name", width: ColumnWidth::Rest, has_tooltip: false }],
            cells: |shown: &Letters, position| {
                let cell = ListCell::text(&shown.key_at(position).map_or_default(String::from)).with_button("refresh");
                vec![if position == 0 { cell.with_button_explained("Does it again.") } else { cell }]
            },
            full_text: |_, _, _| None,
        };
        let list = view_context.new(|_| ColumnList::new("lines", content, rows, move |app| selected.read(app), focus_handle).with_opened_cells());
        let told: Told = Rc::default();
        let events = Rc::clone(&told);
        view_context.subscribe(&list, move |_, _, event: &ColumnListPointerEvent<char>, _| events.borrow_mut().push(*event)).detach();
        LettersWindow { list, _selection: selection, told }
    });
    let (list, told) = window.update(|_, app| (view.read(app).list.clone(), Rc::clone(&view.read(app).told)));
    window.run_until_parked();
    (list, told, window)
}

/// Returns a place in the row at `position`: at `share` of its height.
#[expect(clippy::panic, reason = "a test cannot go on without the row")]
fn place_in(window: &mut VisualTestContext, position: usize, share: f32) -> Point<Pixels> {
    let row = window.debug_bounds(Box::leak(format!("lines-row-{position}").into_boxed_str())).unwrap_or_else(|| panic!("the row {position} is not drawn"));
    point(row.left() + px(20.0), row.top() + row.size.height * share)
}

/// Presses the button in the middle of the row `from` and moves the pointer to `target`.
fn press_and_move(window: &mut VisualTestContext, from: usize, target: Point<Pixels>) {
    let start = place_in(window, from, 0.5);
    window.simulate_mouse_down(start, MouseButton::Left, Modifiers::none());
    window.simulate_mouse_move(start + point(px(10.0), px(0.0)), MouseButton::Left, Modifiers::none());
    window.simulate_mouse_move(target, MouseButton::Left, Modifiers::none());
    window.run_until_parked();
}

/// Returns the drops among what was told, and forgets all of it.
fn drops(told: &Told) -> Vec<(char, Option<char>)> {
    let drops = told.take().into_iter().filter_map(|event| match event {
        ColumnListPointerEvent::RowDropped { key, before } => Some((key, before)),
        ColumnListPointerEvent::ExpanderClicked(_)
        | ColumnListPointerEvent::LinkClicked { .. }
        | ColumnListPointerEvent::ButtonClicked { .. }
        | ColumnListPointerEvent::SortingAdded(_)
        | ColumnListPointerEvent::RowHovered(_)
        | ColumnListPointerEvent::CellOpened { .. } => None,
    });
    drops.collect()
}

/// Covers VARIABLES-085 and VARIABLES-132: a row lands before or behind the piece under the pointer, whichever end is nearer, and where it is already nothing
/// happens. What stands below a row goes with it, and nothing lands behind the last row of its own kind.
#[test]
fn drag_when_a_row_is_dropped_should_tell_where_it_lands() {
    // A with a and b below it, B, C, and the row behind all.
    for (from, to, share, expected) in [
        (4, 0, 0.1, Some(('C', Some('A')))),
        (4, 2, 0.9, Some(('C', Some('B')))),
        (0, 3, 0.9, Some(('A', Some('C')))),
        (0, 5, 0.9, Some(('A', None))),
        (0, 1, 0.5, None),
        (0, 3, 0.1, None),
        (4, 5, 0.9, None),
        (1, 4, 0.9, None),
        (5, 0, 0.1, None),
    ] {
        // Arrange
        let mut context = TestAppContext::single();
        let (_list, told, window) = open(&mut context, "AabBC.");

        // Act
        let target = place_in(window, to, share);
        press_and_move(window, from, target);
        let has_mark = window.debug_bounds("lines-row-landing-mark").is_some();
        window.simulate_mouse_up(target, MouseButton::Left, Modifiers::none());
        window.run_until_parked();

        // Assert
        assert_eq!((drops(&told), has_mark), (expected.into_iter().collect(), expected.is_some()), "from {from} to {to} at {share}");
        assert_eq!(window.debug_bounds("lines-row-landing-mark"), None);
    }
}

/// Covers VARIABLES-132: near the upper or lower edge and beyond it the list scrolls one row with each move, no further than there are rows, and only while a
/// row that can be moved is dragged. The row lands where the pointer is then.
#[test]
fn drag_when_the_pointer_is_near_an_edge_should_scroll_the_list() {
    // Arrange
    let mut context = TestAppContext::single();
    let letters: String = ('A'..='Z').chain('\u{410}'..='\u{42f}').collect();
    let (list, told, window) = open(&mut context, &letters);
    let first_row = |shown_in: &mut VisualTestContext| shown_in.update(|_, app| list.read(app).rows_on_screen(app).start);
    let (upper, middle) = (place_in(window, 0, 0.1), place_in(window, 5, 0.5));
    let lower = point(upper.x, px(298.0));
    let move_to = |moved_in: &mut VisualTestContext, place: Point<Pixels>, count: usize| {
        for _ in 0..count {
            moved_in.simulate_mouse_move(place, MouseButton::Left, Modifiers::none());
            moved_in.run_until_parked();
        }
    };

    // Act
    press_and_move(window, 5, middle);
    move_to(window, middle, 3);
    let in_the_middle = first_row(window);
    move_to(window, lower, 4);
    let near_the_edge = first_row(window);
    move_to(window, point(lower.x, px(500.0)), 3);
    let beyond_the_edge = first_row(window);
    move_to(window, lower, 100);
    let at_the_end = window.update(|_, app| list.read(app).rows_on_screen(app).end);
    move_to(window, upper, 2);
    let after_two_up = first_row(window);
    move_to(window, upper, 100);
    let at_the_top = first_row(window);
    move_to(window, lower, 6);
    let landing = window.update(|_, app| list.read(app).rows_on_screen(app));
    window.simulate_mouse_up(lower, MouseButton::Left, Modifiers::none());
    window.run_until_parked();

    // Assert
    assert_eq!((in_the_middle, near_the_edge, beyond_the_edge), (0, 4, 7));
    assert_eq!((at_the_end, at_the_top), (letters.chars().count(), 0));
    assert!(after_two_up > 7, "it goes back row by row: {after_two_up}");
    let dropped = drops(&told);
    let before = dropped.first().and_then(|(_, before)| *before).and_then(|key| letters.chars().position(|letter| letter == key));
    // Behind the last row in view is before the one below it.
    assert!(before.is_some_and(|position| position <= landing.end && position > landing.start + 3), "{dropped:?} in {landing:?}");
}

/// Covers VARIABLES-132: a row that cannot be moved does not scroll the list, and neither does a press that has hardly moved.
#[test]
fn drag_when_no_row_is_moved_should_not_scroll_the_list() {
    for letters in ["abcdefghijklmnopqrstuvwxyz".to_owned(), ('A'..='Z').collect()] {
        // Arrange
        let mut context = TestAppContext::single();
        let (list, _told, window) = open(&mut context, &letters);
        let near_the_end = window.update(|_, app| list.read(app).rows_on_screen(app).end) - 2;
        let start = place_in(window, near_the_end, 0.5);
        let is_movable = letters.starts_with('A');

        // Act
        window.simulate_mouse_down(start, MouseButton::Left, Modifiers::none());
        for _ in 0..5 {
            let place = if is_movable { start + point(px(1.0), px(1.0)) } else { point(start.x, px(298.0)) };
            window.simulate_mouse_move(place, MouseButton::Left, Modifiers::none());
            window.run_until_parked();
        }

        // Assert
        assert_eq!(window.update(|_, app| list.read(app).rows_on_screen(app).start), 0, "{letters}");
    }
}

/// Covers VARIABLES-132: Esc, the loss of the dragged row and that of the row it would land at leave nothing to drop, and a click alone is no drag.
#[test]
fn drag_when_it_cannot_go_on_should_drop_nothing() {
    for case in ["escape", "gone", "landing gone", "click"] {
        // Arrange
        let mut context = TestAppContext::single();
        let (list, told, window) = open(&mut context, "ABC");
        let target = if case == "click" { place_in(window, 2, 0.5) } else { place_in(window, 0, 0.1) };
        if case == "click" {
            window.simulate_mouse_down(target, MouseButton::Left, Modifiers::none());
        } else {
            press_and_move(window, 2, target);
        }

        // Act
        let left = match case {
            "gone" => Some("AB"),
            "landing gone" => Some("BC"),
            _ => None,
        };
        if case == "escape" {
            window.simulate_keystrokes("escape");
        }
        if let Some(letters) = left {
            window.update(|_, app| list.update(app, |shown, list_context| shown.set_rows(Letters(letters.chars().collect()), None, list_context)));
        }
        window.run_until_parked();
        let has_mark = window.debug_bounds("lines-row-landing-mark").is_some();
        window.simulate_mouse_up(target, MouseButton::Left, Modifiers::none());
        window.run_until_parked();

        // Assert
        assert_eq!((drops(&told), has_mark), (Vec::new(), false), "{case}");
    }
}

/// Covers VARIABLES-083: a double click tells which cell it was on, in place of the row alone.
#[test]
fn cell_when_double_clicked_should_tell_its_column() {
    // Arrange
    let mut context = TestAppContext::single();
    let (list, told, window) = open(&mut context, "AB");
    let activated = Rc::new(RefCell::new(0));
    let counted = Rc::clone(&activated);
    window.update(|_, app| {
        let count = move |_, event: &ColumnListEvent<char>, _: &mut gpui::App| {
            if matches!(event, ColumnListEvent::Activated(_)) {
                counted.replace_with(|before| *before + 1);
            }
        };
        app.subscribe(&list, count).detach();
    });

    // Act
    let place = place_in(window, 1, 0.5);
    for click_count in [1, 2] {
        window.simulate_event(gpui::MouseDownEvent {
            position: place,
            modifiers: Modifiers::none(),
            button: MouseButton::Left,
            click_count,
            first_mouse: false,
        });
        window.simulate_event(gpui::MouseUpEvent { position: place, modifiers: Modifiers::none(), button: MouseButton::Left, click_count });
    }
    window.run_until_parked();

    // Assert
    let opened: Vec<ColumnListPointerEvent<char>> =
        told.take().into_iter().filter(|event| matches!(event, ColumnListPointerEvent::CellOpened { .. })).collect();
    assert_eq!(opened, [ColumnListPointerEvent::CellOpened { key: 'B', column: "name" }]);
    assert_eq!(activated.take(), 0);
}

/// Covers VARIABLES-131: the text box stands in the cell in place of its text, whatever happens to the rows, until it is taken away.
#[test]
fn text_box_when_rows_change_should_stay_in_its_row() {
    // Arrange
    let mut context = TestAppContext::single();
    let (list, _told, window) = open(&mut context, "AB");
    let field = window.update(|_, app| {
        let style = dialog_text_field_style(app);
        app.new(|field_context| TextField::new("typed", style, field_context))
    });

    // Act
    window.update(|_, app| list.update(app, |shown, list_context| shown.set_text_box(Some(('B', "name", field.clone())), list_context)));
    window.run_until_parked();
    let at_first = ["lines-row-1-text-box", "lines-row-1-name-text", "lines-row-0-name-text"].map(|name| window.debug_bounds(name).is_some());
    let row = window.debug_bounds("lines-row-1").map(|bounds| bounds.size.height);
    let size = window.debug_bounds("lines-row-1-text-box").map(|bounds| bounds.size);
    window.update(|_, app| list.update(app, |shown, list_context| shown.set_rows(Letters(vec!['A', 'C', 'B']), None, list_context)));
    window.run_until_parked();
    let after_change = window.debug_bounds("lines-row-2-text-box").is_some();
    window.update(|_, app| list.update(app, |shown, list_context| shown.set_text_box(None, list_context)));
    window.run_until_parked();

    // Assert
    assert_eq!((at_first, after_change), ([true, false, true], true));
    let line_height = px(Theme::dark().metrics.search_box_caret_height.get());
    assert!(size.is_some_and(|size| size.height >= line_height && size.width > px(200.0)), "the text can be seen: {size:?}");
    assert!(size.map(|size| size.height) <= row, "it fits into its row: {size:?}");
    assert_eq!(window.debug_bounds("lines-row-2-text-box"), None);
}

/// Covers VARIABLES-117: the button of a cell has a tooltip when it is explained, and only then.
#[test]
fn button_when_it_is_explained_should_have_a_tooltip() {
    for (button, is_explained) in [("lines-row-0-name-button", true), ("lines-row-1-name-button", false)] {
        // Arrange
        let mut context = TestAppContext::single();
        let (_list, _told, window) = open(&mut context, "AB");

        // Act
        let place = window.debug_bounds(button).expect("the button is drawn").center();
        window.simulate_mouse_move(place, None, Modifiers::none());
        window.executor().advance_clock(Duration::from_secs(2));
        window.run_until_parked();

        // Assert
        assert_eq!(window.debug_bounds("tooltip").is_some(), is_explained, "{button}");
    }
}
