//! Integration tests for [`StatusBarItem`]: what an item can show and do, read as automation does and drawn in a headless main window.

use std::{cell::Cell, rc::Rc};

use gpui::{App, Bounds, Pixels, point, px};
use rustide_theme::Theme;
use rustide_user_interface::StatusBarItem;
use serde_json::json;

use crate::status_bar_shell::{DISABLED, PLANNED, StatusBarShell, WORKS};

/// Returns whether `actual` and `expected` are the same box, but for less than a pixel of rounding.
fn is_same_box(actual: &Bounds<Pixels>, expected: &Bounds<Pixels>) -> bool {
    let distances = [actual.left() - expected.left(), actual.right() - expected.right(), actual.top() - expected.top(), actual.bottom() - expected.bottom()];
    distances.iter().all(|distance| distance.abs() < px(1.0))
}

/// Covers GITBAR-021, BUILD-073 and MCPOPTIONS-017: an agent reads what a person sees, and a field an item has no use for is left out.
#[test]
fn with_id_when_items_show_different_things_should_list_each_in_the_state_with_what_it_has() {
    // Arrange
    let left = |_: &App| {
        vec![
            StatusBarItem::from_progress(3, 12).with_id("test.progress"),
            StatusBarItem::from_icon("close").with_id("test.cancel").with_tooltip(|_| "Cancel".into()).with_command(WORKS),
        ]
    };
    let right = |_: &App| {
        let branch = StatusBarItem::new("main").with_id("test.branch").with_icon("collapse-all").with_tooltip(|_| "Branch: main\nNot on a server yet".into());
        vec![
            branch.with_command(PLANNED).with_triangle().with_priority(4),
            StatusBarItem::from_icon("gear").with_id("test.agents").with_tooltip(|_| "Agents can work here.".into()).with_warning_dot().always_shown(),
            StatusBarItem::new("plain"),
        ]
    };

    // Act
    let status_bar = StatusBarShell::new(left, right).expect("the shell can be set up");

    // Assert
    let cancel = json!({ "id": "test.cancel", "side": "running", "tooltip": "Cancel", "command": "test.works", "isImplemented": true, "isEnabled": true });
    let branch = json!({
        "id": "test.branch",
        "side": "right",
        "text": "main",
        "tooltip": "Branch: main\nNot on a server yet",
        "command": "test.planned",
        "isImplemented": false,
        "isEnabled": true,
    });
    assert_eq!(
        status_bar.state(),
        json!({
            "text": "Ready",
            "items": [
                { "id": "test.progress", "side": "running", "progress": { "completed": 3, "total": 12 } },
                cancel,
                branch,
                { "id": "test.agents", "side": "right", "tooltip": "Agents can work here.", "hasWarningDot": true },
                { "side": "right", "text": "plain" },
            ],
        })
    );
}

/// Covers GITBAR-006 and MAINWIN-042: the tooltip has the toolbar's look, opens above the bar near the pointer, whether the item's command is enabled or not,
/// and grows with its lines.
#[test]
fn with_tooltip_when_the_pointer_rests_on_an_item_should_show_every_line_above_the_bar() {
    // Arrange
    let right = |_: &App| {
        vec![
            StatusBarItem::new("one line").with_id("test.one").with_tooltip(|_| "a line".into()).with_command(WORKS),
            StatusBarItem::new("two lines").with_id("test.two").with_tooltip(|_| "a line\na line".into()).with_command(DISABLED),
            StatusBarItem::new("wide").with_id("test.wide").with_tooltip(|_| "a line much wider than its item\na line\na line".into()),
        ]
    };
    let mut status_bar = StatusBarShell::new(|_| Vec::new(), right).expect("the shell can be set up");
    let bar = status_bar.bar();
    let metrics = Theme::dark().metrics;

    // Act
    let tooltips = ["test.one-status-bar-item", "test.two-status-bar-item", "test.wide-status-bar-item"].map(|selector| {
        let item = status_bar.window.debug_bounds(selector).expect("the item is drawn").center();
        let away = status_bar.tooltip_after_resting_at(item - point(px(0.0), px(200.0)));
        (selector, item, away, status_bar.tooltip_after_resting_at(item).expect("the tooltip shows"))
    });

    // Assert
    for (selector, pointer, away, tooltip) in tooltips {
        let case = format!("{selector}: tooltip {tooltip:?}, bar {bar:?}, pointer {pointer:?}");
        assert_eq!(away, None, "{case}: none shows away from the item");
        assert!(tooltip.bottom() < bar.top(), "{case}: above the bar");
        assert!(bar.top() - tooltip.bottom() < px(2.0 * metrics.tooltip_gap.get()), "{case}: close to the bar");
        assert!(tooltip.left() >= px(0.0) && tooltip.right() < bar.right() + px(1.0), "{case}: inside the window");
        assert!(tooltip.left() <= pointer.x && pointer.x <= tooltip.right(), "{case}: near the pointer");
    }
    let [one, two, three] = tooltips.map(|(_, _, _, tooltip)| tooltip.size);
    assert_eq!(one.height, px(metrics.tooltip_height.get()), "one line is as tall as a toolbar button's tooltip");
    assert!(one.height < two.height && two.height < three.height, "each line adds to the height: {one:?} {two:?} {three:?}");
    assert!((three.height - two.height - (two.height - one.height)).abs() <= px(1.0), "every line is as tall: {one:?} {two:?} {three:?}");
    assert_eq!(one.width, two.width, "the lines stand below each other");
}

/// Covers MAINWIN-042 for status bar items: a press takes the tooltip away until the pointer has left the item and rests on it again.
#[test]
fn with_tooltip_when_the_item_is_pressed_should_keep_the_tooltip_away_until_the_pointer_comes_back() {
    // Arrange
    let right = |_: &App| vec![StatusBarItem::new("main").with_id("test.branch").with_tooltip(|_| "Branch: main".into()).with_command(WORKS)];
    let mut status_bar = StatusBarShell::new(|_| Vec::new(), right).expect("the shell can be set up");
    let item = status_bar.window.debug_bounds("test.branch-status-bar-item").expect("the item is drawn").center();
    let is_shown_before = status_bar.tooltip_after_resting_at(item).is_some();

    // Act
    status_bar.click(item);

    // Assert
    let right_after = status_bar.window.debug_bounds("tooltip").is_some();
    let still_inside = status_bar.tooltip_after_resting_at(item + point(px(2.0), px(2.0))).is_some();
    let away = status_bar.tooltip_after_resting_at(item - point(px(0.0), px(200.0))).is_some();
    let after_coming_back = status_bar.tooltip_after_resting_at(item).is_some();
    assert_eq!((is_shown_before, right_after, still_inside, away, after_coming_back), (true, false, false, false, true));
}

/// A tooltip may be costly to word, so it is worded when it shows, with what is true then, and not each time the status bar is drawn.
#[test]
fn with_tooltip_when_the_tooltip_shows_should_compute_it_then_and_not_when_the_status_bar_is_drawn() {
    // Arrange
    let (computed, lines) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(1)));
    let (item_computed, item_lines) = (Rc::clone(&computed), Rc::clone(&lines));
    let right = move |_: &App| {
        let (tooltip_computed, tooltip_lines) = (Rc::clone(&item_computed), Rc::clone(&item_lines));
        let tooltip = move |_: &App| {
            tooltip_computed.set(tooltip_computed.get() + 1);
            vec!["a line"; tooltip_lines.get()].join("\n").into()
        };
        vec![StatusBarItem::new("main").with_id("test.branch").with_tooltip(tooltip)]
    };
    let mut status_bar = StatusBarShell::new(|_| Vec::new(), right).expect("the shell can be set up");
    let item = status_bar.window.debug_bounds("test.branch-status-bar-item").expect("the item is drawn").center();
    status_bar.window.update(|window, _| window.refresh());
    status_bar.window.run_until_parked();
    let computed_by_drawing = computed.get();

    // Act
    let first = status_bar.tooltip_after_resting_at(item).expect("the tooltip shows");
    let computed_by_showing = computed.get();
    status_bar.tooltip_after_resting_at(item - point(px(0.0), px(200.0)));
    lines.set(2);
    let second = status_bar.tooltip_after_resting_at(item).expect("the tooltip shows again");

    // Assert
    assert_eq!((computed_by_drawing, computed_by_showing, computed.get()), (0, 1, 2));
    assert!(second.size.height > first.size.height, "it says what is true when it shows: {first:?} {second:?}");
}

/// Covers GITBAR-002: the triangle stands after the text, belongs to the item, and is there only for the items that open something.
#[test]
fn with_triangle_when_the_item_is_drawn_should_show_a_triangle_after_the_text_that_belongs_to_the_item() {
    // Arrange
    let right = |_: &App| {
        let item = |id| StatusBarItem::new("main").with_id(id).with_icon("collapse-all").with_command(WORKS);
        vec![item("test.with").with_triangle(), item("test.without")]
    };
    let mut status_bar = StatusBarShell::new(|_| Vec::new(), right).expect("the shell can be set up");
    let [with, without, triangle] = ["test.with-status-bar-item", "test.without-status-bar-item", "test.with-status-bar-triangle"]
        .map(|selector| status_bar.window.debug_bounds(selector).expect("each part is drawn"));

    // Act
    status_bar.click(triangle.center());

    // Assert
    let metrics = Theme::dark().metrics;
    assert_eq!(status_bar.runs(), 1, "the triangle is part of what is clicked");
    assert_eq!(status_bar.window.debug_bounds("test.without-status-bar-triangle"), None);
    assert_eq!(triangle.size.width, px(metrics.status_bar_triangle_width.get()));
    assert_eq!(triangle.size.height, px(metrics.status_bar_triangle_height.get()));
    let added = px(metrics.status_bar_triangle_gap.get()) + triangle.size.width;
    assert!((with.size.width - without.size.width - added).abs() < px(1.0), "the gap and the triangle widen the item: {with:?} {without:?}");
    assert!((with.right() - triangle.right() - px(metrics.status_bar_item_padding.get())).abs() < px(1.0), "it ends the item: {with:?} {triangle:?}");
    assert!((with.center().y - triangle.center().y).abs() <= px(1.0), "it is in the middle of the bar's height: {with:?} {triangle:?}");
}

/// Covers GITBAR-007: the fill spans the bar's full height. An item that does nothing on a click stays as it is, as a disabled toolbar button does
/// (MAINWIN-043).
#[test]
fn with_command_when_the_pointer_is_over_the_item_should_fill_it_over_the_bars_full_height_if_a_click_runs_the_command() {
    // Arrange
    let right = |_: &App| {
        let item = |id| StatusBarItem::new("main").with_id(id);
        vec![item("test.first").with_command(WORKS), item("test.second").with_command(PLANNED), item("test.third").with_command(DISABLED), item("test.fourth")]
    };
    let mut status_bar = StatusBarShell::new(|_| Vec::new(), right).expect("the shell can be set up");
    let bar_height = status_bar.bar().size.height;
    let fill = Theme::dark().colors.status_bar_item_hover_fill;
    let cases = [
        ("a command", "test.first-status-bar-item", true),
        ("a command that is not implemented", "test.second-status-bar-item", true),
        ("a disabled command", "test.third-status-bar-item", false),
        ("no command", "test.fourth-status-bar-item", false),
    ];
    assert_eq!(status_bar.boxes_painted(fill), Vec::new(), "nothing is filled while the pointer is elsewhere");

    for (case, selector, is_filled) in cases {
        let item = status_bar.window.debug_bounds(selector).expect("the item is drawn");

        // Act
        status_bar.tooltip_after_resting_at(item.center());

        // Assert
        let filled = status_bar.boxes_painted(fill);
        assert_eq!(filled.len(), usize::from(is_filled), "case: {case}: {filled:?}");
        assert!(filled.iter().all(|hovered| is_same_box(hovered, &item)), "case: {case}: {filled:?} {item:?}");
        assert!(filled.iter().all(|hovered| (hovered.size.height - bar_height).abs() < px(1.0)), "case: {case}: the bar's full height: {filled:?}");
    }
}

/// Covers NOTDONE-004, GITBAR-014 and THEMEDARK-109: beside a text only the triangle takes the red of the text, as the arrow of a submenu row does, and an
/// icon that stands alone gets the wash. That the text itself is red cannot be seen here; the state says it (`isImplemented`).
#[test]
fn with_command_when_the_command_is_not_implemented_should_mark_the_triangle_and_an_icon_that_stands_alone() {
    // Arrange
    let right = |_: &App| {
        let text = |id| StatusBarItem::new("main").with_id(id).with_icon("collapse-all").with_triangle();
        let icon = |id| StatusBarItem::from_icon("gear").with_id(id);
        vec![
            text("test.text").with_command(PLANNED),
            icon("test.icon").with_command(PLANNED),
            text("test.working-text").with_command(WORKS),
            icon("test.working-icon").with_command(WORKS),
            text("test.plain-text"),
        ]
    };

    // Act
    let mut status_bar = StatusBarShell::new(|_| Vec::new(), right).expect("the shell can be set up");

    // Assert
    let washes = status_bar.boxes_painted(Theme::dark().colors.not_implemented_icon_wash);
    let [on_triangle, on_icon] = washes.as_slice() else { panic!("one wash on a triangle and one on an icon: {washes:?}") };
    let triangle = status_bar.window.debug_bounds("test.text-status-bar-triangle").expect("the triangle is drawn");
    let icon = status_bar.window.debug_bounds("test.icon-status-bar-icon").expect("the icon is drawn");
    assert!(is_same_box(on_triangle, &triangle), "{on_triangle:?} {triangle:?}");
    assert!(is_same_box(on_icon, &icon), "{on_icon:?} {icon:?}");
}

/// Covers MCPOPTIONS-017: an icon may stand alone, in the middle of its item and with no room kept for a text.
#[test]
fn from_icon_when_the_item_is_drawn_should_center_the_icon_between_the_items_paddings() {
    // Arrange
    let right = |_: &App| vec![StatusBarItem::from_icon("gear").with_id("test.agents").with_command(WORKS)];

    // Act
    let mut status_bar = StatusBarShell::new(|_| Vec::new(), right).expect("the shell can be set up");

    // Assert
    let metrics = Theme::dark().metrics;
    let item = status_bar.window.debug_bounds("test.agents-status-bar-item").expect("the item is drawn");
    let icon = status_bar.window.debug_bounds("test.agents-status-bar-icon").expect("the icon is drawn");
    let padding = px(metrics.status_bar_item_padding.get());
    assert_eq!(icon.size.width, px(metrics.icon_size.get()));
    assert_eq!((icon.left() - item.left(), item.right() - icon.right()), (padding, padding), "{icon:?} in {item:?}");
}

/// Covers MCPOPTIONS-017 and THEMEDARK-247.
#[test]
fn with_warning_dot_when_the_item_is_drawn_should_paint_a_small_dot_on_the_icon_in_the_warning_color() {
    // Arrange
    let right = |_: &App| {
        let item = |id| StatusBarItem::from_icon("gear").with_id(id).with_command(WORKS);
        vec![item("test.safe"), item("test.dangerous").with_warning_dot()]
    };

    // Act
    let mut status_bar = StatusBarShell::new(|_| Vec::new(), right).expect("the shell can be set up");

    // Assert
    let theme = Theme::dark();
    let icon = status_bar.window.debug_bounds("test.dangerous-status-bar-icon").expect("the icon is drawn");
    let mut dots = status_bar.boxes_painted(theme.colors.status_bar_warning_dot);
    // A round box may be painted in several parts, each with the bounds of the whole.
    dots.dedup();
    let [dot] = dots.as_slice() else { panic!("one dot, on the second icon: {dots:?}") };
    let diameter = px(theme.metrics.status_bar_warning_dot_size.get());
    assert!((dot.size.width - diameter).abs() < px(1.0) && (dot.size.height - diameter).abs() < px(1.0), "{dot:?}");
    assert_eq!(icon.union(dot), icon, "on the icon: {dot:?} {icon:?}");
}

/// Covers BUILD-054, MAINWIN-047 and THEMEDARK-219: the bar is filled by the share that is completed, and only the rest has a border, not where the two
/// meet. Counts that make no share, such as those of a build of no projects,
/// leave the bar empty, and more than everything fills it.
#[test]
fn from_progress_when_the_item_is_drawn_should_fill_the_bar_by_the_share_that_is_completed() {
    let cases = [(0, 12, 0.0), (3, 12, 0.25), (12, 12, 1.0), (0, 0, 0.0), (15, 12, 1.0), (usize::MAX / 2, usize::MAX, 0.5)];

    for (completed, total, share) in cases {
        // Arrange
        let left = move |_: &App| vec![StatusBarItem::from_progress(completed, total).with_id("test.progress")];

        // Act
        let mut status_bar = StatusBarShell::new(left, |_| Vec::new()).expect("the shell can be set up");

        // Assert
        let (theme, bar) = (Theme::dark(), status_bar.bar());
        let progress = status_bar.window.debug_bounds("test.progress-status-bar-progress").expect("the progress bar is drawn");
        let rest = status_bar.boxes_painted(theme.colors.status_bar_progress_rest);
        let filled = status_bar.boxes_painted(theme.colors.status_bar_progress_filled);
        let case = format!("{completed} of {total}: {progress:?}, rest {rest:?}, filled {filled:?}");
        assert_eq!(progress.size.width, px(theme.metrics.status_bar_progress_width.get()), "{case}");
        assert_eq!(progress.size.height, px(theme.metrics.status_bar_progress_height.get()), "{case}");
        assert!((progress.top() - bar.top() - px(4.0)).abs() < px(1.0), "{case}: 4 px below the status bar's top");
        let border_between = progress.left() + progress.size.width * share;
        let wanted_filled = Bounds::from_corners(progress.origin, point(border_between, progress.bottom()));
        let wanted_rest = Bounds::from_corners(point(border_between, progress.top()), progress.bottom_right());
        for (part, boxes, wanted) in [("filled", &filled, wanted_filled), ("rest", &rest, wanted_rest)] {
            assert_eq!(boxes.len(), usize::from(wanted.size.width > px(0.0)), "{case}: {part}");
            assert!(boxes.iter().all(|painted| is_same_box(painted, &wanted)), "{case}: {part}: {wanted:?}");
        }
        // Where a border of 1 px is painted in the middle of each edge of the rest.
        let border = status_bar.visible_boxes_painted(theme.colors.status_bar_progress_border);
        let (middle, inwards) = (wanted_rest.center(), px(0.5));
        let is_painted = |x, y| border.iter().any(|strip| strip.contains(&point(x, y)));
        let edges = [
            is_painted(middle.x, wanted_rest.top() + inwards),
            is_painted(wanted_rest.right() - inwards, middle.y),
            is_painted(middle.x, wanted_rest.bottom() - inwards),
            is_painted(wanted_rest.left() + inwards, middle.y),
        ];
        let has_rest = !rest.is_empty();
        assert_eq!(edges, [has_rest, has_rest, has_rest, false], "{case}: top, right, bottom, left: {border:?}");
        assert!(border.iter().all(|strip| strip.size.width.min(strip.size.height) <= px(1.0)), "{case}: 1 px wide: {border:?}");
    }
}

/// Covers RESTORE-010 and AGENTS.md rule 61: an agent reads that something goes on whose end is not known, in the shape of a progress bar whose end is.
#[test]
fn from_endless_progress_when_the_state_is_read_should_have_a_progress_without_numbers() {
    // Arrange
    let left = |_: &App| vec![StatusBarItem::from_endless_progress().with_id("test.progress")];

    // Act
    let status_bar = StatusBarShell::new(left, |_| Vec::new()).expect("the shell can be set up");

    // Assert
    let item = json!({ "id": "test.progress", "side": "running", "progress": { "completed": null, "total": null } });
    assert_eq!(status_bar.state(), json!({ "text": "Ready", "items": [item] }));
}

/// Covers RESTORE-010: the bar is as large as one whose end is known and stands in the same place. A part of it is filled, never all and never none. That this
/// part moves is checked by looking at it, since a test must not depend on real time.
#[test]
fn from_endless_progress_when_the_item_is_drawn_should_fill_a_part_of_the_bar() {
    // Arrange
    let known = |_: &App| vec![StatusBarItem::from_progress(3, 12).with_id("test.progress")];
    let endless = |_: &App| vec![StatusBarItem::from_endless_progress().with_id("test.progress")];
    let mut with_known_end = StatusBarShell::new(known, |_| Vec::new()).expect("the shell can be set up");
    let expected = with_known_end.window.debug_bounds("test.progress-status-bar-progress").expect("the progress bar is drawn");

    // Act
    let mut status_bar = StatusBarShell::new(endless, |_| Vec::new()).expect("the shell can be set up");

    // Assert
    let progress = status_bar.window.debug_bounds("test.progress-status-bar-progress").expect("the progress bar is drawn");
    assert!(is_same_box(&progress, &expected), "{progress:?} instead of {expected:?}");
    let filled = status_bar.boxes_painted(Theme::dark().colors.status_bar_progress_filled);
    let filled_width: Pixels = filled.iter().map(|part| part.size.width).sum();
    assert!(filled_width > px(0.0) && filled_width < progress.size.width, "{filled:?} of {progress:?}");
    assert!(filled.iter().all(|part| part.left() >= progress.left() - px(1.0) && part.right() <= progress.right() + px(1.0)), "{filled:?} in {progress:?}");
}

/// Covers BUILD-054: the progress bar and the cross come after the message, and the cross runs its command.
#[test]
fn from_icon_when_a_cross_follows_a_progress_bar_should_stand_after_the_message_and_run_its_command_on_a_click() {
    // Arrange
    let left = |_: &App| {
        let cross = StatusBarItem::from_icon("close").with_id("test.cancel").with_tooltip(|_| "Cancel".into()).with_command(WORKS);
        vec![StatusBarItem::from_progress(3, 12).with_id("test.progress"), cross]
    };
    let mut status_bar = StatusBarShell::new(left, |_| Vec::new()).expect("the shell can be set up");
    let [message, progress, cross] = ["status-bar-message", "test.progress-status-bar-item", "test.cancel-status-bar-item"]
        .map(|selector| status_bar.window.debug_bounds(selector).expect("each part is drawn"));

    // Act
    status_bar.click(progress.center());
    let runs_after_progress = status_bar.runs();
    status_bar.click(cross.center());

    // Assert
    assert!(message.right() <= progress.left() && progress.right() <= cross.left(), "{message:?} {progress:?} {cross:?}");
    assert_eq!((runs_after_progress, status_bar.runs()), (0, 1));
}

/// Covers GITBAR-007: an item keeps its fill while what a click on it opens is open, with the pointer elsewhere, and loses it when that closes.
#[test]
fn with_fill_while_when_active_should_keep_the_hover_fill_with_the_pointer_elsewhere() {
    // Arrange
    let is_active = Rc::new(Cell::new(false));
    let active = Rc::clone(&is_active);
    let right = move |_: &App| {
        let active = Rc::clone(&active);
        vec![StatusBarItem::new("main").with_id("test.branch").with_command(WORKS).with_fill_while(move |_| active.get())]
    };
    let mut status_bar = StatusBarShell::new(|_| Vec::new(), right).expect("the shell can be set up");
    let fill = Theme::dark().colors.status_bar_item_hover_fill;
    status_bar.tooltip_after_resting_at(point(px(0.0), px(0.0)));
    let before = status_bar.boxes_painted(fill);
    is_active.set(true);
    status_bar.redraw();

    // Act
    let while_active = status_bar.boxes_painted(fill);
    is_active.set(false);
    status_bar.redraw();
    let after = status_bar.boxes_painted(fill);

    // Assert
    assert_eq!((before.len(), while_active.len(), after.len()), (0, 1, 0));
    let item = status_bar.window.debug_bounds("test.branch-status-bar-item").expect("the item is drawn");
    assert_eq!(while_active.len(), 1);
    assert!(is_same_box(&while_active[0], &item), "the fill covers the item: {while_active:?}, {item:?}");
}
