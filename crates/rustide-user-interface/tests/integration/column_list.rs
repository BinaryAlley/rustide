//! Integration tests for [`ColumnList`], drawn in a headless window (ERRORLIST-003, ERRORLIST-005, ERRORLIST-025, ERRORLIST-028).

use std::{cell::RefCell, ops::Range, rc::Rc, sync::Arc, time::Duration};

use gpui::{
    AppContext as _, Bounds, Context, Entity, FocusHandle, InteractiveElement as _, IntoElement, KeyDownEvent, Modifiers, MouseButton, ParentElement as _,
    Pixels, Render, SharedString, Styled as _, TestAppContext, VisualTestContext, Window, div, point, px, size,
};
use rustide_theme::{LogicalPixels, Theme};
use rustide_user_interface::{
    ActiveTheme, ColumnList, ColumnListContent, ColumnListEvent, ColumnWidth, ListCell, ListColumn, ListRows, ListSelection, SelectionChange, to_color,
};
use serde_json::json;

use crate::undo_shell::bounds_of;

/// Rows that are numbers, each its own key.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Numbers(Arc<[u32]>);

impl ListRows for Numbers {
    type Key = u32;

    fn row_count(&self) -> usize {
        self.0.len()
    }

    fn key_at(&self, position: usize) -> Option<u32> {
        self.0.get(position).copied()
    }

    fn position(&self, key: u32) -> Option<usize> {
        self.0.iter().position(|number| *number == key)
    }
}

/// The owner of a list, which keeps its selection and passes keys on, as a tool window does.
struct ListOwner {
    /// The list.
    list: Entity<ColumnList<Numbers>>,
    /// The selection.
    selection: Entity<ListSelection<Numbers>>,
    /// The focus handle around the list.
    focus_handle: FocusHandle,
}

impl Render for ListOwner {
    fn render(&mut self, _window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let list = self.list.clone();
        let key_down = context.listener(move |_, event: &KeyDownEvent, _, key_context| {
            list.update(key_context, |pressed, list_context| pressed.key_down(event, list_context));
        });
        div().track_focus(&self.focus_handle).on_key_down(key_down).w(px(400.0)).h(px(200.0)).child(self.list.clone())
    }
}

/// A list in a window of its own, 400 pixels wide and 200 high, and what it has told its owner.
struct ShownList {
    /// The owner.
    owner: Entity<ListOwner>,
    /// The events, oldest first.
    events: Rc<RefCell<Vec<ColumnListEvent<u32>>>>,
    /// The window.
    window: VisualTestContext,
}

impl ShownList {
    /// Returns a list of the rows `numbers` whose keyboard focus it has.
    fn new(numbers: Range<u32>) -> Result<Self, String> {
        let mut context = TestAppContext::single();
        context.update(|app| app.set_global(ActiveTheme(Theme::dark())));
        let window = context.add_window(move |window, owner_context| {
            let focus_handle = owner_context.focus_handle();
            focus_handle.focus(window, owner_context);
            let selection = owner_context.new(|_| ListSelection::default());
            let (read, list_focus) = (selection.clone(), focus_handle.clone());
            let list = owner_context.new(|_| ColumnList::new("numbers", content(), rows(numbers), move |app| read.read(app), list_focus));
            ListOwner { list, selection, focus_handle }
        });
        let owner = window.root(&mut context).map_err(|error| error.to_string())?;
        let events = Rc::new(RefCell::new(Vec::new()));
        let recorded = Rc::clone(&events);
        let mut visual = VisualTestContext::from_window(window.into(), &context);
        visual.update(|drawn, app| {
            drawn.activate_window();
            let list = owner.read(app).list.clone();
            app.subscribe(&list, move |_, event: &ColumnListEvent<u32>, _| recorded.borrow_mut().push(*event)).detach();
        });
        visual.run_until_parked();
        Ok(Self { owner, events, window: visual })
    }

    /// Changes the selection as `change` says, as the owner's command does.
    fn select(&mut self, key: u32, change: SelectionChange) {
        self.window.update(|_, app| {
            let (list, selection) = (self.owner.read(app).list.clone(), self.owner.read(app).selection.clone());
            let shown = list.read(app).rows().clone();
            selection.update(app, |selected, _| drop(selected.select(&shown, key, change)));
            list.update(app, |_, context| context.notify());
        });
        self.window.run_until_parked();
    }

    /// Shows the rows `numbers`, and `message` while there are none.
    fn set_rows(&mut self, numbers: impl IntoIterator<Item = u32>, message: Option<&'static str>) {
        let shown = rows(numbers);
        self.with_list(move |list, context| list.set_rows(shown, message.map(SharedString::from), context));
    }

    /// Scrolls to the row `key`.
    fn scroll_to(&mut self, key: u32) {
        self.with_list(|list, context| list.scroll_to(key, context));
    }

    /// Runs `act` on the list and draws it.
    fn with_list(&mut self, act: impl FnOnce(&mut ColumnList<Numbers>, &mut Context<'_, ColumnList<Numbers>>)) {
        self.window.update(|_, app| {
            let list = self.owner.read(app).list.clone();
            list.update(app, act);
        });
        self.window.run_until_parked();
    }

    /// Returns where the row with the number `key` is drawn, or `None` when it is out of view.
    fn row_top(&mut self, key: u32) -> Option<Pixels> {
        let position = self.window.update(|_, app| self.owner.read(app).list.read(app).rows().position(key))?;
        self.window.debug_bounds(debug_selector(&format!("numbers-row-{position}"))).map(|bounds| bounds.top())
    }

    /// Returns the bounds of the element `selector`.
    fn bounds(&mut self, selector: &str) -> Bounds<Pixels> {
        bounds_of(&mut self.window, debug_selector(selector))
    }

    /// Clicks the row at `position` with `modifiers`, in its second column.
    fn click(&mut self, position: usize, modifiers: Modifiers) {
        let middle = self.bounds(&format!("numbers-row-{position}")).center();
        self.window.simulate_click(middle, modifiers);
    }

    /// Returns the events since the last call.
    fn take_events(&self) -> Vec<ColumnListEvent<u32>> {
        self.events.take()
    }

    /// Returns the numbers of the rows on the screen, by the state.
    fn rows_on_screen(&mut self) -> Vec<String> {
        let state = self.window.update(|_, app| self.owner.read(app).list.read(app).rows_state(app));
        state.as_array().into_iter().flatten().filter_map(|row| Some(row.get("number")?.as_str()?.to_owned())).collect()
    }
}

/// Returns `selector` as the window's search by selector takes it.
fn debug_selector(selector: &str) -> &'static str {
    Box::leak(selector.to_owned().into_boxed_str())
}

/// Returns rows with the keys `keys`.
fn rows(keys: impl IntoIterator<Item = u32>) -> Numbers {
    Numbers(keys.into_iter().collect())
}

/// Returns an icon column, a narrow one with the number and a wide one with a text that does not fit for even numbers.
fn content() -> ColumnListContent<Numbers> {
    let column = |id: &'static str, heading: &'static str, width: ColumnWidth| ListColumn { id, heading, width, has_tooltip: false };
    ColumnListContent {
        columns: vec![
            column("kind", "", ColumnWidth::Fixed(LogicalPixels::new(24.0))),
            column("number", "Number", ColumnWidth::Fixed(LogicalPixels::new(60.0))),
            ListColumn { has_tooltip: true, ..column("text", "Text", ColumnWidth::Rest) },
        ],
        cells: |shown, position| {
            let number = shown.key_at(position).unwrap_or_default();
            let text = if number.is_multiple_of(2) { "a long text ".repeat(20) } else { "short".to_owned() };
            vec![ListCell::icon("file", "kind of file"), ListCell::text(&number.to_string()), ListCell::text(&text)]
        },
        full_text: |shown, position, id| (id == "text").then(|| format!("all of {:?}", shown.key_at(position)).into()),
    }
}

/// Returns the event of a row that is selected.
const fn selected(key: u32, change: SelectionChange) -> ColumnListEvent<u32> {
    ColumnListEvent::Selected { key, change }
}

#[test]
fn render_when_rows_are_clicked_should_say_which_and_how() {
    // Arrange
    let mut shown = ShownList::new(100..200).expect("the window opens");
    let secondary = shown.window.update(|_, app| Modifiers::secondary_key(app));
    let row = shown.bounds("numbers-row-5").center();
    let heading = shown.bounds("numbers-heading-text").center();

    // Act
    shown.click(1, Modifiers::none());
    shown.click(2, secondary);
    shown.click(3, Modifiers::shift());
    let clicked = shown.take_events();
    shown.window.simulate_mouse_down(row, MouseButton::Right, Modifiers::none());
    shown.window.simulate_mouse_down(heading, MouseButton::Right, Modifiers::none());
    let right_clicked = shown.take_events();

    // Assert
    assert_eq!(clicked, [selected(101, SelectionChange::Only), selected(102, SelectionChange::Toggle), selected(103, SelectionChange::Range)]);
    assert_eq!(
        right_clicked,
        [ColumnListEvent::ContextMenuRequested { key: Some(105), position: row }, ColumnListEvent::ContextMenuRequested { key: None, position: heading }]
    );
}

#[test]
fn key_down_when_keys_are_pressed_should_go_on_from_the_current_row() {
    // Arrange
    let mut shown = ShownList::new(0..1000).expect("the window opens");
    let heights = (shown.bounds("numbers-rows").size.height, shown.bounds("numbers-row-0").size.height);
    let page = u32::from(u16::try_from(usize::from(px(heights.0 / heights.1))).expect("a page is small"));
    shown.window.simulate_keystrokes("down up end enter");
    let without_current = shown.take_events();
    shown.select(500, SelectionChange::Only);

    // Act
    shown.window.simulate_keystrokes("up down shift-up shift-down pageup pagedown shift-pageup home end enter ctrl-a alt-down x");

    // Assert
    let (only, range) = (SelectionChange::Only, SelectionChange::Range);
    assert_eq!(without_current, [selected(0, only), selected(0, only), selected(999, only)], "nothing is selected, so there is nothing to open");
    assert!(page > 1, "{page} rows fit");
    assert_eq!(
        shown.take_events(),
        [
            selected(499, only),
            selected(501, only),
            selected(499, range),
            selected(501, range),
            selected(500 - page, only),
            selected(500 + page, only),
            selected(500 - page, range),
            selected(0, only),
            selected(999, only),
            ColumnListEvent::Activated(500),
        ]
    );
}

#[test]
fn key_down_when_the_row_is_out_of_view_should_scroll_just_as_far_as_it_takes() {
    // Arrange
    let mut shown = ShownList::new(0..1000).expect("the window opens");
    let list = shown.bounds("numbers-rows");

    // Act
    shown.window.simulate_keystrokes("end");
    let at_end = shown.row_top(999);
    shown.select(400, SelectionChange::Only);
    shown.window.simulate_keystrokes("down");
    let from_below = shown.row_top(401);
    shown.select(700, SelectionChange::Only);
    shown.window.simulate_keystrokes("up");

    // Assert
    let row_height = px(Theme::dark().metrics.list_row_height.get());
    assert_eq!(at_end.map(|top| top + row_height), Some(list.bottom()), "the last row is at the bottom");
    assert_eq!(from_below, Some(list.top()), "a row above the view comes to its top");
    assert_eq!(shown.row_top(699).map(|top| top + row_height), Some(list.bottom()), "a row below the view comes to its bottom");
}

#[test]
fn set_rows_when_rows_come_and_go_above_the_view_should_keep_the_rows_on_the_screen_in_place() {
    // Arrange
    let mut shown = ShownList::new(1000..2000).expect("the window opens");
    let list = shown.bounds("numbers-rows");
    shown.scroll_to(1500);
    let delta = gpui::ScrollDelta::Pixels(point(px(0.0), px(-7.0)));
    shown.window.simulate_event(gpui::ScrollEvent { position: list.center(), delta, ..Default::default() });
    shown.window.run_until_parked();
    let before = shown.row_top(1500);

    // Act
    shown.set_rows(0..2000, None);
    let after_more = shown.row_top(1500);
    shown.set_rows((1400..1480).chain(1498..2000), None);
    let after_fewer = shown.row_top(1500);
    shown.set_rows(5000..5100, None);
    let others = shown.rows_on_screen();

    // Assert
    assert!(before.is_some_and(|top| top > list.top() && top < list.bottom()), "{before:?}");
    assert_eq!(after_more, before);
    assert_eq!(after_fewer, before, "some of the rows in view are gone too");
    assert!(!others.is_empty(), "with none of the rows left, the list shows others");
}

/// Covers FINDFILES-020: other rows, such as those of a new search, are shown from the first one, also when the list has not been drawn since.
#[test]
fn scroll_to_top_when_other_rows_came_should_show_the_first_one() {
    // Arrange
    let mut shown = ShownList::new(0..50).expect("the window opens");
    shown.scroll_to(49);

    // Act
    shown.with_list(|list, context| {
        list.set_rows(rows(100..150), None, context);
        list.scroll_to_top(context);
    });

    // Assert
    assert_eq!(shown.rows_on_screen().first().map(String::as_str), Some("100"));
}

#[test]
fn set_rows_when_the_list_is_at_its_top_should_show_what_comes_there() {
    // Arrange
    let mut shown = ShownList::new(1000..2000).expect("the window opens");
    let list = shown.bounds("numbers-rows");

    // Act
    shown.set_rows(0..2000, None);

    // Assert
    assert_eq!(shown.row_top(0), Some(list.top()));
}

#[test]
fn set_rows_when_the_list_is_about_to_scroll_to_a_row_should_still_show_that_row() {
    // Arrange
    let mut shown = ShownList::new(1000..2000).expect("the window opens");

    // Act
    shown.with_list(|list, context| {
        list.scroll_to(1500, context);
        list.set_rows(rows(0..2000), None, context);
    });

    // Assert
    assert!(shown.rows_on_screen().contains(&"1500".to_owned()));
}

#[test]
fn rows_state_when_the_list_is_drawn_should_have_the_rows_on_the_screen_only() {
    // Arrange
    let mut shown = ShownList::new(0..1000).expect("the window opens");
    let undrawn = TestAppContext::single();

    // Act
    shown.scroll_to(500);
    let on_screen = shown.rows_on_screen();
    let (columns, first) = shown.window.update(|_, app| {
        let list = shown.owner.read(app).list.read(app);
        (list.columns_state(), list.rows_state(app).get(0).cloned())
    });
    let never_drawn = undrawn.update(|app| {
        app.set_global(ActiveTheme(Theme::dark()));
        let selection = app.new(|_| ListSelection::default());
        let focus_handle = app.focus_handle();
        let list = app.new(|_| ColumnList::new("numbers", content(), rows(0..9), move |reader| selection.read(reader), focus_handle));
        list.read(app).rows_state(app)
    });

    // Assert
    assert!(on_screen.len() > 3 && on_screen.len() < 20, "{on_screen:?}");
    assert_eq!(on_screen.last().map(String::as_str), Some("500"));
    assert_eq!(columns, json!([{ "column": "kind", "heading": "" }, { "column": "number", "heading": "Number" }, { "column": "text", "heading": "Text" }]));
    assert_eq!(first.and_then(|row| row.get("kind").cloned()), Some(json!("kind of file")), "an icon is read by what it means");
    assert_eq!(never_drawn, json!([]));
}

#[test]
fn message_when_there_are_no_rows_should_stand_in_their_place() {
    // Arrange
    let mut shown = ShownList::new(0..3).expect("the window opens");
    let message_of = |list: &mut ShownList| {
        let text = list.window.update(|_, app| list.owner.read(app).list.read(app).message().cloned());
        (text, list.window.debug_bounds("numbers-message").is_some())
    };

    // Act
    shown.set_rows(0..3, Some("Nothing."));
    let with_rows = message_of(&mut shown);
    shown.set_rows(0..0, Some("Nothing."));
    let without_rows = message_of(&mut shown);
    shown.set_rows(0..0, None);

    // Assert
    assert_eq!(with_rows, (None, false));
    assert_eq!(without_rows, (Some("Nothing.".into()), true));
    assert_eq!(message_of(&mut shown), (None, false));
}

#[test]
fn render_when_the_focus_is_in_the_list_or_its_menu_should_draw_the_selected_rows_as_used() {
    // Arrange
    let mut shown = ShownList::new(0..50).expect("the window opens");
    let colors = Theme::dark().colors;
    // The lines of the headings have the same color as a selected row.
    let count_of = |list: &mut ShownList, fill| {
        let quads = list.window.update(|drawn, _| drawn.painted_quads());
        quads.iter().filter(|quad| quad.bounds.origin.y.as_f32() > 0.0 && quad.background.as_solid() == Some(to_color(fill))).count()
    };
    shown.select(1, SelectionChange::Only);
    shown.select(4, SelectionChange::Range);

    // Act
    let focused = (count_of(&mut shown, colors.highlight_fill), count_of(&mut shown, colors.unfocused_selection_fill));
    shown.window.update(Window::blur);
    shown.window.run_until_parked();
    let elsewhere = (count_of(&mut shown, colors.highlight_fill), count_of(&mut shown, colors.unfocused_selection_fill));
    shown.with_list(|list, context| list.set_context_menu_open(true, context));
    let in_menu = (count_of(&mut shown, colors.highlight_fill), count_of(&mut shown, colors.unfocused_selection_fill));

    // Assert
    assert_eq!((focused, elsewhere, in_menu), ((4, 0), (0, 4), (4, 0)));
}

/// Covers ERRORLIST-028: only a text that is cut off has a tooltip.
#[test]
fn render_when_the_pointer_rests_on_a_text_should_show_all_of_it_if_it_is_cut_off() {
    // Arrange
    let mut shown = ShownList::new(0..50).expect("the window opens");
    let mut has_tooltip_at = |selector: &str| {
        let position = shown.bounds(selector).center();
        shown.window.simulate_mouse_move(position, None, Modifiers::none());
        shown.window.executor().advance_clock(Duration::from_secs(1));
        shown.window.run_until_parked();
        let is_shown = shown.window.debug_bounds("tooltip").is_some();
        shown.window.simulate_mouse_move(point(px(390.0), px(2.0)), None, Modifiers::none());
        shown.window.executor().advance_clock(Duration::from_secs(1));
        shown.window.run_until_parked();
        is_shown
    };

    // Act
    let (cut_off, fits, without_tooltip) = (has_tooltip_at("numbers-row-2-text"), has_tooltip_at("numbers-row-3-text"), has_tooltip_at("numbers-row-2-number"));

    // Assert
    assert_eq!((cut_off, fits, without_tooltip), (true, false, false));
}

/// The context menu opens at the pointer, so a tooltip would cover it.
#[test]
fn set_context_menu_open_when_a_tooltip_is_shown_or_about_to_be_should_leave_none() {
    for before_the_menu in [Duration::from_millis(200), Duration::from_secs(1)] {
        // Arrange
        let mut shown = ShownList::new(0..50).expect("the window opens");
        let position = shown.bounds("numbers-row-2-text").center();
        shown.window.simulate_mouse_move(position, None, Modifiers::none());
        shown.window.executor().advance_clock(before_the_menu);
        shown.window.run_until_parked();

        // Act
        shown.with_list(|list, context| list.set_context_menu_open(true, context));
        shown.window.executor().advance_clock(Duration::from_secs(1));
        shown.window.run_until_parked();

        // Assert
        assert_eq!(shown.window.debug_bounds("tooltip"), None, "the menu opened after {before_the_menu:?}");
    }
}

/// Covers ERRORLIST-003: the headings stand over their columns, also beside a scroll bar.
#[test]
fn render_when_the_rows_do_not_fit_should_keep_the_headings_over_the_columns() {
    for count in [3, 1000] {
        // Arrange
        let mut shown = ShownList::new(0..count).expect("the window opens");
        shown.window.simulate_resize(size(px(700.0), px(500.0)));
        shown.window.run_until_parked();

        // Act
        let heading = shown.bounds("numbers-heading-text");
        let cell = shown.bounds("numbers-row-1-text");
        let has_scroll_bar = shown.window.debug_bounds("numbers-scroll-bar").is_some();

        // Assert
        assert!(cell.left() >= heading.left() && cell.right() <= heading.right(), "{count} rows: {cell:?} under {heading:?}");
        assert_eq!(has_scroll_bar, count > 3);
    }
}

/// Covers CTXMENU-010: Shift+F10 and the menu key ask for the context menu of the row that was selected last, directly below it at the left edge of the list. A
/// row that is out of view is scrolled into it first.
#[test]
fn key_down_when_the_context_menu_is_asked_for_should_ask_for_it_below_the_selected_row() {
    for (key, number) in [("shift-f10", 3), ("menu", 3), ("menu", 701), ("shift-f10", 999), ("menu", 999)] {
        // Arrange
        let mut shown = ShownList::new(0..1000).expect("the window opens");
        let list = shown.bounds("numbers-rows");
        shown.scroll_to(705);
        shown.select(number, SelectionChange::Only);
        let _before = shown.take_events();

        // Act
        shown.window.simulate_keystrokes(key);
        shown.window.run_until_parked();

        // Assert
        let events = shown.take_events();
        let [ColumnListEvent::ContextMenuRequested { key: Some(asked), position }] = events[..] else { panic!("{key} on {number}: {events:?}") };
        let top = shown.row_top(number).expect("the row is in view");
        let bottom = top + px(Theme::dark().metrics.list_row_height.get());
        assert!(top >= list.top() && bottom <= list.bottom(), "{key} on {number}: the row at {top:?} is not wholly in {list:?}");
        assert_eq!((asked, position.x), (number, list.left()), "{key} on {number}");
        assert!((position.y - bottom).abs() < px(1.0), "{key} on {number}: {position:?} is not below the row, which ends at {bottom:?}");
    }
}

/// Covers CTXMENU-010: while nothing is selected the menu is that of no row, at the top of the rows, and with other keys held nothing is asked for.
#[test]
fn key_down_when_nothing_is_selected_or_other_keys_are_held_should_ask_for_no_row() {
    // Arrange
    let mut shown = ShownList::new(0..1000).expect("the window opens");
    let list = shown.bounds("numbers-rows");

    // Act
    shown.window.simulate_keystrokes("menu");
    let without_selection = shown.take_events();
    shown.select(3, SelectionChange::Only);
    shown.window.simulate_keystrokes("f10 ctrl-shift-f10 alt-shift-f10 ctrl-menu alt-menu cmd-menu");

    // Assert
    assert_eq!(without_selection, [ColumnListEvent::ContextMenuRequested { key: None, position: list.origin }]);
    assert_eq!(shown.take_events(), []);
}
