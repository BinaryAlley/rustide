//! Integration tests for [`StatusBarGroup`]: the items features add to the status bar, read as automation does and drawn in a headless main window.

use std::{cell::Cell, rc::Rc, time::Duration};

use gpui::{App, AppContext as _, Modifiers, Pixels, px};
use rustide_commands::{Command, CommandError, CommandId};
use rustide_theme::Theme;
use rustide_user_interface::{
    CommandDispatcher, CommandHandler, GroupPlace, RegistrationError, StatusBarGroup, StatusBarItem, StatusBarSide, StatusMessage, register_status_bar_group,
};
use serde_json::{Value, json};

use crate::{
    file_command_shell::{EXPLORER, FileCommandShell, UNTOUCHED},
    shell_outline::status_bar_outline,
    status_bar_places::{GAP_AFTER_MESSAGE, SMALLEST_GAP_AFTER_RUNNING, SMALLEST_MESSAGE_WIDTH},
    status_bar_shell::StatusBarShell,
};

/// Returns a group of items that show `texts`.
fn group(id: &'static str, side: StatusBarSide, place: u32, texts: &'static [&'static str]) -> StatusBarGroup {
    StatusBarGroup { id, side, place: GroupPlace::new(place), items: Rc::new(|_| texts.iter().map(|text| StatusBarItem::new(*text)).collect()) }
}

/// Returns a group with one item, at `side`, that shows `text` and an icon and runs `command`.
fn command_group(command: &'static str, side: StatusBarSide, text: &'static str) -> StatusBarGroup {
    let items = Rc::new(move |_: &App| vec![StatusBarItem::new(text).with_icon("collapse-all").with_command(CommandId::new(command))]);
    StatusBarGroup { id: command, side, place: GroupPlace::new(100), items }
}

/// Registers `groups` in this order, stopping at the first that fails.
fn register(shell: &FileCommandShell, groups: impl IntoIterator<Item = StatusBarGroup>) -> Result<(), RegistrationError> {
    shell.context.update(|app| groups.into_iter().try_for_each(|group| register_status_bar_group(app, group)))
}

/// Registers the command `id`, which counts its runs in `runs`.
fn register_counted(shell: &FileCommandShell, id: &'static str, runs: &Rc<Cell<u32>>) -> Result<(), CommandError> {
    let handler_runs = Rc::clone(runs);
    let handler: CommandHandler = Rc::new(move |_, _| {
        handler_runs.set(handler_runs.get() + 1);
        Ok(())
    });
    shell.context.update(|app| CommandDispatcher::register(app, Command::new(CommandId::new(id), id), Some(handler)))
}

/// Places run from left to right in both parts of the status bar; equal places are ordered by the groups' ids.
#[test]
fn register_status_bar_group_when_features_register_in_any_order_should_order_the_items_by_side_and_place() {
    // Arrange
    let groups = [
        group("test.progress", StatusBarSide::Running, 200, &["progress"]),
        group("test.mode", StatusBarSide::Running, 100, &["mode"]),
        group("test.commits", StatusBarSide::Right, 100, &["outgoing", "incoming"]),
        group("test.branch-name", StatusBarSide::Right, 200, &["branch"]),
        group("test.changed-files", StatusBarSide::Right, 200, &["changes"]),
    ];
    let expected = [("running", "mode"), ("running", "progress"), ("right", "outgoing"), ("right", "incoming"), ("right", "branch"), ("right", "changes")]
        .map(|(side, text)| (side.to_owned(), text.to_owned()));

    for order in [[0, 1, 2, 3, 4], [4, 3, 2, 1, 0], [3, 0, 4, 1, 2]] {
        let shell = FileCommandShell::new().expect("the shell can be set up");

        // Act
        let result = register(&shell, order.map(|index| groups[index].clone()));

        // Assert
        assert_eq!(result, Ok(()), "order: {order:?}");
        assert_eq!(status_bar_outline(&shell), expected, "order: {order:?}");
    }
}

#[test]
fn register_status_bar_group_when_the_id_is_taken_should_fail_and_keep_the_first_group() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    register(&shell, [group("test.taken", StatusBarSide::Running, 100, &["first"])]).expect("the id is new");
    let status_bar = shell.state("shell.status-bar");

    // Act
    let result = register(&shell, [group("test.taken", StatusBarSide::Right, 100, &["second"])]);

    // Assert
    assert_eq!(result, Err(RegistrationError::DuplicateGroup { id: "test.taken" }));
    assert_eq!(shell.state("shell.status-bar"), status_bar);
}

/// The items are made each time the status bar is read or drawn, such as a branch that shows only while the solution is in a repository (MAINWIN-035).
/// With none to show, the state is what it was before there were items.
#[test]
fn register_status_bar_group_when_what_it_shows_changes_should_follow_it() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let without_items = shell.state("shell.status-bar");
    let branch: Rc<Cell<Option<&'static str>>> = Rc::default();
    let group_branch = Rc::clone(&branch);
    let items = Rc::new(move |_: &App| group_branch.get().map(StatusBarItem::new).into_iter().collect());

    // Act
    register(&shell, [StatusBarGroup { id: "test.branch", side: StatusBarSide::Right, place: GroupPlace::new(100), items }]).expect("the id is new");
    let states = [None, Some("main"), Some("feature"), None].map(|name| {
        branch.set(name);
        shell.state("shell.status-bar")
    });

    // Assert
    let [empty, main, feature, empty_again] = states;
    assert_eq!([&empty, &empty_again], [&without_items; 2]);
    assert_eq!(main.get("items"), Some(&json!([{ "side": "right", "text": "main" }])));
    assert_eq!(feature.get("items"), Some(&json!([{ "side": "right", "text": "feature" }])));
}

/// Covers NOTDONE-004 to NOTDONE-006 for status bar items: an item with a command says what the command registry says, and an item without one is never
/// marked, so it says nothing about it. The message stays beside them.
#[test]
fn register_status_bar_group_when_the_items_commands_differ_should_show_each_item_as_the_command_registry_says() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let runs = Rc::new(Cell::new(0));
    register_counted(&shell, "test.works", &runs).expect("the id is new");
    register_counted(&shell, "test.disabled", &runs).expect("the id is new");
    shell.context.update(|app| CommandDispatcher::set_enablement(app, CommandId::new("test.disabled"), Rc::new(|_| false)));
    let items = Rc::new(|_: &App| {
        let with_command = |text: &'static str, command| StatusBarItem::new(text).with_command(CommandId::new(command));
        vec![
            with_command("works", "test.works"),
            with_command("disabled", "test.disabled"),
            with_command("planned", "test.planned"),
            StatusBarItem::new("plain"),
        ]
    });
    shell.set_status("a message");

    // Act
    register(&shell, [StatusBarGroup { id: "test.marks", side: StatusBarSide::Running, place: GroupPlace::new(100), items }]).expect("the id is new");

    // Assert
    assert_eq!(
        shell.state("shell.status-bar"),
        json!({
            "text": "a message",
            "items": [
                { "side": "running", "text": "works", "command": "test.works", "isImplemented": true, "isEnabled": true },
                { "side": "running", "text": "disabled", "command": "test.disabled", "isImplemented": true, "isEnabled": false },
                { "side": "running", "text": "planned", "command": "test.planned", "isImplemented": false, "isEnabled": true },
                { "side": "running", "text": "plain" },
            ],
        })
    );
}

/// Covers MAINWIN-033 and MAINWIN-035: the items stay in view however long the message is.
#[test]
fn render_when_groups_stand_at_both_ends_should_draw_them_in_the_status_bar_whatever_the_message() {
    // Arrange
    let mut shell = FileCommandShell::new().expect("the shell can be set up");
    let groups = [command_group("test.at-the-right", StatusBarSide::Right, "main"), command_group("test.at-the-left", StatusBarSide::Running, "busy")];
    register(&shell, groups).expect("the ids are new");
    let mut window = shell.open_window();
    let window_size = window.update(|window, _| window.viewport_size());
    let bar_top = window_size.height - px(Theme::dark().metrics.status_bar_height.get());

    for (case, message) in [("a short message", "Ready".to_owned()), ("a message wider than the window", "long message ".repeat(200))] {
        // Act
        window.update(|_, app| StatusMessage::set(app, message));
        window.run_until_parked();

        // Assert
        let left = window.debug_bounds("test.at-the-left-status-bar-item").expect("the left item is drawn");
        let right = window.debug_bounds("test.at-the-right-status-bar-item").expect("the right item is drawn");
        assert!(left.right() <= right.left(), "{case}: {left:?} {right:?}");
        assert!(right.left() > window_size.width / 2.0 && right.right() <= window_size.width, "{case}: at the right end: {right:?}");
        for item in [left, right] {
            assert!(item.size.width > px(0.0) && item.top() >= bar_top && item.bottom() <= window_size.height, "{case}: inside the status bar: {item:?}");
        }
    }
}

/// A click runs the item's command and leaves the focus where the user is working, as a click on a toolbar button does (FILECMD-005).
#[test]
fn simulate_click_when_an_item_with_a_command_is_clicked_should_run_it_only_while_it_is_enabled_and_keep_the_focus() {
    // Arrange
    let mut shell = FileCommandShell::new().expect("the shell can be set up");
    let (runs, is_enabled) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(true)));
    let enablement = Rc::clone(&is_enabled);
    register_counted(&shell, "test.clicked", &runs).expect("the id is new");
    shell.context.update(|app| CommandDispatcher::set_enablement(app, CommandId::new("test.clicked"), Rc::new(move |_| enablement.get())));
    register(&shell, [command_group("test.clicked", StatusBarSide::Right, "main")]).expect("the id is new");
    let mut window = shell.open_window();
    shell.show(EXPLORER);
    shell.set_status(UNTOUCHED);
    window.run_until_parked();
    let explorer_focus = shell.explorer_focus();
    let item = window.debug_bounds("test.clicked-status-bar-item").expect("the item is drawn").center();

    // Act
    window.simulate_click(item, Modifiers::none());
    window.run_until_parked();
    let runs_while_enabled = runs.get();
    is_enabled.set(false);
    window.update(|window, _| window.refresh());
    window.run_until_parked();
    window.simulate_click(item, Modifiers::none());
    window.run_until_parked();

    // Assert
    assert_eq!((runs_while_enabled, runs.get()), (1, 1));
    assert_eq!(shell.status(), UNTOUCHED, "a disabled item does nothing, silently");
    assert!(window.update(|window, _| explorer_focus.is_focused(window)), "the explorer still has the focus");
}

/// The main window draws the status bar again when an entity that a group read notifies its observers; the feature does nothing else.
#[test]
fn render_when_an_entity_the_group_reads_changes_should_draw_the_item() {
    // Arrange
    let mut shell = FileCommandShell::new().expect("the shell can be set up");
    let is_shown = shell.context.update(|app| app.new(|_| false));
    let read_entity = is_shown.clone();
    let items = Rc::new(move |reader_app: &App| {
        let item = || StatusBarItem::new("main").with_command(CommandId::new("test.appears"));
        read_entity.read(reader_app).then(item).into_iter().collect()
    });
    register(&shell, [StatusBarGroup { id: "test.appears", side: StatusBarSide::Right, place: GroupPlace::new(100), items }]).expect("the id is new");
    let mut window = shell.open_window();
    let before = window.debug_bounds("test.appears-status-bar-item");

    // Act
    window.update(|_, app| {
        is_shown.update(app, |shown, entity_context| {
            *shown = true;
            entity_context.notify();
        });
    });
    window.run_until_parked();

    // Assert
    assert_eq!(before, None);
    assert!(window.debug_bounds("test.appears-status-bar-item").is_some());
}

/// The items of [`open_crowded_status_bar`], from left to right, each with its debug selector.
const CROWD: [(&str, &str); 6] = [
    ("test.busy", "test.busy-status-bar-item"),
    ("test.outgoing", "test.outgoing-status-bar-item"),
    ("test.changes", "test.changes-status-bar-item"),
    ("test.branch", "test.branch-status-bar-item"),
    ("test.repository", "test.repository-status-bar-item"),
    ("test.agents", "test.agents-status-bar-item"),
];

/// The order in which the items of [`CROWD`] leave: the lower priority first, and of two with the same the one further left. `test.agents` always shows.
const LEAVING_ORDER: [&str; 5] = ["test.outgoing", "test.busy", "test.changes", "test.repository", "test.branch"];

/// Opens the main window with the items of [`CROWD`] in its status bar.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn open_crowded_status_bar() -> Result<StatusBarShell, String> {
    let left = |_: &App| vec![StatusBarItem::new("busy").with_id("test.busy").with_priority(2)];
    let right = |_: &App| {
        let item = |text: &'static str, id| StatusBarItem::new(text).with_id(id).with_icon("collapse-all");
        vec![
            item("3 / 0", "test.outgoing").with_triangle().with_priority(1),
            item("12", "test.changes").with_tooltip(|_| "12 changed files".into()).with_priority(2),
            item("feature/cart-total", "test.branch").with_triangle().with_priority(4),
            item("Shop", "test.repository").with_triangle().with_priority(3),
            StatusBarItem::from_icon("gear").with_id("test.agents").with_warning_dot().always_shown(),
        ]
    };
    StatusBarShell::new(left, right)
}

/// Returns the ids of the items of [`CROWD`] that are drawn, and of those that the state does not call left out, both from left to right.
fn shown_in_window_and_state(status_bar: &mut StatusBarShell) -> [Vec<String>; 2] {
    let drawn = CROWD.into_iter().filter(|(_, selector)| status_bar.window.debug_bounds(selector).is_some()).map(|(id, _)| id.to_owned()).collect();
    let items = status_bar.state().get("items").and_then(Value::as_array).cloned().unwrap_or_default();
    let read = items.iter().filter(|item| item.get("isLeftOut") != Some(&json!(true))).filter_map(|item| item.get("id").and_then(Value::as_str));
    [drawn, read.map(str::to_owned).collect()]
}

/// Covers MAINWIN-048, MCPOPTIONS-016 and the edge case "A narrow window" of specs/git/status-bar.md: the message is cut off first, down to 160 px, and then an
/// item stays for as long as there is room for it and for those that stay longer. Only when nothing more can leave, the message gets less.
#[test]
fn render_when_the_window_gets_narrower_should_leave_the_items_out_one_by_one_in_the_order_of_their_priorities() {
    // Arrange
    let mut status_bar = open_crowded_status_bar().expect("the shell can be set up");
    let window_width = status_bar.bar().size.width;
    let items = CROWD.map(|(id, selector)| (id, selector, status_bar.window.debug_bounds(selector).expect("every item has room at first")));
    let message = status_bar.window.debug_bounds("status-bar-message").expect("the message is drawn");
    let room_around = message.left() + SMALLEST_MESSAGE_WIDTH + GAP_AFTER_MESSAGE + (window_width - items[5].2.right());
    status_bar.shell.context.update(|app| StatusMessage::set(app, "a message that is cut off ".repeat(20)));

    for left_out in 0..=LEAVING_ORDER.len() {
        let staying = |count: usize| items.into_iter().filter(move |(id, _, _)| !LEAVING_ORDER.iter().take(count).any(|leaving| leaving == id));
        let ids = |count: usize| staying(count).map(|(id, _, _)| id.to_owned()).collect::<Vec<String>>();
        let gap_after_running = if staying(left_out).any(|(id, _, _)| id == "test.busy") { SMALLEST_GAP_AFTER_RUNNING } else { px(0.0) };
        let just_enough = room_around + gap_after_running + staying(left_out).fold(px(0.0), |sum: Pixels, (_, _, item)| sum + item.size.width);

        // Act
        status_bar.resize(just_enough + px(1.0));

        // Assert
        let cut_message = status_bar.window.debug_bounds("status-bar-message").expect("the message is drawn");
        assert_eq!(shown_in_window_and_state(&mut status_bar), [ids(left_out), ids(left_out)], "{left_out} left out");
        let spare = cut_message.size.width - SMALLEST_MESSAGE_WIDTH;
        assert!(spare >= px(0.0) && spare < px(2.0), "{left_out} left out: the message gives way first: {cut_message:?}");
        for (id, selector, at_first) in staying(left_out) {
            let item = status_bar.window.debug_bounds(selector).expect("the item stays");
            assert!(item.left() >= cut_message.right() && item.right() <= status_bar.bar().right(), "{left_out} left out: {id} is in the bar: {item:?}");
            assert_eq!(item.size, at_first.size, "{left_out} left out: {id} is whole");
        }
        status_bar.resize(just_enough - px(1.0));
        assert_eq!(shown_in_window_and_state(&mut status_bar), [ids(left_out + 1), ids(left_out + 1)], "{left_out} left out, and a pixel too few for the next");
    }
    let smallest = status_bar.window.debug_bounds("status-bar-message").expect("the message is drawn");
    assert!(smallest.size.width < SMALLEST_MESSAGE_WIDTH, "nothing more can leave, so the message gets less: {smallest:?}");
    status_bar.resize(window_width);
    assert_eq!(shown_in_window_and_state(&mut status_bar)[0].len(), CROWD.len(), "they come back with the room");
}

/// What a person cannot see for lack of room an agent can still read whole, and the state says what is left out.
#[test]
fn render_when_texts_have_no_room_should_keep_them_whole_in_the_state() {
    // Arrange
    let mut status_bar = open_crowded_status_bar().expect("the shell can be set up");
    let message = "Cart.cs could not be saved: the file is read-only";
    status_bar.shell.set_status(message);
    let agents = status_bar.window.debug_bounds("test.agents-status-bar-item").expect("the item is drawn");
    let before = status_bar.state();

    // Act
    status_bar.resize(agents.size.width * 2.0);

    // Assert
    let state = status_bar.state();
    let changes = json!({ "id": "test.changes", "side": "right", "text": "12", "tooltip": "12 changed files", "isLeftOut": true });
    assert_eq!(state.get("text"), Some(&json!(message)));
    assert_eq!(state.pointer("/items/2"), Some(&changes));
    assert_eq!(state.pointer("/items/5"), before.pointer("/items/5"), "the item that always shows reads as before");
    assert!(!before.to_string().contains("isLeftOut"), "nothing is left out while there is room: {before}");
}

/// Items without an id or a priority take part too: they leave from the left, and the state says which.
#[test]
fn render_when_items_have_no_priority_should_leave_them_out_from_the_left() {
    // Arrange
    let right = |_: &App| vec![StatusBarItem::new("first"), StatusBarItem::new("second"), StatusBarItem::new("third").with_id("test.third")];
    let mut status_bar = StatusBarShell::new(|_| Vec::new(), right).expect("the shell can be set up");
    let message_left = status_bar.window.debug_bounds("status-bar-message").expect("the message is drawn").left();
    let third = status_bar.window.debug_bounds("test.third-status-bar-item").expect("the item is drawn").size.width;

    // Act
    status_bar.resize(message_left + SMALLEST_MESSAGE_WIDTH + GAP_AFTER_MESSAGE + third + px(1.0));

    // Assert
    let items = json!([
        { "side": "right", "text": "first", "isLeftOut": true },
        { "side": "right", "text": "second", "isLeftOut": true },
        { "id": "test.third", "side": "right", "text": "third" },
    ]);
    assert_eq!(status_bar.state().get("items"), Some(&items));
}

/// Each drawing and each reading asks a group once, also when items are left out, and only a reading words the tooltips. While nothing is notified, nothing is
/// drawn.
#[test]
fn render_when_the_status_bar_is_drawn_or_read_should_ask_each_group_once_and_never_while_nothing_happens() {
    for is_narrow in [false, true] {
        // Arrange
        let (asked, worded) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
        let (group_asked, group_worded) = (Rc::clone(&asked), Rc::clone(&worded));
        let right = move |_: &App| {
            group_asked.set(group_asked.get() + 1);
            let item_worded = Rc::clone(&group_worded);
            let tooltip = move |_: &App| {
                item_worded.set(item_worded.get() + 1);
                "a tooltip".into()
            };
            let branch = StatusBarItem::new("feature/cart-total").with_id("test.branch").with_tooltip(tooltip);
            vec![branch, StatusBarItem::from_progress(3, 12), StatusBarItem::from_icon("gear").always_shown()]
        };
        let mut status_bar = StatusBarShell::new(|_| Vec::new(), right).expect("the shell can be set up");
        if is_narrow {
            status_bar.resize(px(100.0));
        }
        let is_branch_drawn = status_bar.window.debug_bounds("test.branch-status-bar-item").is_some();
        let counts = || (asked.get(), worded.get());
        let at_first = counts();

        // Act
        status_bar.window.executor().advance_clock(Duration::from_secs(60));
        status_bar.window.run_until_parked();
        let after_idling = counts();
        status_bar.window.update(|window, _| window.refresh());
        status_bar.window.run_until_parked();
        let after_drawing = counts();
        status_bar.state();
        status_bar.window.run_until_parked();

        // Assert
        let (first_asked, first_worded) = at_first;
        assert_eq!(is_branch_drawn, !is_narrow, "narrow: {is_narrow}");
        assert_eq!(after_idling, at_first, "narrow: {is_narrow}: nothing is drawn while nothing happens");
        assert_eq!(after_drawing, (first_asked + 1, first_worded), "narrow: {is_narrow}: one drawing");
        assert_eq!(counts(), (first_asked + 2, first_worded + 1), "narrow: {is_narrow}: and one reading");
    }
}
