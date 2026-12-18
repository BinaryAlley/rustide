//! Integration tests for [`StatusBarGroup`]: the items features add to the status bar, read as automation does and drawn in a headless main window.

use std::{cell::Cell, rc::Rc};

use gpui::{App, AppContext as _, Modifiers, px};
use rustide_commands::{Command, CommandError, CommandId};
use rustide_theme::Theme;
use rustide_user_interface::{
    CommandDispatcher, CommandHandler, GroupPlace, RegistrationError, StatusBarGroup, StatusBarItem, StatusBarSide, StatusMessage, register_status_bar_group,
};
use serde_json::json;

use crate::{
    file_command_shell::{EXPLORER, FileCommandShell, UNTOUCHED},
    shell_outline::status_bar_outline,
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

/// Places run from left to right at both ends of the status bar; equal places are ordered by the groups' ids.
#[test]
fn register_status_bar_group_when_features_register_in_any_order_should_order_the_items_by_side_and_place() {
    // Arrange
    let groups = [
        group("test.progress", StatusBarSide::Left, 200, &["progress"]),
        group("test.mode", StatusBarSide::Left, 100, &["mode"]),
        group("test.commits", StatusBarSide::Right, 100, &["outgoing", "incoming"]),
        group("test.branch-name", StatusBarSide::Right, 200, &["branch"]),
        group("test.changed-files", StatusBarSide::Right, 200, &["changes"]),
    ];
    let expected = [("left", "mode"), ("left", "progress"), ("right", "outgoing"), ("right", "incoming"), ("right", "branch"), ("right", "changes")]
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
    register(&shell, [group("test.taken", StatusBarSide::Left, 100, &["first"])]).expect("the id is new");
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
    register(&shell, [StatusBarGroup { id: "test.marks", side: StatusBarSide::Left, place: GroupPlace::new(100), items }]).expect("the id is new");

    // Assert
    assert_eq!(
        shell.state("shell.status-bar"),
        json!({
            "text": "a message",
            "items": [
                { "side": "left", "text": "works", "command": "test.works", "isImplemented": true, "isEnabled": true },
                { "side": "left", "text": "disabled", "command": "test.disabled", "isImplemented": true, "isEnabled": false },
                { "side": "left", "text": "planned", "command": "test.planned", "isImplemented": false, "isEnabled": true },
                { "side": "left", "text": "plain" },
            ],
        })
    );
}

/// Covers MAINWIN-033 and MAINWIN-035: the items stay in view however long the message is.
#[test]
fn render_when_groups_stand_at_both_ends_should_draw_them_in_the_status_bar_whatever_the_message() {
    // Arrange
    let mut shell = FileCommandShell::new().expect("the shell can be set up");
    let groups = [command_group("test.at-the-right", StatusBarSide::Right, "main"), command_group("test.at-the-left", StatusBarSide::Left, "busy")];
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
