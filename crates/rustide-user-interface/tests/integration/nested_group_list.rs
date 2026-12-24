//! Integration tests for a [`ColumnList`] whose groups stand inside each other, with their names before the columns (TASKLIST-038, THEMEDARK-482).

use std::{sync::Arc, time::Duration};

use gpui::{
    AppContext as _, Context, Entity, IntoElement, Modifiers, ParentElement as _, Pixels, Render, Styled as _, TestAppContext, VisualTestContext, Window, div, px,
};
use rustide_theme::{LogicalPixels, Theme};
use rustide_user_interface::{
    ActiveTheme, ColumnArrangement, ColumnList, ColumnListContent, ColumnWidth, ListCell, ListColumn, ListRows, ListSelection, RowExpansion,
};
use serde_json::json;

/// How wide the list is.
const LIST_WIDTH: f32 = 400.0;

/// How wide the first column is.
const MARK_WIDTH: f32 = 40.0;

/// How wide the second column is while the user has chosen its width.
const TEXT_WIDTH: f32 = 380.0;

/// Longer than the pointer rests before a tooltip shows.
const TOOLTIP_DELAY: Duration = Duration::from_secs(2);

/// Rows, each with the level of the group that it stands for, or `None` for a row that is in the groups.
#[derive(Debug, Clone)]
struct Lines(Arc<[(&'static str, Option<usize>)]>);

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
        div().w(px(LIST_WIDTH)).h(px(200.0)).child(self.list.clone())
    }
}

/// Returns the columns Mark and Text. The name of a group stands across them, and any other row has a word in each.
fn content() -> ColumnListContent<Lines> {
    let column = |id: &'static str, width: ColumnWidth| ListColumn { id, heading: id, width, has_tooltip: false };
    ColumnListContent {
        columns: vec![column("mark", ColumnWidth::Fixed(LogicalPixels::new(MARK_WIDTH))), column("text", ColumnWidth::Rest)],
        cells: |rows: &Lines, position| match rows.0.get(position) {
            Some((name, Some(level))) => {
                vec![ListCell::text(name).bold().with_expansion(RowExpansion::Expanded).at_level(*level).across_the_columns(), ListCell::text("")]
            }
            Some((text, None)) => vec![ListCell::text("!"), ListCell::text(text)],
            None => Vec::new(),
        },
        full_text: |rows, position, _| rows.0.get(position).map(|(text, _)| (*text).into()),
    }
}

/// Returns a window with the list `lines` of `rows`, which stand in `levels` groups inside each other.
fn list_window<'context>(
    context: &'context mut TestAppContext,
    rows: &[(&'static str, Option<usize>)],
    levels: usize,
) -> (Entity<ListWindow>, &'context mut VisualTestContext) {
    context.update(|app| app.set_global(ActiveTheme(Theme::dark())));
    let lines = Lines(rows.into());
    context.add_window_view(|_, view_context| {
        let selection = view_context.new(|_| ListSelection::default());
        let (selected, focus_handle) = (selection.clone(), view_context.focus_handle());
        let list = view_context.new(|list_context| {
            let mut list = ColumnList::new("lines", content(), lines, move |app| selected.read(app), focus_handle);
            list.set_group_levels(levels, list_context);
            list
        });
        ListWindow { list, _selection: selection }
    })
}

/// Returns how far the element `name` begins behind the left edge of the first row.
fn left_of(window: &mut VisualTestContext, name: &'static str) -> Option<Pixels> {
    let edge = window.debug_bounds("lines-row-0")?.left();
    window.debug_bounds(name).map(|bounds| bounds.left() - edge)
}

/// Covers TASKLIST-038 and THEMEDARK-482: the name of a group begins before the columns, behind its expander, and further right for each level; the columns
/// and their headings make room for the levels. The state has the name in the first column.
#[test]
fn render_when_groups_stand_inside_each_other_should_draw_their_names_before_the_columns() {
    // Arrange
    let mut context = TestAppContext::single();
    let (view, window) = list_window(&mut context, &[("Outer", Some(0)), ("Inner", Some(1)), ("inside", None)], 2);
    let metrics = Theme::dark().metrics;
    let (step, inset) = (px(metrics.list_level_indent.get()), px(metrics.list_cell_inset.get()));

    // Act
    let expander = left_of(window, "icon-chevron-expanded");
    let names = ["lines-row-0-mark-text", "lines-row-1-mark-text"].map(|name| left_of(window, name));
    let columns = ["lines-heading-mark", "lines-heading-text", "lines-row-2-mark-text", "lines-row-2-text-text"].map(|name| left_of(window, name));
    let end = window.debug_bounds("lines-heading-text").map(|heading| heading.right());
    let row_end = window.debug_bounds("lines-row-0").map(|row| row.right());
    let state = window.update(|_, app| view.read(app).list.read(app).rows_state(app));

    // Assert
    let expander_left = px(metrics.list_nested_expander_left.get());
    let name_left = expander_left + px(metrics.icon_size.get());
    assert!([Some(expander_left), Some(expander_left + step)].contains(&expander), "{expander:?}");
    assert_eq!(names, [Some(name_left), Some(name_left + step)]);
    let first = px(metrics.list_nested_columns_left.get()) + step;
    let second = first + px(MARK_WIDTH);
    assert_eq!(columns, [Some(first), Some(second), Some(first + inset), Some(second + inset)]);
    assert_eq!(end, row_end, "the last column takes what is left and no more");
    assert_eq!(state, json!([{ "mark": "Outer", "text": "" }, { "mark": "Inner", "text": "" }, { "mark": "!", "text": "inside" }]));
}

/// Covers TASKLIST-038: without groups the columns begin at the edge, and when the levels change they follow.
#[test]
fn set_group_levels_when_the_levels_change_should_move_the_columns() {
    // Arrange
    let mut context = TestAppContext::single();
    let (view, window) = list_window(&mut context, &[("inside", None)], 0);
    let metrics = Theme::dark().metrics;
    let without = left_of(window, "lines-heading-mark");

    // Act
    let mut with_levels = |levels: usize| {
        window.update(|_, app| view.read(app).list.clone().update(app, |list, list_context| list.set_group_levels(levels, list_context)));
        window.run_until_parked();
        left_of(window, "lines-heading-mark")
    };
    let moved = [with_levels(1), with_levels(3), with_levels(0)];

    // Assert
    let (room, step) = (px(metrics.list_nested_columns_left.get()), px(metrics.list_level_indent.get()));
    assert_eq!((without, moved), (Some(px(0.0)), [Some(room), Some(room + step * 2.0), Some(px(0.0))]));
}

/// Covers TASKLIST-038: the name of a group shows while the first column is hidden, and the room for the levels counts when the columns need more than the
/// list has, so that it scrolls to the side as far as they go.
#[test]
fn render_when_the_first_column_is_hidden_and_the_other_is_wide_should_draw_the_name_and_count_the_room_for_the_levels() {
    // Arrange
    let mut context = TestAppContext::single();
    let (view, window) = list_window(&mut context, &[("Outer", Some(0)), ("inside", None)], 1);
    let arrangement: ColumnArrangement = serde_json::from_value(json!({ "hidden": ["mark"], "widths": { "text": TEXT_WIDTH } })).expect("it is an arrangement");

    // Act
    window.update(|_, app| view.read(app).list.clone().update(app, |list, list_context| list.set_arrangement(arrangement, list_context)));
    window.run_until_parked();
    let (name, hidden, heading) = (left_of(window, "lines-row-0-mark-text"), left_of(window, "lines-heading-mark"), left_of(window, "lines-heading-text"));
    let has_side_scroll_bar = window.debug_bounds("lines-horizontal-scroll-bar").is_some();

    // Assert
    let metrics = Theme::dark().metrics;
    let room = metrics.list_nested_columns_left.get();
    assert_eq!((name, hidden), (Some(px(metrics.list_nested_expander_left.get() + metrics.icon_size.get())), None));
    assert_eq!(heading, Some(px(room)));
    assert!(TEXT_WIDTH < LIST_WIDTH && TEXT_WIDTH + room > LIST_WIDTH, "only with the room for the levels it is too wide");
    assert!(has_side_scroll_bar);
}

/// Covers TASKLIST-004 and TASKLIST-038: a name that is cut off shows whole in a tooltip, whatever the first column has, and a short one has none.
#[test]
fn hover_when_the_name_of_a_group_is_cut_off_should_show_it_in_a_tooltip() {
    // Arrange
    let mut context = TestAppContext::single();
    let long = "a name that is much too long for the list ".repeat(5).leak();
    let (_view, window) = list_window(&mut context, &[(long, Some(0)), ("Short", Some(0))], 1);

    // Act
    let has_tooltip = ["lines-row-0-mark-text", "lines-row-1-mark-text"].map(|name| {
        let center = window.debug_bounds(name).map(|bounds| bounds.center()).unwrap_or_default();
        window.simulate_mouse_move(center, None, Modifiers::none());
        window.executor().advance_clock(TOOLTIP_DELAY);
        window.run_until_parked();
        window.debug_bounds("tooltip").is_some()
    });

    // Assert
    assert_eq!(has_tooltip, [true, false]);
}
