//! Integration tests for a [`ColumnList`] whose columns the user hides and drags (FINDFILES-074).

use std::sync::Arc;

use gpui::{
    AppContext as _, Context, Entity, IntoElement, Modifiers, MouseButton, ParentElement as _, Pixels, Point, Render, Styled as _, TestAppContext,
    VisualTestContext, Window, div, point, px,
};
use rustide_theme::{LogicalPixels, Theme};
use rustide_user_interface::{
    ActiveTheme, ColumnArrangement, ColumnList, ColumnListContent, ColumnListEvent, ColumnWidth, ListCell, ListColumn, ListRows, ListSelection,
};
use serde_json::{Value, json};

/// Rows that are only a text each.
#[derive(Debug, Clone)]
pub(crate) struct Lines(Arc<[&'static str]>);

impl ListRows for Lines {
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
}

/// A window with a list.
struct ListWindow {
    /// The list.
    list: Entity<ColumnList<Lines>>,
    /// What is selected.
    _selection: Entity<ListSelection<Lines>>,
}

impl Render for ListWindow {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        div().w(px(400.0)).h(px(200.0)).child(self.list.clone())
    }
}

/// The columns from left to right.
const COLUMNS: [&str; 3] = ["name", "size", "age"];

/// Returns what the list shows: a column that takes the room of the others, and two with a width of their own.
fn content() -> ColumnListContent<Lines> {
    let fixed = ColumnWidth::Fixed(LogicalPixels::new(80.0));
    ColumnListContent {
        columns: COLUMNS
            .into_iter()
            .zip([ColumnWidth::Rest, fixed, fixed])
            .map(|(id, width)| ListColumn { id, heading: id, width, has_tooltip: false })
            .collect(),
        cells: |rows: &Lines, position| [rows.0.get(position).copied().unwrap_or_default(), "12", "3"].map(ListCell::text).to_vec(),
        full_text: |_, _, _| None,
    }
}

/// Opens a window with the list, in which the user arranges the columns when it `is_arrangeable`.
fn open(context: &mut TestAppContext, is_arrangeable: bool) -> (Entity<ColumnList<Lines>>, &mut VisualTestContext) {
    open_with(context, is_arrangeable, |list| list)
}

/// Opens a window with the list as [`open`] does, with what `prepare` makes of it.
pub(crate) fn open_with(
    context: &mut TestAppContext,
    is_arrangeable: bool,
    prepare: fn(ColumnList<Lines>) -> ColumnList<Lines>,
) -> (Entity<ColumnList<Lines>>, &mut VisualTestContext) {
    context.update(|app| app.set_global(ActiveTheme(Theme::dark())));
    let (list_window, window) = context.add_window_view(|_, view_context| {
        let selection = view_context.new(|_| ListSelection::default());
        let (selected, focus_handle) = (selection.clone(), view_context.focus_handle());
        let rows = Lines(Arc::new(["Cart.cs", "Price.cs"]));
        let list = view_context.new(|_| prepare(ColumnList::new("lines", content(), rows, move |app| selected.read(app), focus_handle)));
        ListWindow { list, _selection: selection }
    });
    let list = window.update(|_, app| list_window.read(app).list.clone());
    if is_arrangeable {
        arrange(&list, ColumnArrangement::DEFAULT, window);
    }
    (list, window)
}

/// Gives `list` the arrangement `arrangement`.
pub(crate) fn arrange(list: &Entity<ColumnList<Lines>>, arrangement: ColumnArrangement, window: &mut VisualTestContext) {
    window.update(|_, app| list.update(app, |shown, list_context| shown.set_arrangement(arrangement, list_context)));
    window.run_until_parked();
}

/// Returns a heading with its left edge at `left` that is `width` wide, as [`headings`] gives it.
fn at(left: f32, width: f32) -> (Pixels, Pixels) {
    (px(left), px(width))
}

/// Returns the left edge and the width of each heading, as whole pixels, or `None` when it is not drawn.
fn headings(window: &mut VisualTestContext) -> [Option<(Pixels, Pixels)>; 3] {
    COLUMNS.map(|id| {
        let bounds = window.debug_bounds(Box::leak(format!("lines-heading-{id}").into_boxed_str()))?;
        Some((bounds.left().round(), bounds.size.width.round()))
    })
}

/// Presses the left button at `start`, moves the pointer by `distance` to the right, and releases the button.
pub(crate) fn drag(window: &mut VisualTestContext, start: Point<Pixels>, distance: f32) {
    window.simulate_mouse_down(start, MouseButton::Left, Modifiers::none());
    for share in [0.5, 1.0] {
        window.simulate_mouse_move(start + point(px(distance * share), px(0.0)), MouseButton::Left, Modifiers::none());
    }
    window.simulate_mouse_up(start + point(px(distance), px(0.0)), MouseButton::Left, Modifiers::none());
    window.run_until_parked();
}

/// Covers FINDFILES-074: the line between two columns goes with the pointer, on it and up to 2 px beside it. Only the column at its left changes, the one at
/// its right moves along with its width, and the owner is told once.
#[test]
fn line_when_dragged_should_change_only_the_column_at_its_left() {
    for beside in [-3.0, -1.0, 1.0] {
        // Arrange
        let mut context = TestAppContext::single();
        let (list, window) = open(&mut context, true);
        let (signal, told) = async_channel::unbounded();
        let _subscription = window.update(|_, app| {
            app.subscribe(&list, move |_, event: &ColumnListEvent<usize>, _| {
                signal.try_send(*event).expect("the test still listens");
            })
        });
        let before = headings(window);
        assert_eq!(before, [Some(at(0.0, 240.0)), Some(at(240.0, 80.0)), Some(at(320.0, 80.0))]);

        // Act
        drag(window, point(px(320.0 + beside), px(10.0)), 30.0);

        // Assert
        assert_eq!(headings(window), [Some(at(0.0, 240.0)), Some(at(240.0, 110.0)), Some(at(350.0, 80.0))], "{beside}");
        assert_eq!((told.try_recv(), told.try_recv().is_err()), (Ok(ColumnListEvent::WidthsChanged), true), "{beside}");
        let kept = window.update(|_, app| list.read(app).arrangement().cloned()).expect("the list has an arrangement");
        arrange(&list, ColumnArrangement::DEFAULT, window);
        assert_eq!(headings(window), before);
        arrange(&list, kept, window);
        assert_eq!(headings(window), [Some(at(0.0, 240.0)), Some(at(240.0, 110.0)), Some(at(350.0, 80.0))]);
    }
}

/// Covers DOCK-059: Esc ends the drag where it is, wherever the focus is. The owner is told once, and the line follows the pointer no longer.
#[test]
fn line_when_escape_is_pressed_during_the_drag_should_stay_where_it_is() {
    // Arrange
    let mut context = TestAppContext::single();
    let (list, window) = open(&mut context, true);
    let (signal, told) = async_channel::unbounded();
    let _subscription = window.update(|_, app| {
        app.subscribe(&list, move |_, event: &ColumnListEvent<usize>, _| {
            signal.try_send(*event).expect("the test still listens");
        })
    });
    let start = point(px(320.0), px(10.0));
    window.simulate_mouse_down(start, MouseButton::Left, Modifiers::none());
    window.simulate_mouse_move(start + point(px(30.0), px(0.0)), MouseButton::Left, Modifiers::none());
    window.run_until_parked();
    let while_dragged = headings(window);

    // Act
    window.simulate_keystrokes("escape");
    window.simulate_mouse_move(start + point(px(60.0), px(0.0)), MouseButton::Left, Modifiers::none());
    window.simulate_mouse_up(start + point(px(60.0), px(0.0)), MouseButton::Left, Modifiers::none());
    window.run_until_parked();

    // Assert
    assert_eq!(while_dragged[1], Some(at(240.0, 110.0)));
    assert_eq!(headings(window), while_dragged);
    assert_eq!((told.try_recv(), told.try_recv().is_err()), (Ok(ColumnListEvent::WidthsChanged), true));
}

/// Covers FINDFILES-074: no line moves when the widths are locked, when it is not for the user to arrange the columns, or when the pointer is farther away.
#[test]
fn line_when_it_cannot_be_dragged_should_stay() {
    for (arrangement, beside) in [(None, 0.0), (Some(ColumnArrangement::DEFAULT.with_toggled_lock()), 0.0), (Some(ColumnArrangement::DEFAULT), 8.0)] {
        // Arrange
        let mut context = TestAppContext::single();
        let (list, window) = open(&mut context, arrangement.is_some());
        if let Some(wanted) = arrangement {
            arrange(&list, wanted, window);
        }
        let before = headings(window);

        // Act
        drag(window, point(px(320.0 + beside), px(10.0)), 30.0);

        // Assert
        assert_eq!(headings(window), before, "{beside}");
    }
}

/// Covers FINDFILES-074: a hidden column is gone from the headings, the rows and the state, and the line then lies between the columns that are left.
#[test]
fn set_arrangement_when_a_column_is_hidden_should_leave_it_out_everywhere() {
    // Arrange
    let mut context = TestAppContext::single();
    let (list, window) = open(&mut context, true);

    // Act
    arrange(&list, ColumnArrangement::DEFAULT.with_toggled("size"), window);

    // Assert
    assert_eq!(headings(window), [Some(at(0.0, 320.0)), None, Some(at(320.0, 80.0))]);
    assert!(window.debug_bounds("lines-row-0-age").is_some() && window.debug_bounds("lines-row-0-size").is_none());
    let (columns, rows): (Value, Value) = window.update(|_, app| (list.read(app).columns_state(), list.read(app).rows_state(app)));
    assert_eq!(columns, json!([{ "column": "name", "heading": "name" }, { "column": "age", "heading": "age" }]));
    assert_eq!(rows, json!([{ "name": "Cart.cs", "age": "3" }, { "name": "Price.cs", "age": "3" }]));
    drag(window, point(px(319.0), px(10.0)), -20.0);
    assert_eq!(headings(window), [Some(at(0.0, 300.0)), None, Some(at(300.0, 80.0))]);
}

/// Covers LISTCOL-001 and MEMPROF-154: a column with a narrowest width of its own keeps it whether or not the user arranges the columns, and moves the others
/// out of view. One without fits into the list as before.
#[test]
fn with_minimum_width_when_the_list_is_narrower_should_move_the_other_columns_out_of_view() {
    for is_arrangeable in [false, true] {
        // Arrange
        let (mut context, mut other_context) = (TestAppContext::single(), TestAppContext::single());
        let (_other_list, other_window) = open(&mut other_context, is_arrangeable);
        let without = headings(other_window);

        // Act
        let (_list, window) = open_with(&mut context, is_arrangeable, |list| list.with_minimum_width("name", LogicalPixels::new(300.0)));

        // Assert
        assert_eq!(without, [Some(at(0.0, 240.0)), Some(at(240.0, 80.0)), Some(at(320.0, 80.0))], "{is_arrangeable}");
        assert_eq!(headings(window), [Some(at(0.0, 300.0)), Some(at(300.0, 80.0)), Some(at(380.0, 80.0))], "{is_arrangeable}");
    }
}
