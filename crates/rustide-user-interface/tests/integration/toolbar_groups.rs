//! Integration tests for [`ToolbarGroup`]: the buttons features add to the main toolbar, read as automation does and drawn in a headless main window.

use std::{cell::Cell, rc::Rc};

use gpui::{App, AppContext as _, Modifiers};
use rustide_commands::{Command, CommandId};
use rustide_user_interface::{
    CommandDispatcher, CommandHandler, GroupPlace, RegistrationError, ToolbarButton, ToolbarGroup, ToolbarItem, register_toolbar_group,
};
use serde_json::{Value, json};

use crate::{
    file_command_shell::FileCommandShell,
    shell_outline::{SEPARATOR, toolbar_outline},
};

/// Returns a button that runs `command`.
fn button(command: &'static str) -> ToolbarItem {
    ToolbarItem::Button(ToolbarButton::new(CommandId::new(command), "collapse-all", command).with_row_height())
}

/// Returns a group of buttons that run `commands`.
fn group(id: &'static str, place: u32, commands: &'static [&'static str]) -> ToolbarGroup {
    ToolbarGroup { id, place: GroupPlace::new(place), items: Rc::new(|_| commands.iter().map(|command| button(command)).collect()) }
}

/// Registers `groups` in this order, stopping at the first that fails.
fn register(shell: &FileCommandShell, groups: impl IntoIterator<Item = ToolbarGroup>) -> Result<(), RegistrationError> {
    shell.context.update(|app| groups.into_iter().try_for_each(|group| register_toolbar_group(app, group)))
}

/// Returns the outlines of the main toolbar's groups, each with the separator it ends with.
fn group_outlines(shell: &FileCommandShell) -> Vec<Vec<String>> {
    toolbar_outline(shell).split_inclusive(|name| name == SEPARATOR).map(<[String]>::to_vec).collect()
}

/// The shell's own groups stand at 100 and 200 (MAINWIN-039, MAINWIN-044); at an equal place the shell's group comes first. Every group, the last one too,
/// ends with a separator, as the shell's groups did before features added any.
#[test]
fn register_toolbar_group_when_features_register_in_any_order_should_place_the_groups_among_the_shells_groups() {
    // Arrange
    let groups = [
        group("test.before", 50, &["test.a"]),
        group("test.at-the-first", 100, &["test.b"]),
        group("test.between", 150, &["test.c", "test.d"]),
        group("test.after", 250, &["test.e"]),
        group("test.last", 100_000, &["test.f"]),
    ];
    let outline = |commands: &[&str]| commands.iter().chain(&[SEPARATOR]).map(|name| (*name).to_owned()).collect::<Vec<String>>();

    for order in [[0, 1, 2, 3, 4], [4, 3, 2, 1, 0], [2, 4, 0, 3, 1]] {
        let shell = FileCommandShell::new().expect("the shell can be set up");
        let mut expected = group_outlines(&shell);

        // Act
        let result = register(&shell, order.map(|index| groups[index].clone()));

        // Assert
        expected.insert(0, outline(&["test.a"]));
        expected.insert(2, outline(&["test.b"]));
        expected.insert(3, outline(&["test.c", "test.d"]));
        expected.insert(5, outline(&["test.e"]));
        expected.push(outline(&["test.f"]));
        assert_eq!(result, Ok(()), "order: {order:?}");
        assert_eq!(group_outlines(&shell), expected, "order: {order:?}");
    }
}

#[test]
fn register_toolbar_group_when_places_are_equal_should_order_the_groups_by_their_ids() {
    // Arrange
    let groups = [group("test.alpha", 150, &["test.of-alpha"]), group("test.beta", 150, &["test.of-beta"])];

    for order in [[0, 1], [1, 0]] {
        let shell = FileCommandShell::new().expect("the shell can be set up");

        // Act
        let result = register(&shell, order.map(|index| groups[index].clone()));

        // Assert
        assert_eq!(result, Ok(()), "order: {order:?}");
        assert_eq!(group_outlines(&shell)[1..3], [["test.of-alpha", SEPARATOR], ["test.of-beta", SEPARATOR]], "order: {order:?}");
    }
}

/// The buttons are made each time the toolbar is read or drawn, so a group can come, change and go with the state it shows.
#[test]
fn register_toolbar_group_when_what_it_shows_changes_should_follow_it_and_leave_no_stray_separators() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let own = toolbar_outline(&shell);
    let shown = Rc::new(Cell::new(0));
    let group_shown = Rc::clone(&shown);
    let items = Rc::new(move |_: &App| ["test.a", "test.b"].into_iter().take(group_shown.get()).map(button).collect());

    // Act
    register(&shell, [ToolbarGroup { id: "test.changing", place: GroupPlace::new(150), items }]).expect("the id is new");
    let outlines = [0, 1, 2, 0].map(|count| {
        shown.set(count);
        toolbar_outline(&shell)
    });

    // Assert
    let [empty, one, two, empty_again] = outlines;
    assert_eq!(empty, own, "an empty group leaves the toolbar as it was");
    assert_eq!(one.len(), own.len() + 2, "one button and one separator: {one:?}");
    assert_eq!(two.len(), own.len() + 3, "two buttons and one separator: {two:?}");
    assert_eq!(empty_again, own, "the group is gone again");
}

#[test]
fn register_toolbar_group_when_the_id_is_taken_should_fail_and_keep_the_first_group() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    register(&shell, [group("test.taken", 150, &["test.first"])]).expect("the id is new");
    let toolbar = shell.state("shell.toolbar");

    // Act
    let result = register(&shell, [group("test.taken", 250, &["test.second"])]);

    // Assert
    assert_eq!(result, Err(RegistrationError::DuplicateGroup { id: "test.taken" }));
    assert_eq!(shell.state("shell.toolbar"), toolbar);
}

/// Covers NOTDONE-003, NOTDONE-005 and NOTDONE-006 for contributed buttons.
#[test]
fn register_toolbar_group_when_the_buttons_commands_differ_should_show_each_button_as_the_command_registry_says() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    shell
        .context
        .update(|app| {
            let handler: CommandHandler = Rc::new(|_, _| Ok(()));
            CommandDispatcher::register(app, Command::new(CommandId::new("test.works"), "Works"), Some(Rc::clone(&handler)))?;
            CommandDispatcher::register(app, Command::new(CommandId::new("test.disabled"), "Disabled"), Some(handler))?;
            CommandDispatcher::set_enablement(app, CommandId::new("test.disabled"), Rc::new(|_| false));
            CommandDispatcher::register(app, Command::new(CommandId::new("test.planned"), "Planned").not_implemented(), None)
        })
        .expect("the ids are new");

    // Act
    register(&shell, [group("test.marks", 150, &["test.works", "test.disabled", "test.planned", "test.unregistered"])]).expect("the id is new");

    // Assert
    let marks = ["test.works", "test.disabled", "test.planned", "test.unregistered"].map(|command| {
        let entry = shell.toolbar_button(command);
        ["isImplemented", "isEnabled"].map(|name| entry.get(name).and_then(Value::as_bool))
    });
    assert_eq!(marks, [[Some(true), Some(true)], [Some(true), Some(false)], [Some(false), Some(true)], [Some(false), Some(true)]]);
    assert_eq!(shell.toolbar_button("test.works").get("tooltip"), Some(&json!("test.works")));
}

/// The main window draws the toolbar again when an entity that a group read notifies its observers; the feature does nothing else.
#[test]
fn render_when_an_entity_the_group_reads_changes_should_draw_the_button_in_its_place_and_run_its_command_on_a_click() {
    // Arrange
    let mut shell = FileCommandShell::new().expect("the shell can be set up");
    let runs = Rc::new(Cell::new(0));
    let handler_runs = Rc::clone(&runs);
    let handler: CommandHandler = Rc::new(move |_, _| {
        handler_runs.set(handler_runs.get() + 1);
        Ok(())
    });
    shell.context.update(|app| CommandDispatcher::register(app, Command::new(CommandId::new("test.drawn"), "Drawn"), Some(handler))).expect("the id is new");
    let is_shown = shell.context.update(|app| app.new(|_| false));
    let read_entity = is_shown.clone();
    let items = Rc::new(move |reader_app: &App| read_entity.read(reader_app).then(|| button("test.drawn")).into_iter().collect());
    register(&shell, [ToolbarGroup { id: "test.drawn", place: GroupPlace::new(150), items }]).expect("the id is new");
    let mut window = shell.open_window();
    let before = window.debug_bounds("test.drawn-button");

    // Act
    window.update(|_, app| {
        is_shown.update(app, |shown, entity_context| {
            *shown = true;
            entity_context.notify();
        });
    });
    window.run_until_parked();
    let drawn = window.debug_bounds("test.drawn-button").expect("the button is drawn once the entity says so");
    window.simulate_click(drawn.center(), Modifiers::none());
    window.run_until_parked();

    // Assert
    let forward = window.debug_bounds("view.navigate-forward-button").expect("the navigation group is drawn");
    let new_project = window.debug_bounds("file.new-project-button").expect("the file group is drawn");
    assert_eq!(before, None);
    assert!(forward.right() < drawn.left() && drawn.right() < new_project.left(), "separators stand between the groups");
    assert_eq!(drawn.size, forward.size, "a contributed button looks like the shell's");
    assert_eq!(runs.get(), 1);
}
