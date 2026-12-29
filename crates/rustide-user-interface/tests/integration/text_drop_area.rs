//! Integration tests for a [`text_drop_area`] on which rows of a [`ColumnList`] are dropped (VARIABLES-114, VARIABLES-135).

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use gpui::{
    AppContext as _, Bounds, Context, Entity, IntoElement, Modifiers, MouseButton, ParentElement as _, Pixels, Point, Render, Styled as _, TestAppContext,
    VisualTestContext, Window, WindowBounds, WindowOptions, div, point, px, size,
};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, ColumnList, ColumnListContent, ColumnListPointerEvent, ColumnWidth, ListCell, ListColumn, ListRows, ListSelection, text_drop_area,
};

/// The box beside the pointer while a row is copied.
const BADGE: &str = "list-drag-copy-badge";

/// Rows with a number as their key, which stand for their words. An empty one stands for nothing.
#[derive(Debug, Clone)]
struct Words(Vec<&'static str>);

impl ListRows for Words {
    type Key = usize;

    fn row_count(&self) -> usize {
        self.0.len()
    }

    fn key_at(&self, position: usize) -> Option<usize> {
        (position < self.0.len()).then_some(position)
    }

    fn position(&self, key: usize) -> Option<usize> {
        self.key_at(key)
    }

    fn dragged_text(&self, key: usize) -> Option<String> {
        self.0.get(key).filter(|word| !word.is_empty()).map(|word| (*word).to_owned())
    }
}

/// What an area is like, and what it was given.
#[derive(Debug, Clone, Default)]
struct Taker {
    /// Whether it takes nothing.
    is_closed: Rc<Cell<bool>>,
    /// Whether it is not drawn.
    is_away: Rc<Cell<bool>>,
    /// What was dropped on it.
    taken: Rc<RefCell<Vec<String>>>,
}

/// A window with an area called `name`, below a list when it has one.
struct AreaWindow {
    /// The list.
    list: Option<Entity<ColumnList<Words>>>,
    /// The name of the area.
    name: &'static str,
    /// The area.
    taker: Taker,
}

impl Render for AreaWindow {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        let (closed, taken) = (Rc::clone(&self.taker.is_closed), Rc::clone(&self.taker.taken));
        let area =
            (!self.taker.is_away.get()).then(|| text_drop_area(self.name, move |_| !closed.get(), move |text, _| taken.borrow_mut().push(text.to_owned())));
        let list = self.list.clone().map(|list| div().w(px(400.0)).h(px(300.0)).child(list));
        div().size_full().children(list).child(div().relative().w(px(400.0)).h(px(100.0)).children(area))
    }
}

/// How often a list has told that a row was dropped in it.
type DropCount = Rc<Cell<usize>>;

/// Opens a window with a list called `lines` of three rows, the last of which stands for nothing, and below it an area called `name`.
fn open<'context>(test_context: &'context mut TestAppContext, name: &'static str) -> (Taker, DropCount, &'context mut VisualTestContext) {
    test_context.update(|app| app.set_global(ActiveTheme(Theme::dark())));
    let (taker, drops) = (Taker::default(), DropCount::default());
    let (kept, counted) = (taker.clone(), Rc::clone(&drops));
    let (_view, window) = test_context.add_window_view(move |_, view_context| {
        let selection = view_context.new(|_| ListSelection::default());
        let focus_handle = view_context.focus_handle();
        let content = ColumnListContent {
            columns: vec![ListColumn { id: "name", heading: "Name", width: ColumnWidth::Rest, has_tooltip: false }],
            cells: |shown: &Words, position| vec![ListCell::text(shown.0.get(position).copied().unwrap_or_default())],
            full_text: |_, _, _| None,
        };
        let rows = Words(vec!["one", "two.Three", ""]);
        let list = view_context.new(|_| ColumnList::new("lines", content, rows, move |app| selection.read(app), focus_handle));
        let count = move |_: &mut AreaWindow, _, event: &ColumnListPointerEvent<usize>, _: &mut Context<'_, AreaWindow>| {
            if matches!(event, ColumnListPointerEvent::RowDropped { .. }) {
                counted.set(counted.get() + 1);
            }
        };
        view_context.subscribe(&list, count).detach();
        AreaWindow { list: Some(list), name, taker: kept }
    });
    window.run_until_parked();
    (taker, drops, window)
}

/// Presses the button on the row `row` and takes it to `target`, where it is let go; returns whether the box with a plus was there before that.
#[expect(clippy::expect_used, reason = "a test cannot go on without the row")]
fn drag(window: &mut VisualTestContext, row: &'static str, target: Point<Pixels>) -> bool {
    let start = window.debug_bounds(row).expect("the row is drawn").center();
    window.simulate_mouse_down(start, MouseButton::Left, Modifiers::none());
    window.simulate_mouse_move(target, Some(MouseButton::Left), Modifiers::none());
    window.run_until_parked();
    let has_badge = window.debug_bounds(BADGE).is_some();
    window.simulate_mouse_up(target, MouseButton::Left, Modifiers::none());
    window.run_until_parked();
    has_badge
}

/// Covers VARIABLES-114 and VARIABLES-135: a row that is dropped on the area gives its text and is not moved, and one that stands for nothing cannot be
/// dragged.
#[test]
fn text_drop_area_when_a_row_is_dropped_on_it_should_take_its_text() {
    for (row, target, expected) in [
        ("lines-row-1", point(px(50.0), px(350.0)), Some("two.Three")),
        ("lines-row-2", point(px(50.0), px(350.0)), None),
        ("lines-row-1", point(px(50.0), px(200.0)), None),
        ("lines-row-1", point(px(500.0), px(350.0)), None),
    ] {
        // Arrange
        let mut context = TestAppContext::single();
        let (taker, drops, window) = open(&mut context, "area");

        // Act
        let has_badge = drag(window, row, target);

        // Assert
        assert_eq!((taker.taken.take(), has_badge), (expected.map(str::to_owned).into_iter().collect(), expected.is_some()), "{row} to {target:?}");
        assert_eq!((drops.get(), window.debug_bounds(BADGE)), (0, None));
    }
}

/// Covers VARIABLES-135: an area takes nothing while it says so, once it is not drawn any more, and from the list of its own name.
#[test]
fn text_drop_area_when_it_cannot_take_should_take_nothing() {
    for case in ["closed", "away", "own"] {
        // Arrange
        let mut context = TestAppContext::single();
        let (taker, _drops, window) = open(&mut context, if case == "own" { "lines" } else { "area" });
        taker.is_closed.set(case == "closed");
        taker.is_away.set(case == "away");
        for _ in 0..2 {
            window.update(|drawn, _| drawn.refresh());
            window.run_until_parked();
        }

        // Act
        let has_badge = drag(window, "lines-row-0", point(px(50.0), px(350.0)));

        // Assert
        assert_eq!((taker.taken.take(), has_badge), (Vec::new(), false), "{case}");
    }
}

/// Covers VARIABLES-114 and VARIABLES-135: an area in another window takes what is dragged there, and one that another window covers does not.
#[test]
fn text_drop_area_when_it_is_in_another_window_should_take_what_is_dropped_there() {
    for is_beside in [true, false] {
        // Arrange
        let mut context = TestAppContext::single();
        let (own, _drops, window) = open(&mut context, "area");
        let other = Taker::default();
        let shown = other.clone();
        window.update(|drawn, app| {
            let place = drawn.bounds();
            let corner = point(if is_beside { place.right() + px(20.0) } else { place.left() }, place.top());
            let options =
                WindowOptions { window_bounds: Some(WindowBounds::Windowed(Bounds::new(corner, size(px(400.0), px(400.0))))), ..WindowOptions::default() };
            app.open_window(options, |_, opened_app| opened_app.new(|_| AreaWindow { list: None, name: "other", taker: shown })).detach();
        });
        window.run_until_parked();
        let right = window.update(|drawn, _| drawn.bounds().size.width);

        // Act
        let target = if is_beside { point(right + px(60.0), px(50.0)) } else { point(px(50.0), px(350.0)) };
        let has_badge = drag(window, "lines-row-0", target);

        // Assert
        let expected = vec!["one".to_owned()];
        let (first, second) = (own.taken.take(), other.taken.take());
        assert_eq!((first, second), if is_beside { (Vec::new(), expected) } else { (expected, Vec::new()) }, "beside: {is_beside}");
        assert!(has_badge);
    }
}
