//! Integration tests for where the parts of the status bar stand: nothing moves because a text changes, or because something starts, goes on or ends
//! (MAINWIN-046 to MAINWIN-048).

use std::{cell::Cell, rc::Rc};

use gpui::{App, Bounds, Pixels, point, px, size};
use rustide_user_interface::{GroupPlace, StatusBarGroup, StatusBarItem, StatusBarSide, StatusMessage, register_status_bar_group};
use serde_json::{Value, json};

use crate::status_bar_shell::{StatusBarShell, WORKS};

/// The least width of the message while items can still leave (MAINWIN-048).
pub(crate) const SMALLEST_MESSAGE_WIDTH: Pixels = px(160.0);

/// The space that stays free after a message that is cut off (MAINWIN-046).
pub(crate) const GAP_AFTER_MESSAGE: Pixels = px(16.0);

/// The least space after what runs, and the space there in a narrow window (MAINWIN-047).
pub(crate) const SMALLEST_GAP_AFTER_RUNNING: Pixels = px(8.0);

/// The space after what runs in a wide window (MAINWIN-047).
const GAP_AFTER_RUNNING: Pixels = px(88.0);

/// The debug selector of the message.
const MESSAGE: &str = "status-bar-message";

/// The debug selector of the progress bar of the first thing that runs.
const PROGRESS: &str = "test.progress-status-bar-item";

/// The debug selector of the cross that stops it, after the progress bar.
const CROSS: &str = "test.cancel-status-bar-item";

/// The debug selector of the second thing that runs.
const SEARCH: &str = "test.search-status-bar-item";

/// The debug selector of the first item at the right, whose text changes.
const BRANCH: &str = "test.branch-status-bar-item";

/// The debug selector of the last item at the right, which never changes.
const REPOSITORY: &str = "test.repository-status-bar-item";

/// What a build and other features say one after the other, with names of very different lengths and a time that gets longer.
const MESSAGES: [&str; 10] = [
    "Ready",
    "Build started...",
    "Building 1 of 12 (0:01): Web",
    "Building 9 of 12 (9:59): Shop.Infrastructure.Persistence.Of.Orders.And.Customers.In.Several.Databases.IntegrationTests",
    "Building 10 of 12 (10:00): Web",
    "Building 12 of 12 (59:59): Shop.Core",
    "Building 12 of 12 (1:00:00): Shop.Core",
    "Another feature says something",
    "Cancelling build...",
    "",
];

/// What the items of a test show right now.
struct Shown {
    /// Whether the first thing runs.
    is_running: Cell<bool>,
    /// Whether the second thing runs.
    is_searching: Cell<bool>,
    /// The text of the branch; `None` while nothing stands at the right.
    branch: Cell<Option<&'static str>>,
}

/// The main window with items that a test changes.
struct PlacesShell {
    /// The main window.
    status_bar: StatusBarShell,
    /// What the items show.
    shown: Rc<Shown>,
}

impl PlacesShell {
    /// Opens a main window `width` wide in which nothing runs, with `branch` at the right.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    fn new(width: f32, branch: Option<&'static str>) -> Result<Self, String> {
        let shown = Rc::new(Shown { is_running: Cell::new(false), is_searching: Cell::new(false), branch: Cell::new(branch) });
        let (running, right) = (Rc::clone(&shown), Rc::clone(&shown));
        let running_items = move |_: &App| {
            let items = || {
                let cross = StatusBarItem::from_icon("close").with_id("test.cancel").with_command(WORKS).with_priority(200);
                [StatusBarItem::from_progress(3, 12).with_id("test.progress").with_priority(100), cross]
            };
            running.is_running.get().then(items).into_iter().flatten().collect()
        };
        let right_items = move |_: &App| {
            let items = |text| {
                let branch_item = StatusBarItem::new(text).with_id("test.branch").with_priority(40);
                [branch_item, StatusBarItem::new("Shop").with_id("test.repository").with_priority(30)]
            };
            right.branch.get().map(items).into_iter().flatten().collect()
        };
        let mut shell = Self { status_bar: StatusBarShell::new(running_items, right_items)?, shown };
        shell.status_bar.resize(px(width));
        Ok(shell)
    }

    /// Adds the second thing that runs, whose group stands at `place` among the groups of its part; that of the first stands at 100.
    ///
    /// # Errors
    ///
    /// Returns why its group could not be registered.
    fn add_search(&self, place: u32) -> Result<(), String> {
        let searching = Rc::clone(&self.shown);
        let items = move |_: &App| {
            let item = || StatusBarItem::new("Searching").with_id("test.search").with_priority(100);
            searching.is_searching.get().then(item).into_iter().collect()
        };
        let group = StatusBarGroup { id: "test.search", side: StatusBarSide::Running, place: GroupPlace::new(place), items: Rc::new(items) };
        self.status_bar.shell.context.update(|app| register_status_bar_group(app, group)).map_err(|error| error.to_string())
    }

    /// Shows `message` in the status bar.
    fn say(&self, message: &str) {
        self.status_bar.shell.context.update(|app| StatusMessage::set(app, message.to_owned()));
    }

    /// Draws what changed, and returns where the element with the debug selector `selector` is drawn then.
    fn draw_and_find(&mut self, selector: &'static str) -> Option<Bounds<Pixels>> {
        self.status_bar.redraw();
        self.status_bar.window.debug_bounds(selector)
    }

    /// Draws what changed, and returns where what runs is drawn then: the progress bar and the cross.
    fn running(&mut self) -> [Option<Bounds<Pixels>>; 2] {
        [self.draw_and_find(PROGRESS), self.draw_and_find(CROSS)]
    }

    /// Draws what changed, and returns the space between the cross and the first item at the right, or the end of the status bar when there is none.
    fn gap_after_running(&mut self) -> Option<Pixels> {
        let cross = self.draw_and_find(CROSS)?;
        let end = self.draw_and_find(BRANCH).map_or_else(|| self.status_bar.bar().right(), |branch| branch.left());
        Some(end - cross.right())
    }

    /// Returns the ids of the items that the state lists, left to right, but for those that it calls left out.
    fn ids_in_state(&self) -> Vec<String> {
        let items = self.status_bar.state().get("items").and_then(Value::as_array).cloned().unwrap_or_default();
        let shown = items.iter().filter(|item| item.get("isLeftOut") != Some(&json!(true)));
        shown.filter_map(|item| item.get("id").and_then(Value::as_str)).map(str::to_owned).collect()
    }
}

/// Returns whether `actual` is `expected`, but for less than a pixel of rounding.
fn is_close(actual: Option<Pixels>, expected: Pixels) -> bool {
    actual.is_some_and(|length| (length - expected).abs() < px(1.0))
}

/// Covers MAINWIN-046: the message always begins at its place, ends in time, and no other part of the bar moves with it. In the narrowest of these windows
/// every message but the short ones is cut off.
#[test]
fn render_when_the_message_changes_should_move_nothing() {
    for width in [1_600.0, 1_200.0, 1_199.0, 700.0] {
        // Arrange
        let mut shell = PlacesShell::new(width, Some("main")).expect("the shell can be set up");
        shell.shown.is_running.set(true);

        // Act
        let moments = MESSAGES.map(|message| {
            shell.say(message);
            let text = shell.draw_and_find(MESSAGE).expect("the message is drawn");
            (message, text, [PROGRESS, CROSS, BRANCH, REPOSITORY].map(|selector| shell.draw_and_find(selector).expect("every item has room")))
        });

        // Assert
        let (_, first_text, first_items) = moments[0];
        for (message, text, items) in moments {
            assert_eq!((text.left(), items), (first_text.left(), first_items), "{width} px wide: {message}");
            assert!(text.right() <= items[0].left() - GAP_AFTER_MESSAGE + px(0.5), "{width} px wide: {message}: {text:?} {items:?}");
        }
    }
}

/// Covers MAINWIN-046: the message may use all the room up to 16 px before the first item, whether that runs something or stands at the right.
#[test]
fn render_when_the_message_is_too_long_should_cut_it_off_shortly_before_the_first_item() {
    for (is_running, first_item) in [(true, PROGRESS), (false, BRANCH)] {
        // Arrange
        let mut shell = PlacesShell::new(1_600.0, Some("main")).expect("the shell can be set up");
        shell.shown.is_running.set(is_running);

        // Act
        shell.say(&"a message wider than the window ".repeat(20));

        // Assert
        let message = shell.draw_and_find(MESSAGE).expect("the message is drawn");
        let item = shell.draw_and_find(first_item).expect("the item is drawn");
        assert!(is_close(Some(item.left() - message.right()), GAP_AFTER_MESSAGE), "{first_item}: {message:?} {item:?}");
    }
}

/// Covers MAINWIN-046 with the tooltip of MAINWIN-042: what is cut off can be read whole in the tooltip, which a press takes away. A message that is shown
/// whole has none.
#[test]
fn render_when_the_pointer_rests_on_the_message_should_show_a_tooltip_only_if_the_message_is_cut_off() {
    // Arrange
    let mut shell = PlacesShell::new(700.0, Some("feature/cart-total-with-discounts")).expect("the shell can be set up");
    let bar = shell.status_bar.bar();
    let long = "a word and ".repeat(12);
    let longer = "a word and ".repeat(40);

    // Act
    let [whole, cut, more_cut] = ["Ready", &long, &longer].map(|text| {
        shell.say(text);
        let message = shell.draw_and_find(MESSAGE).expect("the message is drawn");
        let pointer = point(message.left() + px(20.0), message.center().y);
        shell.status_bar.tooltip_after_resting_at(pointer - point(px(0.0), px(200.0)));
        shell.status_bar.tooltip_after_resting_at(pointer)
    });
    let message = shell.draw_and_find(MESSAGE).expect("the message is drawn");
    shell.status_bar.click(message.center());
    let after_press = shell.status_bar.tooltip_after_resting_at(message.center() + point(px(2.0), px(0.0)));

    // Assert
    assert_eq!((whole, after_press), (None, None));
    let (Some(cut), Some(more_cut)) = (cut, more_cut) else { panic!("a message that is cut off has no tooltip: {cut:?} {more_cut:?}") };
    assert!(cut.bottom() < bar.top() && cut.left() >= px(0.0), "above the bar: {cut:?}");
    let area = |tooltip: Bounds<Pixels>| f32::from(tooltip.size.width) * f32::from(tooltip.size.height);
    assert!(area(more_cut) > area(cut), "both look the same in the bar, but the tooltip has the whole text: {cut:?} {more_cut:?}");
}

/// Covers MAINWIN-047: what runs stands close to the items at the right, or to the end of the bar when there are none, and goes with the right edge of the
/// window.
#[test]
fn render_when_something_runs_should_keep_a_gap_after_it_that_depends_on_the_width_of_the_window() {
    for branch in [Some("main"), Some("feature/cart-total"), None] {
        // Arrange
        let mut shell = PlacesShell::new(1_920.0, branch).expect("the shell can be set up");
        shell.shown.is_running.set(true);
        shell.status_bar.redraw();

        for (width, expected) in
            [(1_600.0, GAP_AFTER_RUNNING), (1_200.0, GAP_AFTER_RUNNING), (1_199.0, px(8.0)), (700.0, px(8.0)), (1_300.0, GAP_AFTER_RUNNING)]
        {
            // Act
            shell.status_bar.resize(px(width));

            // Assert
            let gap = shell.gap_after_running();
            assert!(is_close(gap, expected), "{branch:?}, {width} px wide: the gap is {gap:?}, not {expected:?}");
        }
    }
}

/// Covers MAINWIN-047: the gap takes up what happens at the right, so what runs stays where it is while the items there get wider or narrower, go and come
/// back.
#[test]
fn render_when_the_items_at_the_right_change_should_hold_what_runs_in_its_place() {
    // Arrange
    let mut shell = PlacesShell::new(1_600.0, Some("main")).expect("the shell can be set up");
    shell.shown.is_running.set(true);
    let at_first = shell.running();
    let first_branch = shell.draw_and_find(BRANCH).expect("the branch is drawn");

    for branch in [Some("release"), Some("a"), None, Some("main"), Some("release")] {
        // Act
        shell.shown.branch.set(branch);

        // Assert
        assert_eq!(shell.running(), at_first, "{branch:?}");
        assert!(shell.gap_after_running().is_some_and(|gap| gap >= SMALLEST_GAP_AFTER_RUNNING), "{branch:?}: there is room for it");
    }
    assert!(at_first.iter().all(Option::is_some), "the progress bar and the cross are drawn");
    assert_ne!(shell.draw_and_find(BRANCH), Some(first_branch), "the items at the right did change");
}

/// Covers MAINWIN-047: only when less than 8 px would be left, what runs gives way, no further than needed, and it does not come back while it runs. The width
/// of the window sets the place anew, its height does not, and neither does a message.
#[test]
fn render_when_the_items_at_the_right_need_the_room_should_move_what_runs_once() {
    // Arrange
    let mut shell = PlacesShell::new(1_600.0, Some("main")).expect("the shell can be set up");
    shell.shown.is_running.set(true);
    let lefts = |shown: &mut PlacesShell| shown.running().map(|bounds| bounds.expect("what runs is drawn").left());
    let at_first = lefts(&mut shell);

    // Act
    shell.shown.branch.set(Some("feature/cart-total-with-discounts"));
    let pushed = (lefts(&mut shell), shell.gap_after_running());
    shell.shown.branch.set(Some("main"));
    let after_shrinking = lefts(&mut shell);
    shell.say("Another feature says something");
    let height = shell.status_bar.window.update(|window, _| window.viewport_size().height);
    shell.status_bar.window.simulate_resize(size(px(1_600.0), height - px(100.0)));
    let after_lower = lefts(&mut shell);
    shell.status_bar.resize(px(1_601.0));
    let after_wider = lefts(&mut shell);

    // Assert
    let [bar_moved, cross_moved] = [at_first[0] - pushed.0[0], at_first[1] - pushed.0[1]];
    assert!(bar_moved > px(0.0) && bar_moved == cross_moved, "both move to the left together: {at_first:?} {pushed:?}");
    assert!(is_close(pushed.1, SMALLEST_GAP_AFTER_RUNNING), "as far as needed: {pushed:?}");
    assert_eq!((after_shrinking, after_lower), (pushed.0, pushed.0), "it does not go back");
    assert_eq!(after_wider, at_first.map(|left| left + px(1.0)), "the width of the window sets the place anew");
}

/// Covers MAINWIN-047: the place is set when something appears, so what runs next stands with the full gap again.
#[test]
fn render_when_something_runs_after_another_has_ended_should_set_the_place_anew() {
    // Arrange
    let mut shell = PlacesShell::new(1_600.0, Some("main")).expect("the shell can be set up");
    shell.shown.is_running.set(true);
    shell.status_bar.redraw();
    shell.shown.branch.set(Some("release"));
    let held = shell.gap_after_running();
    shell.shown.is_running.set(false);
    shell.status_bar.redraw();

    // Act
    shell.shown.is_running.set(true);

    // Assert
    let gap = shell.gap_after_running();
    assert!(held.is_some_and(|before| before < GAP_AFTER_RUNNING - px(1.0)), "the first is held: {held:?}");
    assert!(is_close(gap, GAP_AFTER_RUNNING), "the gap is {gap:?}");
}

/// Covers MAINWIN-047: a thing that starts or ends moves neither the message nor the items at the right. Only a long message is cut off earlier while it runs.
#[test]
fn render_when_something_starts_or_ends_should_leave_the_message_and_the_items_at_the_right() {
    for width in [1_600.0, 700.0] {
        for (message, is_long) in [("Ready".to_owned(), false), ("a message wider than the window ".repeat(20), true)] {
            // Arrange
            let mut shell = PlacesShell::new(width, Some("main")).expect("the shell can be set up");
            shell.say(&message);
            let mut places = |is_running| {
                shell.shown.is_running.set(is_running);
                [MESSAGE, BRANCH, REPOSITORY, CROSS].map(|selector| shell.draw_and_find(selector))
            };
            let before = places(false);

            // Act
            let [text, branch, repository, cross] = places(true);
            let after = places(false);

            // Assert
            let case = format!("{width} px wide, long: {is_long}");
            assert!(before[0].is_some() && before[1].is_some() && cross.is_some(), "{case}: {before:?} {cross:?}");
            assert_eq!([branch, repository], [before[1], before[2]], "{case}: while it runs");
            assert_eq!(text.map(|bounds| bounds.origin), before[0].map(|bounds| bounds.origin), "{case}: while it runs");
            assert!(!is_long || text.map(|bounds| bounds.right()) < before[0].map(|bounds| bounds.right()), "{case}: {text:?} {before:?}");
            assert_eq!(after, before, "{case}: after it has ended");
        }
    }
}

/// Covers MAINWIN-047: the first stays where it is whatever the places of the two groups say, and the one that goes on stays too when the other ends. The state
/// lists them from left to right, as they are drawn.
#[test]
fn render_when_a_second_thing_runs_should_put_it_at_the_left_of_the_first() {
    for place in [50, 150] {
        // Arrange
        let mut shell = PlacesShell::new(1_600.0, Some("main")).expect("the shell can be set up");
        shell.add_search(place).expect("the id is new");
        shell.shown.is_running.set(true);
        let first_alone = shell.running();

        // Act
        shell.shown.is_searching.set(true);
        let (first, second) = (shell.running(), shell.draw_and_find(SEARCH).expect("the second thing is drawn"));
        let ids = shell.ids_in_state();
        shell.shown.is_running.set(false);
        let second_alone = (shell.draw_and_find(SEARCH), shell.running());
        shell.shown.is_running.set(true);
        let (again, second_again) = (shell.running(), shell.draw_and_find(SEARCH));

        // Assert
        let [Some(bar), Some(_)] = first_alone else { panic!("place {place}: the first thing is not drawn: {first_alone:?}") };
        assert_eq!(first, first_alone, "place {place}: the first does not move");
        assert!(second.right() <= bar.left(), "place {place}: the second stands at its left: {second:?} {bar:?}");
        assert_eq!(ids, ["test.search", "test.progress", "test.cancel", "test.branch", "test.repository"], "place {place}");
        assert_eq!(second_alone, (Some(second), [None, None]), "place {place}: the second does not move when the first ends");
        assert_eq!(second_again, Some(second), "place {place}: the second is now the first");
        assert!(again[1].is_some_and(|cross| cross.right() <= second.left()), "place {place}: what starts later stands at its left: {again:?} {second:?}");
    }
}

/// Covers MAINWIN-046 and MAINWIN-048: the room for the message is the same whatever it says, so a message makes no item leave or come back.
#[test]
fn render_when_room_is_short_should_leave_out_the_same_items_whatever_the_message_says() {
    // Arrange
    let mut shell = PlacesShell::new(1_600.0, Some("main")).expect("the shell can be set up");
    shell.shown.is_running.set(true);
    let mut seen = Vec::new();

    for width in (4_u16..=14).map(|steps| f32::from(steps) * 40.0) {
        shell.status_bar.resize(px(width));

        // Act
        let moments = MESSAGES.map(|message| {
            shell.say(message);
            (shell.ids_in_state(), [PROGRESS, CROSS, BRANCH, REPOSITORY].map(|selector| shell.draw_and_find(selector)))
        });

        // Assert
        for (message, moment) in MESSAGES.iter().zip(&moments) {
            assert_eq!(moment, &moments[0], "{width} px wide: {message}");
        }
        seen.push(moments[0].0.len());
    }
    assert!((1..=3).all(|count| seen.contains(&count)), "these widths leave out one item after the other: {seen:?}");
}
