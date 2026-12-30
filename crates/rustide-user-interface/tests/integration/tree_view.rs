//! Integration tests for [`TreeView`], drawn in a headless window.

use std::{cell::RefCell, collections::BTreeSet, ops::Range, rc::Rc, time::Duration};

use gpui::{
    Bounds, Entity, KeyDownEvent, Keystroke, Modifiers, MouseButton, ScaledPixels, ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext, point, px, size,
};
use rustide_commands::{Command, CommandId};
use rustide_text::ByteOffset;
use rustide_theme::{LogicalPixels, Theme, ThemeColor};
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, ListScrollBar, RowExpansion, SelectionChange, TreeRow, TreeRowButton, TreeView, TreeViewEvent, to_color,
};

/// Returns `count` rows at alternating depths.
fn rows(count: usize) -> Vec<TreeRow> {
    (0..count)
        .map(|index| TreeRow {
            expansion: if index % 2 == 0 { RowExpansion::Collapsed } else { RowExpansion::Expanded },
            is_bold: index == 0,
            ..TreeRow::new(index % 3, format!("Row {index}"), "file")
        })
        .collect()
}

/// Returns the vertical middle of row `index`, in window coordinates, when the list is not scrolled.
fn row_middle(index: u16) -> gpui::Pixels {
    let height = Theme::dark().metrics.tree_row_height.get();
    px(f32::from(index).mul_add(height, height / 2.0))
}

#[test]
fn render_when_rows_are_clicked_should_report_which_row_and_how() {
    // Arrange
    let mut context = TestAppContext::single();
    let (tree_view, window) = context.add_window_view(|_, _| TreeView::new());
    let events = Rc::new(RefCell::new(Vec::new()));
    let recorded = Rc::clone(&events);
    window.update(|_, app| {
        app.subscribe(&tree_view, move |_, event: &TreeViewEvent, _| recorded.borrow_mut().push(*event)).detach();
        tree_view.update(app, |view, view_context| view.set_rows(rows(10_000), Some(3), view_context));
    });
    window.run_until_parked();

    // Act
    window.simulate_click(point(px(120.0), row_middle(2)), Modifiers::none());
    window.simulate_mouse_down(point(px(120.0), row_middle(4)), MouseButton::Right, Modifiers::none());
    window.simulate_click(point(px(10.0), row_middle(0)), Modifiers::none());
    window.run_until_parked();

    // Assert
    let events = events.borrow();
    assert!(events.contains(&TreeViewEvent::Selected(2)), "events: {events:?}");
    assert!(events.iter().any(|event| matches!(event, TreeViewEvent::ContextMenuRequested { index: 4, .. })), "events: {events:?}");
    assert!(events.contains(&TreeViewEvent::Toggled(0)), "events: {events:?}");
}

/// Covers FILEOP-140: a click with Shift or Ctrl is told apart only in a tree in which several rows can be selected.
#[test]
fn click_when_a_modifier_is_held_should_report_the_change_only_where_several_rows_can_be_selected() {
    for selects_several in [true, false] {
        // Arrange
        let mut context = TestAppContext::single();
        let (tree_view, window) = context.add_window_view(|_, _| if selects_several { TreeView::new().with_several_selected() } else { TreeView::new() });
        let events = Rc::new(RefCell::new(Vec::new()));
        let recorded = Rc::clone(&events);
        let control = window.update(|_, app| {
            app.subscribe(&tree_view, move |_, event: &TreeViewEvent, _| recorded.borrow_mut().push(*event)).detach();
            tree_view.update(app, |view, view_context| view.set_rows(rows(10), Some(3), view_context));
            Modifiers::secondary_key(app)
        });
        window.run_until_parked();

        // Act
        window.simulate_click(point(px(120.0), row_middle(2)), control);
        window.simulate_click(point(px(120.0), row_middle(4)), Modifiers::shift());
        window.run_until_parked();

        // Assert
        let of_several = [
            TreeViewEvent::SelectionChanged { index: 2, change: SelectionChange::Toggle },
            TreeViewEvent::SelectionChanged { index: 4, change: SelectionChange::Range },
        ];
        let expected = if selects_several { of_several } else { [TreeViewEvent::Selected(2), TreeViewEvent::Selected(4)] };
        assert_eq!(*events.borrow(), expected, "several: {selects_several}");
    }
}

#[test]
fn set_rows_when_selection_is_out_of_range_should_select_nothing_and_still_draw() {
    // Arrange
    let mut context = TestAppContext::single();
    let (tree_view, window) = context.add_window_view(|_, _| TreeView::new());

    // Act
    window.update(|_, app| {
        tree_view.update(app, |view, view_context| {
            view.set_rows(rows(50), Some(500), view_context);
            view.set_context_row(Some(7), view_context);
            view.set_selected(Some(60), view_context);
            view.scroll_to_row(40);
        });
    });
    window.run_until_parked();

    // Assert
    let description = window.update(|_, app| format!("{:?}", tree_view.read(app)));
    assert!(description.contains("selected: None"), "view: {description}");
    assert!(description.contains("context_row: Some(7)"), "view: {description}");
}

/// Returns where the highlights behind the matching letters of rows are painted, from the top and the left.
fn painted_highlights(window: &mut VisualTestContext) -> Vec<Bounds<ScaledPixels>> {
    let fill = to_color(Theme::dark().colors.search_match_fill);
    let quads = window.update(|drawn, _| drawn.painted_quads());
    let mut highlights: Vec<Bounds<ScaledPixels>> = quads.iter().filter(|quad| quad.background.as_solid() == Some(fill)).map(|quad| quad.bounds).collect();
    highlights.sort_by(|first, second| {
        first.origin.y.as_f32().total_cmp(&second.origin.y.as_f32()).then(first.origin.x.as_f32().total_cmp(&second.origin.x.as_f32()))
    });
    highlights
}

/// Covers SESEARCH-043 and THEMEDARK-118: the matching letters have a box behind them, as wide as they are.
#[test]
fn render_when_rows_have_highlights_should_paint_a_box_behind_the_matching_letters() {
    // Arrange
    let mut context = TestAppContext::single();
    let (tree_view, window) = context.add_window_view(|_, _| TreeView::new());
    let range = |start: usize, end: usize| -> Range<ByteOffset> { ByteOffset::new(start)..ByteOffset::new(end) };
    let mut highlighted_rows = rows(3);
    highlighted_rows[1].text = "\u{c9}tatCustomer.cs".into();
    highlighted_rows[1].highlights = vec![range(0, 2), range(5, 13)];
    window.run_until_parked();
    let before = painted_highlights(window);

    // Act
    window.update(|_, app| tree_view.update(app, |view, view_context| view.set_rows(highlighted_rows, None, view_context)));
    window.run_until_parked();

    // Assert
    let highlights = painted_highlights(window);
    let [first, second] = highlights.as_slice() else { panic!("one box per highlight: {highlights:?}") };
    let scale_factor = window.update(|drawn, _| drawn.scale_factor());
    let row_height = Theme::dark().metrics.tree_row_height.get() * scale_factor;
    let letter = first.size.width.as_f32();
    let close = |left: f32, right: f32| (left - right).abs() < letter / 2.0;
    assert!(before.is_empty(), "nothing is highlighted in a row without highlights: {before:?}");
    for highlight in [first, second] {
        let center = highlight.center().y.as_f32();
        assert!(center > row_height && center < 2.0 * row_height, "only the second row has highlights: {highlight:?}");
    }
    assert!(close(second.size.width.as_f32(), 8.0 * letter), "eight letters and one: {highlights:?}");
    assert!(close(second.origin.x.as_f32(), first.origin.x.as_f32() + 4.0 * letter), "four letters further on: {highlights:?}");
}

/// Covers SESEARCH-069: only the rows in view are built, however many there are.
#[test]
fn set_row_source_when_there_are_very_many_rows_should_build_only_those_in_view() {
    // Arrange
    const ROW_COUNT: usize = 1_000_000;
    let mut context = TestAppContext::single();
    let (tree_view, window) = context.add_window_view(|_, _| TreeView::new());
    let built = Rc::new(RefCell::new(Vec::new()));
    let recorded = Rc::clone(&built);
    let build_rows = move |range: Range<usize>, _: &gpui::App| {
        recorded.borrow_mut().push(range.clone());
        rows(range.len())
    };

    // Act
    window.update(|_, app| tree_view.update(app, |view, view_context| view.set_row_source(ROW_COUNT, build_rows, None, view_context)));
    window.run_until_parked();
    window.update(|_, app| {
        tree_view.update(app, |view, view_context| {
            view.scroll_to_row(ROW_COUNT / 2);
            view.set_selected(Some(ROW_COUNT / 2), view_context);
        });
    });
    window.run_until_parked();

    // Assert
    let ranges = built.borrow();
    assert!(ranges.iter().any(|range| range.contains(&(ROW_COUNT / 2))), "ranges: {ranges:?}");
    assert!(ranges.iter().all(|range| range.len() < 1_000), "a window shows fewer rows than that: {ranges:?}");
}

#[test]
fn set_scroll_offset_when_a_row_was_about_to_be_shown_should_go_to_the_offset_instead() {
    // Arrange
    let mut context = TestAppContext::single();
    let (tree_view, window) = context.add_window_view(|_, _| TreeView::new());
    let offset = |drawn: &mut VisualTestContext| drawn.update(|_, app| tree_view.read(app).scroll_offset());
    window.update(|_, app| tree_view.update(app, |view, view_context| view.set_rows(rows(1_000), None, view_context)));
    window.run_until_parked();
    window.update(|_, app| {
        tree_view.update(app, |view, view_context| {
            view.scroll_to_row(500);
            view_context.notify();
        });
    });
    window.run_until_parked();
    let scrolled = offset(window);

    // Act
    window.update(|_, app| {
        tree_view.update(app, |view, view_context| {
            view.scroll_to_row(900);
            view.set_scroll_offset(gpui::Point::default());
            view_context.notify();
        });
    });
    window.run_until_parked();

    // Assert
    let top = offset(window);
    window.update(|_, app| {
        tree_view.update(app, |view, view_context| {
            view.set_scroll_offset(scrolled);
            view_context.notify();
        });
    });
    window.run_until_parked();
    assert!(scrolled.y < px(0.0), "the rows were scrolled: {scrolled:?}");
    assert_eq!(top, gpui::Point::default());
    assert_eq!(offset(window), scrolled);
}

/// Returns the middles, from the top, of what `window` paints in `color`.
fn painted_middles(window: &mut VisualTestContext, color: ThemeColor) -> Vec<f32> {
    let fill = to_color(color);
    let quads = window.update(|drawn, _| drawn.painted_quads());
    quads.iter().filter(|quad| quad.background.as_solid() == Some(fill)).map(|quad| quad.bounds.center().y.as_f32()).collect()
}

/// Covers OPTIONS-020 and OPTIONS-031: the tree of a dialog has lower rows on the dialog's fill, and the chevron of a red row is red too.
#[test]
fn set_not_implemented_rows_when_the_tree_has_names_only_should_wash_only_the_chevrons_of_those_rows() {
    // Arrange
    let theme = Theme::dark();
    let mut context = TestAppContext::single();
    let (tree_view, window) = context.add_window_view(|_, _| TreeView::new().with_names_only());
    window.update(|_, app| tree_view.update(app, |view, view_context| view.set_rows(rows(6), None, view_context)));
    window.run_until_parked();
    let washed_before = painted_middles(window, theme.colors.not_implemented_icon_wash);

    // Act
    window.update(|_, app| tree_view.update(app, |view, view_context| view.set_not_implemented_rows(BTreeSet::from([1, 4]), view_context)));
    window.run_until_parked();

    // Assert
    let washed = painted_middles(window, theme.colors.not_implemented_icon_wash);
    let row_height = theme.metrics.options_tree_row_height.get() * window.update(|drawn, _| drawn.scale_factor());
    let washed_rows: Vec<bool> =
        (0_u8..6).map(|row| washed.iter().any(|middle| (f32::from(row)..f32::from(row) + 1.0).contains(&(middle / row_height)))).collect();
    assert_eq!(washed_before, Vec::<f32>::new());
    assert_eq!((washed.len(), washed_rows), (2, vec![false, true, false, false, true, false]));
    assert_eq!(painted_middles(window, theme.colors.dialog_fill).len(), 1, "the rows stand on the dialog's fill");
}

/// Covers SETREE-014 and OPTIONS-024: the scroll bar comes and goes with the rows, without anything else that draws the tree again.
#[test]
fn set_rows_when_the_rows_stop_fitting_should_show_the_scroll_bar_at_once() {
    // Arrange
    let mut context = TestAppContext::single();
    let (tree_view, window) = context.add_window_view(|_, _| TreeView::new());

    // Act
    let shown = [3, 500, 3].map(|count| {
        window.update(|_, app| tree_view.update(app, |view, view_context| view.set_rows(rows(count), None, view_context)));
        window.run_until_parked();
        window.debug_bounds("tree-scroll-bar").is_some()
    });

    // Assert
    assert_eq!(shown, [false, true, false]);
}

/// Covers AGENTS.md rule 45 and GITCHANGES-004: a tree's scroll bar can have its own debug selector, apart from the tree's name and rows.
#[test]
fn set_rows_when_the_scroll_bar_has_its_own_name_should_show_it_under_that_name_when_the_rows_do_not_fit() {
    // Arrange
    let mut context = TestAppContext::single();
    let (tree_view, window) = context.add_window_view(|_, _| TreeView::new().with_name("changes-rows").with_scroll_bar_name("changes-tree-scroll-bar"));

    // Act
    let shown = [3, 500].map(|count| {
        window.update(|_, app| tree_view.update(app, |view, view_context| view.set_rows(rows(count), None, view_context)));
        window.run_until_parked();
        (window.debug_bounds("changes-rows-scroll-bar").is_some(), window.debug_bounds("changes-tree-scroll-bar").is_some())
    });

    // Assert
    assert_eq!(shown, [(false, false), (false, true)]);
}

/// Covers SETREE-043: what lies over an icon has its place and size.
#[test]
fn render_when_a_row_has_an_icon_overlay_should_draw_it_over_the_icon() {
    // Arrange
    let mut context = TestAppContext::single();
    let (tree_view, window) = context.add_window_view(|_, _| TreeView::new());
    let row = TreeRow { icon_overlay: Some("linked-file-arrow"), ..TreeRow::new(1, "linked", "file") };

    // Act
    window.update(|_, app| tree_view.update(app, |view, view_context| view.set_rows(vec![row], None, view_context)));
    window.run_until_parked();

    // Assert
    let overlay = window.debug_bounds("icon-linked-file-arrow");
    assert!(overlay.is_some());
    assert_eq!(overlay, window.debug_bounds("icon-file"));
}

/// Covers SETREE-008 and SETREE-042: a row without an icon leaves its place empty, so its text starts where that of other rows at its depth does.
#[test]
fn render_when_a_row_has_no_icon_should_start_its_text_where_other_rows_do() {
    // Arrange
    let mut context = TestAppContext::single();
    let (tree_view, window) = context.add_window_view(|_, _| TreeView::new());
    let shown = vec![TreeRow::new(1, "with", "file"), TreeRow::new(1, "without", None)];

    // Act
    window.update(|_, app| tree_view.update(app, |view, view_context| view.set_rows(shown, None, view_context)));
    window.run_until_parked();

    // Assert
    let [with, without] = ["tree-row-0-text", "tree-row-1-text"].map(|text| window.debug_bounds(text).expect("the row is drawn"));
    let icon = window.debug_bounds("icon-file").expect("one row has the icon");
    assert_eq!(with.left(), without.left());
    assert!(icon.bottom() <= without.top(), "only the first row has an icon: {icon:?}");
}

/// A name that is wider than the windows of these tests.
const LONG_NAME: &str = "A name of a row that is so long that no window of these tests is wide enough to show the whole of it at once.txt";

/// Returns a window of `width` by `height` with a tree that scrolls to the side and shows `rows`.
fn side_scrolling_tree(context: &mut TestAppContext, rows: Vec<TreeRow>, (width, height): (f32, f32)) -> (Entity<TreeView>, &mut VisualTestContext) {
    context.update(|app| app.set_global(ActiveTheme(Theme::dark())));
    let (tree_view, window) = context.add_window_view(|_, _| TreeView::new().with_side_scrolling());
    window.simulate_resize(size(px(width), px(height)));
    window.update(|_, app| tree_view.update(app, |view, view_context| view.set_rows(rows, None, view_context)));
    window.run_until_parked();
    (tree_view, window)
}

/// Turns a wheel to the side over the first row of the tree in `window`, by `distance`, which is less than zero to see more of the right.
fn turn_to_the_side(window: &mut VisualTestContext, distance: f32) {
    window.simulate_event(ScrollEvent {
        position: point(px(120.0), row_middle(0)),
        delta: ScrollDelta::Pixels(point(px(distance), px(0.0))),
        ..ScrollEvent::default()
    });
    window.run_until_parked();
}

/// Covers SETREE-039: the horizontal scroll bar shows while a row in view is too wide, at the bottom and as high as the vertical one is wide.
#[test]
fn render_when_a_row_in_view_is_wider_than_the_tree_should_show_the_horizontal_scroll_bar() {
    // Arrange
    let mut context = TestAppContext::single();
    let (tree_view, window) = side_scrolling_tree(&mut context, rows(3), (300.0, 200.0));
    let with_short_rows = window.debug_bounds("tree-horizontal-scroll-bar").is_some();
    let mut long_rows = rows(3);
    long_rows[2].text = LONG_NAME.into();

    // Act
    window.update(|_, app| tree_view.update(app, |view, view_context| view.set_rows(long_rows, None, view_context)));
    window.run_until_parked();

    // Assert
    let bar = window.debug_bounds("tree-horizontal-scroll-bar").expect("a row is too wide");
    let has_vertical_bar = window.debug_bounds("tree-scroll-bar").is_some();
    window.update(|_, app| tree_view.update(app, |view, view_context| view.set_rows(Vec::new(), None, view_context)));
    window.run_until_parked();
    assert!(!with_short_rows, "every row fits");
    assert_eq!((bar.left(), bar.right(), bar.bottom()), (px(0.0), px(300.0), px(200.0)));
    assert_eq!(bar.size.height, px(ListScrollBar::WIDTH));
    assert!(!has_vertical_bar, "the rows are not taller than the tree");
    assert!(window.debug_bounds("tree-horizontal-scroll-bar").is_none(), "there are no rows any more");
}

/// Covers SETREE-039 and THEMEDARK-126: the square between the two scroll bars is there only when both show. It begins where they end, is as wide as the one
/// and as high as the other, and is painted in a color of its own.
#[test]
fn render_when_both_scroll_bars_show_should_have_a_square_between_them() {
    for (case, row_count, first_name, has_square) in
        [("both", 300, LONG_NAME, true), ("only the horizontal one", 3, LONG_NAME, false), ("only the vertical one", 300, "short", false)]
    {
        // Arrange
        let mut context = TestAppContext::single();
        let mut shown = rows(row_count);
        shown[0].text = first_name.into();

        // Act
        let (_view, window) = side_scrolling_tree(&mut context, shown, (300.0, 200.0));

        // Assert
        let [square, across, down] = ["tree-scroll-bar-corner", "tree-horizontal-scroll-bar", "tree-scroll-bar"].map(|part| window.debug_bounds(part));
        assert_eq!(square.is_some(), has_square, "{case}: {square:?}");
        let color = to_color(Theme::dark().colors.scroll_bar_corner);
        let (quads, scale) = window.update(|drawn, _| (drawn.painted_quads(), drawn.scale_factor()));
        let painted: Vec<_> = quads.iter().filter(|quad| quad.background.as_solid() == Some(color)).map(|quad| quad.bounds).collect();
        assert_eq!(painted, square.map(|bounds| bounds.scale(scale)).into_iter().collect::<Vec<_>>(), "{case}");
        if let Some(bounds) = square {
            let (across, down) = (across.expect("a row is too wide"), down.expect("there are many rows"));
            assert_eq!((bounds.left(), bounds.top()), (across.right(), down.bottom()), "{case}: both bars end before it");
            assert_eq!((bounds.size.width, bounds.size.height), (down.size.width, across.size.height), "{case}");
            assert_eq!((bounds.right(), bounds.bottom()), (px(300.0), px(200.0)), "{case}");
        }
    }
}

/// Covers SETREE-013 and SETREE-039: a tree that does not ask for it has no horizontal scroll bar, as the trees of other windows.
#[test]
fn render_when_a_tree_does_not_scroll_to_the_side_should_have_no_horizontal_scroll_bar() {
    // Arrange
    let mut context = TestAppContext::single();
    let (tree_view, window) = context.add_window_view(|_, _| TreeView::new());
    window.simulate_resize(size(px(300.0), px(200.0)));

    // Act
    window.update(|_, app| tree_view.update(app, |view, view_context| view.set_rows(vec![TreeRow::new(0, LONG_NAME, "file")], None, view_context)));
    window.run_until_parked();

    // Assert
    let text = window.debug_bounds("tree-row-0-text").expect("the row is drawn");
    assert!(window.debug_bounds("tree-horizontal-scroll-bar").is_none());
    assert!(text.right() <= px(300.0), "its text ends inside the tree: {text:?}");
}

/// Covers SETREE-013 and SETREE-039: a wheel to the side moves whole rows as far as the end of the widest one, while the look of the selected one spans the
/// tree.
#[test]
fn scroll_to_the_side_when_a_row_is_too_wide_should_move_the_rows_up_to_its_end() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut shown = rows(3);
    shown[1].text = LONG_NAME.into();
    let (tree_view, window) = side_scrolling_tree(&mut context, shown, (300.0, 200.0));
    window.update(|_, app| tree_view.update(app, |view, view_context| view.set_selected(Some(1), view_context)));
    window.run_until_parked();
    let places = |drawn: &mut VisualTestContext| {
        ["tree-row-0-chevron", "tree-row-0-text", "tree-row-1-text", "tree-row-1"].map(|part| drawn.debug_bounds(part).expect("it is drawn"))
    };
    let before = places(window);

    // Act
    turn_to_the_side(window, -40.0);
    let after = places(window);
    turn_to_the_side(window, -10_000.0);
    let at_the_end = places(window);
    turn_to_the_side(window, 10_000.0);
    let back = places(window);

    // Assert
    let moved = |index: usize| after[index].left() - before[index].left();
    assert!(before[2].right() > px(300.0), "the text is not cut short, only what is outside the tree is not seen: {:?}", before[2]);
    assert_eq!([moved(0), moved(1), moved(2), moved(3)], [px(-40.0), px(-40.0), px(-40.0), px(0.0)]);
    assert_eq!(after[3].size.width, px(300.0));
    assert!(at_the_end[2].right() <= px(300.0) && at_the_end[2].right() > px(280.0), "the end of the text shows: {:?}", at_the_end[2]);
    assert_eq!(back, before);
}

/// Covers SETREE-039: only the rows in view decide, and the tree goes back when none of them needs the room any more.
#[test]
fn render_when_the_wide_row_is_out_of_view_should_have_no_horizontal_scroll_bar() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut shown = rows(300);
    shown[150].text = LONG_NAME.into();
    let (tree_view, window) = side_scrolling_tree(&mut context, shown, (300.0, 200.0));
    let scroll_to = |drawn: &mut VisualTestContext, row: usize| {
        drawn.update(|_, app| {
            tree_view.update(app, |view, view_context| {
                view.scroll_to_row(row);
                view_context.notify();
            });
        });
        drawn.run_until_parked();
        (drawn.debug_bounds("tree-horizontal-scroll-bar"), drawn.debug_bounds("tree-scroll-bar"))
    };

    // Act
    let (at_the_top, _) = scroll_to(window, 0);
    let (at_the_row, vertical) = scroll_to(window, 150);
    turn_to_the_side(window, -60.0);
    let (after_it, _) = scroll_to(window, 299);
    let (back_at_the_top, _) = scroll_to(window, 0);

    // Assert
    let first = window.debug_bounds("tree-row-0-chevron").expect("the first row is drawn");
    let (across, down) = (at_the_row.expect("the wide row is in view"), vertical.expect("there are many rows"));
    assert_eq!((at_the_top, after_it, back_at_the_top), (None, None, None));
    assert_eq!((across.right(), down.bottom()), (down.left(), across.top()), "the bars end where the other one begins");
    assert!(first.left() >= px(0.0), "the tree is not scrolled to the side any more: {first:?}");
}

/// Covers SETREE-039: a row that the scroll bar itself would cover does not make it come and go for ever, wherever the edge of the tree is.
#[test]
fn render_when_the_wide_row_is_at_the_edge_should_come_to_rest() {
    for height in 100_u8..160 {
        // Arrange
        let mut context = TestAppContext::single();
        let mut shown = rows(6);
        shown[5].text = LONG_NAME.into();

        // Act
        let (_view, window) = side_scrolling_tree(&mut context, shown, (300.0, f32::from(height)));

        // Assert
        let is_in_view = f32::from(height) > 5.0 * Theme::dark().metrics.tree_row_height.get();
        assert_eq!(window.debug_bounds("tree-horizontal-scroll-bar").is_some(), is_in_view, "height: {height}");
    }
}

/// Covers SETREE-040: only the text of a row that is cut off, at either edge, has a tooltip, which stands over the row and inside the window.
#[test]
fn hover_when_the_text_of_a_row_is_cut_off_should_show_all_of_it_over_the_row() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut shown = rows(3);
    shown[1].text = "A name that is not quite as wide as the window.txt".into();
    let (_view, window) = side_scrolling_tree(&mut context, shown, (300.0, 200.0));
    let hover = |drawn: &mut VisualTestContext, row: u16| {
        drawn.simulate_mouse_move(point(px(120.0), px(190.0)), None, Modifiers::none());
        drawn.run_until_parked();
        drawn.simulate_mouse_move(point(px(80.0), row_middle(row)), None, Modifiers::none());
        drawn.executor().advance_clock(Duration::from_secs(2));
        drawn.run_until_parked();
        drawn.debug_bounds("tooltip")
    };

    // Act
    let short = hover(window, 0);
    let cut_at_the_right = hover(window, 1);
    window.simulate_mouse_move(point(px(120.0), px(150.0)), None, Modifiers::none());
    turn_to_the_side(window, -10_000.0);
    let cut_at_the_left = hover(window, 1);
    window.simulate_resize(size(px(900.0), px(200.0)));
    window.run_until_parked();
    let whole = hover(window, 1);

    // Assert
    assert_eq!((short, whole), (None, None), "the whole text shows");
    for (case, tooltip) in [("right", cut_at_the_right), ("left", cut_at_the_left)] {
        let shown_tooltip = tooltip.expect("a part of the text is outside the tree");
        assert!(shown_tooltip.top() <= row_middle(1) && shown_tooltip.bottom() >= row_middle(1), "{case}: over the row: {shown_tooltip:?}");
        assert!(shown_tooltip.left() >= px(0.0), "{case}: inside the window: {shown_tooltip:?}");
    }
}

/// Covers SETREE-042: the tooltip of a row itself shows below it, also when its text is cut off, instead of the text.
#[test]
fn hover_when_a_row_has_a_tooltip_of_its_own_should_show_that_one_below_the_row() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut shown = rows(3);
    shown[1] = TreeRow::new(0, LONG_NAME, "file").with_tooltip("why");
    let (_view, window) = side_scrolling_tree(&mut context, shown, (300.0, 200.0));

    // Act
    window.simulate_mouse_move(point(px(80.0), row_middle(1)), None, Modifiers::none());
    window.executor().advance_clock(Duration::from_secs(2));
    window.run_until_parked();

    // Assert
    let row = window.debug_bounds("tree-row-1").expect("the row is drawn");
    let tooltip = window.debug_bounds("tooltip").expect("the row has a tooltip");
    assert!(tooltip.top() >= row.bottom(), "below the row: {tooltip:?}, {row:?}");
    assert!(tooltip.right() < px(300.0), "it is the short text: {tooltip:?}");
}

/// Covers SETREE-041: a row under the pointer looks as before, at once and later.
#[test]
fn hover_when_a_tree_does_not_mark_the_row_under_the_pointer_should_change_nothing() {
    // Arrange
    let mut context = TestAppContext::single();
    let (_view, window) = side_scrolling_tree(&mut context, rows(3), (300.0, 200.0));
    let painted =
        |drawn: &mut VisualTestContext| drawn.update(|shown, _| shown.painted_quads().iter().map(|quad| (quad.bounds, quad.background)).collect::<Vec<_>>());
    let before = painted(window);

    // Act
    window.simulate_mouse_move(point(px(80.0), row_middle(1)), None, Modifiers::none());
    window.run_until_parked();
    let at_once = painted(window);
    window.executor().advance_clock(Duration::from_secs(3));
    window.run_until_parked();

    // Assert
    assert_eq!(at_once, before);
    assert_eq!(painted(window), before);
}

/// Covers GITCHANGES-053 and SETREE-034: Left and Right expand and collapse the selected row, go to its first child and to its parent, and do nothing on a leaf
/// towards its children.
#[test]
fn key_down_when_left_or_right_is_pressed_should_toggle_or_select_related_rows() {
    // Arrange
    let mut context = TestAppContext::single();
    let (tree_view, window) = context.add_window_view(|_, _| TreeView::new());
    let rows = vec![
        TreeRow { expansion: RowExpansion::Expanded, ..TreeRow::new(0, "root", "file") },
        TreeRow::new(1, "child", "file"),
        TreeRow { expansion: RowExpansion::Collapsed, ..TreeRow::new(1, "folder", "file") },
    ];
    let events = Rc::new(RefCell::new(Vec::new()));
    let recorded = Rc::clone(&events);
    window.update(|_, app| {
        app.subscribe(&tree_view, move |_, event: &TreeViewEvent, _| recorded.borrow_mut().push(*event)).detach();
        tree_view.update(app, |view, view_context| view.set_rows(rows, Some(0), view_context));
    });
    window.run_until_parked();
    let steps = [
        ("right", 0, Some(TreeViewEvent::Selected(1))),
        ("left", 1, Some(TreeViewEvent::Selected(0))),
        ("left", 0, Some(TreeViewEvent::Toggled(0))),
        ("right", 2, Some(TreeViewEvent::Toggled(2))),
        ("left", 2, Some(TreeViewEvent::Selected(0))),
        ("right", 1, None),
    ];

    for (key, selected, expected) in steps {
        window.update(|_, app| tree_view.update(app, |view, view_context| view.set_selected(Some(selected), view_context)));
        window.run_until_parked();
        events.borrow_mut().clear();

        // Act
        let keystroke = Keystroke::parse(key).expect("the key is written right");
        let event = KeyDownEvent { keystroke, is_held: false, prefer_character_input: false };
        let is_taken = window.update(|_, app| tree_view.update(app, |view, view_context| view.key_down(&event, view_context)));

        // Assert
        assert!(is_taken, "key: {key}");
        let expected_events: Vec<TreeViewEvent> = expected.into_iter().collect();
        assert_eq!(*events.borrow(), expected_events, "key: {key}");
    }
}

/// Covers GITCHANGES-007 and MAINWIN-042: a row button's tooltip opens below the row while the pointer rests on the button.
#[test]
fn render_when_the_pointer_rests_on_a_row_button_should_show_its_tooltip_below_the_row() {
    // Arrange
    let mut context = TestAppContext::single();
    let (tree_view, window) = context.add_window_view(|_, _| TreeView::new());
    let stage = CommandId::new("test.stage");
    let row = TreeRow::new(0, "one", "file").with_buttons(vec![TreeRowButton::new(stage, "new-view", "Stage")]);
    window.update(|_, app| {
        CommandDispatcher::register(app, Command::new(stage, "Stage"), Some(Rc::new(|_, _| Ok(())))).expect("the command is new");
        tree_view.update(app, |view, view_context| view.set_rows(vec![row], None, view_context));
    });
    window.simulate_resize(size(px(400.0), px(400.0)));
    window.run_until_parked();
    let row_bounds = window.debug_bounds("tree-row-0").expect("the row is drawn");
    window.simulate_mouse_move(row_bounds.center(), None, Modifiers::none());
    window.run_until_parked();

    // Act
    let button = window.debug_bounds("tree-row-0-stage").expect("the button is shown");
    window.simulate_mouse_move(button.center(), None, Modifiers::none());
    window.executor().advance_clock(Duration::from_secs(2));
    window.run_until_parked();

    // Assert
    let tooltip = window.debug_bounds("tooltip").expect("the button has a tooltip");
    assert!(tooltip.top() >= row_bounds.bottom(), "{tooltip:?} below {row_bounds:?}");
}

/// Covers GITCHANGES-045 and GITCHANGES-053: a tree asked for the sizes of the Git Changes tree draws, hit-tests, scrolls and pages its rows with them.
#[test]
fn render_when_a_tree_has_row_geometry_should_draw_hit_test_and_page_with_it() {
    // Arrange
    let mut context = TestAppContext::single();
    context.update(|app| app.set_global(ActiveTheme(Theme::dark())));
    let (tree_view, window) =
        context.add_window_view(|_, _| TreeView::new().with_name("geometry").with_row_geometry(LogicalPixels::new(30.0), LogicalPixels::new(10.0)));
    let rows = (0..20).map(|index| TreeRow::new(index % 2, format!("Row {index}"), "file")).collect::<Vec<_>>();
    let events = Rc::new(RefCell::new(Vec::new()));
    let recorded = Rc::clone(&events);
    window.update(|_, app| {
        app.subscribe(&tree_view, move |_, event: &TreeViewEvent, _| recorded.borrow_mut().push(*event)).detach();
        tree_view.update(app, |view, view_context| view.set_rows(rows, Some(0), view_context));
    });
    window.simulate_resize(size(px(400.0), px(200.0)));
    window.run_until_parked();
    let first = window.debug_bounds("geometry-row-0").expect("the first row is drawn");
    let second = window.debug_bounds("geometry-row-1").expect("the second row is drawn");
    let texts = ["geometry-row-0-text", "geometry-row-1-text"].map(|selector| window.debug_bounds(selector).expect("the text is drawn"));

    // Act
    window.simulate_mouse_move(point(px(120.0), second.center().y), None, Modifiers::none());
    window.run_until_parked();
    let hovered = window.update(|_, app| format!("{:?}", tree_view.read(app)));
    let keystroke = Keystroke::parse("pagedown").expect("the key is written right");
    let event = KeyDownEvent { keystroke, is_held: false, prefer_character_input: false };
    window.update(|_, app| {
        tree_view.update(app, |view, view_context| {
            let _is_taken = view.key_down(&event, view_context);
        });
    });
    window.run_until_parked();
    let paged = events.borrow().clone();
    window.update(|_, app| {
        tree_view.update(app, |view, view_context| {
            view.scroll_to_row(10);
            view_context.notify();
        });
    });
    window.run_until_parked();
    let scrolled = window.debug_bounds("geometry-row-10");

    // Assert
    assert_eq!((second.top() - first.top(), texts[1].left() - texts[0].left()), (px(30.0), px(10.0)), "the given height and indent");
    assert!(hovered.contains("hovered_row: Some(1)"), "the row at the pointer is the one drawn there: {hovered}");
    assert_eq!(paged, [TreeViewEvent::Selected(6)], "Page Down goes by as many rows as the taller tree holds");
    let row = scrolled.expect("the row scrolled to is drawn");
    assert!(row.top() >= px(0.0) && row.bottom() <= px(200.0), "row 10 is in view: {row:?}");
}

/// Covers GITCONFLICT-011: a dimmed suffix stays visible when the name before it is too long for the row.
#[test]
fn render_when_a_row_has_a_long_name_and_a_dimmed_suffix_should_keep_the_suffix_in_view() {
    // Arrange
    let mut context = TestAppContext::single();
    context.update(|app| app.set_global(ActiveTheme(Theme::dark())));
    let (tree_view, window) = context.add_window_view(|_, _| TreeView::new().with_name("conflict"));
    let long_name = format!("{}.cs", "a-very-long-file-name-".repeat(20));
    let suffix_start = long_name.len();
    let highlighted = TreeRow {
        highlights: vec![ByteOffset::new(0)..ByteOffset::new(4), ByteOffset::new(suffix_start + 1)..ByteOffset::new(suffix_start + 3)],
        ..TreeRow::new(0, long_name, "file")
    };
    let rows = vec![highlighted.with_dimmed_suffix(" [both modified]")];
    window.update(|_, app| tree_view.update(app, |view, view_context| view.set_rows(rows, None, view_context)));
    window.simulate_resize(size(px(240.0), px(100.0)));
    window.run_until_parked();
    let row = window.debug_bounds("conflict-row-0").expect("the row is drawn");

    // Act
    let suffix = window.debug_bounds("conflict-row-0-text-suffix");

    // Assert
    let suffix = suffix.expect("the dimmed suffix is drawn");
    assert!(suffix.size.width > px(0.0) && suffix.left() >= row.left() && suffix.right() <= row.right(), "the suffix stays in the row: {suffix:?}, {row:?}");
}

/// Covers GITCONFLICT-011 and GITCHANGES-048: in a narrow tree a deep file in conflict keeps its dimmed suffix within the row and apart from the letter.
#[test]
fn render_when_a_deep_conflict_row_has_little_room_should_keep_the_suffix_and_the_letter_apart() {
    // Arrange
    let mut context = TestAppContext::single();
    context.update(|app| app.set_global(ActiveTheme(Theme::dark())));
    let (tree_view, window) = context.add_window_view(|_, _| TreeView::new().with_name("conflict"));
    let row = TreeRow::new(5, "Clash.cs", "file").with_letter("C").with_dimmed_suffix(" [deleted by incoming]");
    window.update(|_, app| tree_view.update(app, |view, view_context| view.set_rows(vec![row], None, view_context)));
    window.simulate_resize(size(px(250.0), px(100.0)));
    window.run_until_parked();
    let row_bounds = window.debug_bounds("conflict-row-0").expect("the row is drawn");
    let letter = window.debug_bounds("conflict-row-0-letter").expect("the letter is drawn");

    // Act
    let suffix = window.debug_bounds("conflict-row-0-text-suffix").expect("the suffix is drawn");

    // Assert
    assert!(suffix.right() <= letter.left(), "the suffix ends before the letter: {suffix:?}, {letter:?}, {row_bounds:?}");
    assert!(suffix.left() >= row_bounds.left() && suffix.right() <= row_bounds.right(), "the suffix stays in the row: {suffix:?}, {row_bounds:?}");
}

/// Covers GITCONFLICT-011 and SESEARCH-043: a search highlight of a row with a dimmed suffix paints a box behind the matched letters of the name and
/// another behind those of the suffix.
#[test]
fn render_when_a_row_has_a_dimmed_suffix_and_highlights_should_paint_a_box_behind_each_match() {
    // Arrange
    let mut context = TestAppContext::single();
    context.update(|app| app.set_global(ActiveTheme(Theme::dark())));
    let (tree_view, window) = context.add_window_view(|_, _| TreeView::new().with_name("highlighted"));
    let suffix_start = "Clash.cs".len();
    let row = TreeRow {
        highlights: vec![ByteOffset::new(0)..ByteOffset::new(5), ByteOffset::new(suffix_start + 2)..ByteOffset::new(suffix_start + 6)],
        ..TreeRow::new(0, "Clash.cs", "file")
    }
    .with_dimmed_suffix(" [both modified]");
    window.update(|_, app| tree_view.update(app, |view, view_context| view.set_rows(vec![row], None, view_context)));
    window.simulate_resize(size(px(400.0), px(100.0)));
    window.run_until_parked();
    let row_bounds = window.debug_bounds("highlighted-row-0").expect("the row is drawn");
    let suffix = window.debug_bounds("highlighted-row-0-text-suffix").expect("the suffix is drawn");

    // Act
    let highlights = painted_highlights(window);

    // Assert
    let [in_name, in_suffix] = highlights.as_slice() else { panic!("one box in the name and one in the suffix: {highlights:?}") };
    let scale_factor = window.update(|drawn, _| drawn.scale_factor());
    let left = |highlight: &Bounds<ScaledPixels>| highlight.origin.x.as_f32() / scale_factor;
    let width = |highlight: &Bounds<ScaledPixels>| highlight.size.width.as_f32() / scale_factor;
    assert!(left(in_name) < suffix.left().as_f32(), "the first box is in the name: {in_name:?}, {suffix:?}");
    assert!(
        left(in_suffix) >= suffix.left().as_f32() && left(in_suffix) + width(in_suffix) <= suffix.right().as_f32(),
        "the second box is in the suffix: {in_suffix:?}, {suffix:?}"
    );
    assert!(width(in_name) > width(in_suffix) && width(in_suffix) > 0.0, "five letters, then four: {highlights:?}");
    assert!(highlights.iter().all(|highlight| (highlight.center().y.as_f32() / scale_factor) >= row_bounds.top().as_f32()), "{highlights:?}");
}

/// Covers CTXMENU-010: Shift+F10 and the menu key ask for the context menu of the selected row, directly below it at the left edge of the tree. A row that is
/// out of view is scrolled into it first.
#[test]
fn key_down_when_the_context_menu_is_asked_for_should_ask_for_it_below_the_selected_row() {
    for (key, selected) in [("shift-f10", 2), ("menu", 2), ("menu", 500), ("shift-f10", 999)] {
        // Arrange
        let mut context = TestAppContext::single();
        context.update(|app| app.set_global(ActiveTheme(Theme::dark())));
        let (tree_view, window) = context.add_window_view(|_, _| TreeView::new());
        let events = Rc::new(RefCell::new(Vec::new()));
        let recorded = Rc::clone(&events);
        window.update(|_, app| {
            app.subscribe(&tree_view, move |_, event: &TreeViewEvent, _| recorded.borrow_mut().push(*event)).detach();
            tree_view.update(app, |view, view_context| {
                view.set_rows(rows(1_000), Some(selected), view_context);
                view.scroll_to_row(503);
            });
        });
        window.simulate_resize(size(px(400.0), px(205.0)));
        window.run_until_parked();

        // Act
        let keystroke = Keystroke::parse(key).expect("the key is written right");
        let event = KeyDownEvent { keystroke, is_held: false, prefer_character_input: false };
        let is_taken = window.update(|_, app| tree_view.update(app, |view, view_context| view.key_down(&event, view_context)));
        window.run_until_parked();

        // Assert
        let events = events.take();
        let [TreeViewEvent::ContextMenuRequested { index, position }] = events[..] else { panic!("{key} on {selected}: {events:?}") };
        let row = window.debug_bounds(Box::leak(format!("tree-row-{selected}").into_boxed_str())).expect("the row is drawn");
        assert!(row.top() >= px(0.0) && row.bottom() <= px(205.0), "{key} on {selected}: the row is not wholly in view: {row:?}");
        assert_eq!((is_taken, index, position.x), (true, selected, px(0.0)), "{key} on {selected}");
        assert!((position.y - row.bottom()).abs() < px(1.0), "{key} on {selected}: {position:?} is not below {row:?}");
    }
}

/// Covers CTXMENU-010: without a selected row, and with other keys held, the keys ask for no menu.
#[test]
fn key_down_when_no_row_is_selected_or_other_keys_are_held_should_ask_for_no_menu() {
    for (key, selected) in [("menu", None), ("shift-f10", None), ("f10", Some(1)), ("ctrl-shift-f10", Some(1)), ("alt-menu", Some(1)), ("cmd-menu", Some(1))] {
        // Arrange
        let mut context = TestAppContext::single();
        let (tree_view, window) = context.add_window_view(|_, _| TreeView::new());
        let events = Rc::new(RefCell::new(Vec::new()));
        let recorded = Rc::clone(&events);
        window.update(|_, app| {
            app.subscribe(&tree_view, move |_, event: &TreeViewEvent, _| recorded.borrow_mut().push(*event)).detach();
            tree_view.update(app, |view, view_context| view.set_rows(rows(5), selected, view_context));
        });
        window.run_until_parked();

        // Act
        let keystroke = Keystroke::parse(key).expect("the key is written right");
        let event = KeyDownEvent { keystroke, is_held: false, prefer_character_input: false };
        let is_taken = window.update(|_, app| tree_view.update(app, |view, view_context| view.key_down(&event, view_context)));

        // Assert
        assert_eq!((is_taken, events.take()), (false, Vec::new()), "key: {key}");
    }
}
