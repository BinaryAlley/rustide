//! Integration tests for what a [`ColumnList`] that shows a tree needs: fold marks, an icon before a text, and a text at the right of its column
//! (TESTEXP-020, TESTEXP-022).

use std::{cell::RefCell, rc::Rc, sync::Arc};

use gpui::{
    AppContext as _, Bounds, Context, Entity, IntoElement, Modifiers, ParentElement as _, Pixels, Render, Styled as _, TestAppContext, VisualTestContext,
    Window, div, px,
};
use rustide_theme::{LogicalPixels, Theme};
use rustide_user_interface::{
    ActiveTheme, CellTone, ColumnList, ColumnListContent, ColumnListEvent, ColumnListPointerEvent, ColumnWidth, ListCell, ListColumn, ListRows, ListSelection,
    RowExpansion,
};
use serde_json::json;

use crate::undo_shell::bounds_of;

/// A row of the tree: its level, how it is folded, its name and its duration.
type Branch = (usize, RowExpansion, &'static str, &'static str);

/// The rows of a tree, each its own key.
#[derive(Debug, Clone)]
struct Branches(Arc<[Branch]>);

impl ListRows for Branches {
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

/// What the list told its owner, in that order.
type ToldEvents = Rc<RefCell<Vec<ColumnListEvent<usize>>>>;

/// A window with the list.
struct TreeWindow {
    /// The list.
    list: Entity<ColumnList<Branches>>,
    /// What is selected.
    _selection: Entity<ListSelection<Branches>>,
}

impl Render for TreeWindow {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        div().w(px(400.0)).h(px(200.0)).child(self.list.clone())
    }
}

/// The rows of every test: a group that is unfolded, a test in it, and a group that is folded.
const ROWS: [Branch; 3] = [
    (0, RowExpansion::Expanded, "CartTests (1)", "1.2 sec"),
    (1, RowExpansion::None, "Adds_the_price", "4 ms"),
    (0, RowExpansion::Collapsed, "Orders (2)", ""),
];

/// Returns a column with the tree and one with a duration at its right.
fn content() -> ColumnListContent<Branches> {
    let column = |id: &'static str, heading: &'static str, width: ColumnWidth| ListColumn { id, heading, width, has_tooltip: false };
    ColumnListContent {
        columns: vec![column("test", "Test", ColumnWidth::Rest), column("duration", "Duration", ColumnWidth::Fixed(LogicalPixels::new(75.0)))],
        cells: |rows: &Branches, position| {
            let (level, expansion, name, duration) = rows.0.get(position).copied().unwrap_or((0, RowExpansion::None, "", ""));
            vec![
                ListCell::text(name).at_level(level).in_tree(expansion).with_leading_icon("file"),
                ListCell::text(duration).aligned_right().with_tone(CellTone::Faded),
            ]
        },
        full_text: |_, _, _| None,
    }
}

/// Returns the drawn list with what it tells its owner.
fn shown_tree() -> (Entity<TreeWindow>, ToldEvents, VisualTestContext) {
    shown_tree_as(|list| list)
}

/// Returns what [`shown_tree`] does, with the list as `adapt` returns it.
fn shown_tree_as(adapt: fn(ColumnList<Branches>) -> ColumnList<Branches>) -> (Entity<TreeWindow>, ToldEvents, VisualTestContext) {
    let mut context = TestAppContext::single();
    context.update(|app| app.set_global(ActiveTheme(Theme::dark())));
    let events = Rc::new(RefCell::new(Vec::new()));
    let recorded = Rc::clone(&events);
    let (tree_window, window) = context.add_window_view(move |_, view_context| {
        let selection = view_context.new(|_| ListSelection::default());
        let (selected, focus_handle) = (selection.clone(), view_context.focus_handle());
        let list = view_context.new(|_| adapt(ColumnList::new("tree", content(), Branches(Arc::new(ROWS)), move |app| selected.read(app), focus_handle)));
        view_context.subscribe(&list, move |_, _, event: &ColumnListEvent<usize>, _| recorded.borrow_mut().push(*event)).detach();
        TreeWindow { list, _selection: selection }
    });
    let window = window.clone();
    (tree_window, events, window)
}

/// Returns where the element `selector` is drawn.
fn bounds(window: &mut VisualTestContext, selector: &'static str) -> Bounds<Pixels> {
    bounds_of(window, selector)
}

/// Covers TESTEXP-020: a row has the arrow that folds it, then its icon, then its name, and all of it is further in for each level. A row that cannot be
/// folded has the room of the arrow, so that its icon stands under those of its level.
#[test]
fn render_when_cells_are_of_a_tree_should_draw_the_fold_mark_the_icon_and_the_name_in_that_order() {
    // Arrange
    let (_tree_window, _events, mut window) = shown_tree();
    let indent = px(Theme::dark().metrics.list_level_indent.get());

    // Act
    let group_fold = bounds(&mut window, "tree-row-0-fold");
    let group_icon = bounds(&mut window, "tree-row-0-test-icon");
    let group_name = bounds(&mut window, "tree-row-0-test-text");
    let test_icon = bounds(&mut window, "tree-row-1-test-icon");
    let test_name = bounds(&mut window, "tree-row-1-test-text");
    let folded_group_fold = bounds(&mut window, "tree-row-2-fold");

    // Assert
    assert!(group_fold.center().x < group_icon.left() + px(1.0), "fold mark {group_fold:?}, icon {group_icon:?}");
    assert!(group_icon.right() < group_name.left(), "icon {group_icon:?}, name {group_name:?}");
    assert_eq!(test_icon.left() - group_icon.left(), indent);
    assert_eq!(test_name.left() - group_name.left(), indent);
    assert_eq!(folded_group_fold.left(), group_fold.left());
    assert!(window.debug_bounds("tree-row-1-fold").is_none(), "a row that cannot be folded has no fold mark");
}

/// Covers TESTEXP-020 and TESTEXP-027: a click on the arrow of a group folds or unfolds it, which the owner does when the row is activated; nothing is
/// selected by it.
#[test]
fn render_when_the_fold_mark_is_clicked_should_activate_the_row_and_select_nothing() {
    // Arrange
    let (_tree_window, events, mut window) = shown_tree();
    let fold = bounds(&mut window, "tree-row-2-fold").center();

    // Act
    window.simulate_click(fold, Modifiers::none());

    // Assert
    assert_eq!(events.take(), [ColumnListEvent::Activated(2)]);
}

/// Covers ERRORLIST-029: a list whose rows do something else when they are activated tells its owner of a click on the arrow by itself.
#[test]
fn with_fold_clicks_when_the_fold_mark_is_clicked_should_not_activate_the_row() {
    // Arrange
    let mut context = TestAppContext::single();
    context.update(|app| app.set_global(ActiveTheme(Theme::dark())));
    let (activated, folded) = (Rc::new(RefCell::new(Vec::new())), Rc::new(RefCell::new(Vec::new())));
    let (told, told_apart) = (Rc::clone(&activated), Rc::clone(&folded));
    let (_tree_window, window) = context.add_window_view(move |_, view_context| {
        let selection = view_context.new(|_| ListSelection::default());
        let (selected, focus_handle) = (selection.clone(), view_context.focus_handle());
        let list =
            view_context.new(|_| ColumnList::new("tree", content(), Branches(Arc::new(ROWS)), move |app| selected.read(app), focus_handle).with_fold_clicks());
        view_context.subscribe(&list, move |_, _, event: &ColumnListEvent<usize>, _| told.borrow_mut().push(*event)).detach();
        let on_pointer = move |_: &mut TreeWindow, _: Entity<_>, event: &ColumnListPointerEvent<usize>, _: &mut Context<'_, TreeWindow>| {
            if let ColumnListPointerEvent::ExpanderClicked(key) = event {
                told_apart.borrow_mut().push(*key);
            }
        };
        view_context.subscribe(&list, on_pointer).detach();
        TreeWindow { list, _selection: selection }
    });
    let mut window = window.clone();
    let fold = bounds(&mut window, "tree-row-2-fold").center();

    // Act
    window.simulate_click(fold, Modifiers::none());

    // Assert
    assert_eq!((activated.take(), folded.take()), (Vec::new(), vec![2]));
}

/// Covers MEMPROF-061: a list whose rows do something else when they are opened tells a click on the arrow by an event of its own.
#[test]
fn render_when_folds_are_told_apart_should_not_activate_the_row_for_a_click_on_its_fold_mark() {
    // Arrange
    let (tree_window, events, mut window) = shown_tree_as(ColumnList::with_fold_clicks);
    let folded = Rc::new(RefCell::new(Vec::new()));
    let recorded = Rc::clone(&folded);
    window.update(|_, app| {
        let list = tree_window.read(app).list.clone();
        app.subscribe(&list, move |_, event: &ColumnListPointerEvent<usize>, _| recorded.borrow_mut().push(*event)).detach();
    });
    let fold = bounds(&mut window, "tree-row-2-fold").center();

    // Act
    window.simulate_click(fold, Modifiers::none());

    // Assert
    assert!(folded.take().contains(&ColumnListPointerEvent::ExpanderClicked(2)));
    assert!(events.take().is_empty(), "the row is neither opened nor selected");
}

/// Covers TESTEXP-022: the duration stands at the right of its column, whatever its length.
#[test]
fn render_when_a_cell_is_aligned_right_should_end_its_text_at_the_right_of_its_column() {
    // Arrange
    let (_tree_window, _events, mut window) = shown_tree();
    let inset = px(Theme::dark().metrics.list_cell_inset.get());

    // Act
    let heading = bounds(&mut window, "tree-heading-duration");
    let long = bounds(&mut window, "tree-row-0-duration-text");
    let short = bounds(&mut window, "tree-row-1-duration-text");

    // Assert
    assert_eq!(long.right(), short.right());
    assert!(short.left() > long.left(), "long {long:?}, short {short:?}");
    assert!(heading.right() - long.right() <= inset + px(1.0) && long.right() < heading.right(), "heading {heading:?}, text {long:?}");
}

/// Covers TESTEXP-112: the state has the text of each cell as before, whatever stands before it.
#[test]
fn rows_state_when_cells_are_of_a_tree_should_have_their_texts() {
    // Arrange
    let (tree_window, _events, mut window) = shown_tree();

    // Act
    let state = window.update(|_, app| tree_window.read(app).list.read(app).rows_state(app));

    // Assert
    assert_eq!(state.get(0), Some(&json!({ "test": "CartTests (1)", "duration": "1.2 sec" })));
}

/// Covers DEBUGRUN-118: a context menu that a key asks for opens at the left edge of the list, directly below its row, or at the top of the rows without one.
#[test]
fn menu_place_when_a_row_is_given_should_be_directly_below_it() {
    // Arrange
    let (tree_window, _events, mut window) = shown_tree();
    let rows = bounds(&mut window, "tree-rows");
    let row = bounds(&mut window, "tree-row-1");

    // Act
    let places = window.update(|_, app| [Some(1), None, Some(9)].map(|key| tree_window.read(app).list.read(app).menu_place(key, app)));

    // Assert
    assert_eq!(places, [row.bottom_left(), rows.origin, rows.origin]);
}
