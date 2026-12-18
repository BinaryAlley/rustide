//! Integration tests for the contract of a feature's one registration function ([`RegistrationError`]), with an example feature that contributes to
//! everything the shell lets features contribute to: once registered and once left out (AGENTS.md rules 57 and 60).

use std::rc::Rc;

use gpui::{App, AppContext as _, Context, Entity, FocusHandle, Focusable, IntoElement, Render, Window, div};
use rustide_commands::{Command, CommandError, CommandId, CommandOutcome, MenuItem};
use rustide_user_interface::{
    CommandDispatcher, CommandHandler, DockSide, DockingService, GroupPlace, MenuGroup, RegistrationError, StateRegistry, StatusBarGroup, StatusBarItem,
    StatusBarSide, ToolWindowEntry, ToolWindowId, ToolbarButton, ToolbarGroup, ToolbarItem, register_menu_group, register_status_bar_group,
    register_tool_window, register_toolbar_group, tool_window,
};
use serde_json::{Value, json};

use crate::{
    file_command_shell::{EXPLORER, FileCommandShell, entry_of},
    shell_outline::{menu_at, menu_outline, toolbar_outline},
};

/// The example feature's tool window.
const EXAMPLE_WINDOW: ToolWindowId = ToolWindowId::new("example");

/// The command that shows the example's tool window: one the shell lists as a placeholder (MENUBAR-024).
const SHOW_EXAMPLE: &str = "view.git-changes";

/// The example's own command, which counts up.
const COUNT_UP: &str = "example.count-up";

/// The example's state.
const COUNT_STATE: &str = "example.count";

/// What the example feature keeps and shows in its tool window.
struct Example {
    /// How often its command ran.
    count: usize,
    /// The focus of its tool window.
    focus_handle: FocusHandle,
}

impl Focusable for Example {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for Example {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        div()
    }
}

/// Registers the example feature, the way every feature crate does: one function that gets the services the feature needs.
fn register_example(app: &mut App, docking: &Entity<DockingService>) -> Result<(), RegistrationError> {
    let example = app.new(|context| Example { count: 0, focus_handle: context.focus_handle() });
    register_example_commands(app, docking, &example)?;
    register_menu_group(
        app,
        MenuGroup {
            id: "example.counting",
            menu: &["Analyze"],
            place: GroupPlace::new(100),
            items: vec![MenuItem::Command(CommandId::new(COUNT_UP)), MenuItem::Command(CommandId::new(SHOW_EXAMPLE))],
        },
    )?;
    let count_up_button = || ToolbarItem::Button(ToolbarButton::new(CommandId::new(COUNT_UP), "collapse-all", "Count Up").with_row_height());
    register_toolbar_group(app, ToolbarGroup { id: "example.counting", place: GroupPlace::new(5_000), items: Rc::new(move |_| vec![count_up_button()]) })?;
    let shown_example = example.clone();
    register_status_bar_group(
        app,
        StatusBarGroup {
            id: "example.counting",
            side: StatusBarSide::Right,
            place: GroupPlace::new(100),
            items: Rc::new(move |reader_app| {
                let text = format!("counted {}", shown_example.read(reader_app).count);
                vec![StatusBarItem::new(text).with_command(CommandId::new(SHOW_EXAMPLE))]
            }),
        },
    )?;
    StateRegistry::register(app, COUNT_STATE, "How often the example counted.", Rc::new(move |reader_app| json!(example.read(reader_app).count)))
        .map_err(|id| RegistrationError::DuplicateState { id })
}

/// Registers the commands of the example feature, and its tool window with the command that shows it.
fn register_example_commands(app: &mut App, docking: &Entity<DockingService>, example: &Entity<Example>) -> Result<(), CommandError> {
    let show = Command::new(CommandId::new(SHOW_EXAMPLE), "Example Changes").with_shortcut("Ctrl+0, Ctrl+G");
    let entry = ToolWindowEntry::new("Example", example, app);
    register_tool_window(app, docking, EXAMPLE_WINDOW, tool_window(entry, DockSide::Right), show)?;
    let counted_example = example.clone();
    let count_up: CommandHandler = Rc::new(move |_, handler_app| {
        counted_example.update(handler_app, |counting, context| {
            counting.count += 1;
            context.notify();
        });
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(CommandId::new(COUNT_UP), "Count Up").with_shortcut("Ctrl+Alt+U"), Some(count_up))
}

/// Every contribution shows up where a person sees it and where an agent reads it, and the command's result reaches all of them.
#[test]
fn register_example_when_the_feature_is_present_should_add_its_contributions_and_keep_the_shells() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let (view_menu, toolbar) = (menu_outline(&shell, &["View"]), toolbar_outline(&shell));

    // Act
    let result = shell.context.update(|app| register_example(app, &shell.docking));
    let outcome = shell.run(COUNT_UP, &[]);

    // Assert
    assert_eq!(result, Ok(()));
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(menu_outline(&shell, &["Analyze"]), [COUNT_UP, SHOW_EXAMPLE]);
    assert_eq!(menu_at(&shell, &["Analyze"]).get("isImplemented"), Some(&json!(true)));
    assert_eq!(menu_outline(&shell, &["View"]), view_menu, "the feature's command takes the placeholder's row");
    let row = entry_of(menu_at(&shell, &["View"]).get("rows").unwrap_or(&Value::Null), SHOW_EXAMPLE);
    assert_eq!((row.get("label"), row.get("isImplemented")), (Some(&json!("Example Changes")), Some(&json!(true))), "row: {row}");
    assert_eq!(toolbar_outline(&shell), [toolbar, vec![COUNT_UP.to_owned(), "-".to_owned()]].concat());
    let item = json!({ "side": "right", "text": "counted 1", "command": SHOW_EXAMPLE, "isImplemented": true, "isEnabled": true });
    assert_eq!(shell.state("shell.status-bar").get("items"), Some(&json!([item])));
    assert_eq!(shell.state(COUNT_STATE), json!(1));
}

/// Covers AGENTS.md rule 60: without the one call, the placeholder stands where the feature's command would, and nothing else of it is left.
#[test]
fn register_example_when_the_feature_is_left_out_should_leave_its_placeholder_and_nothing_else() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");

    // Act
    let outcomes = [SHOW_EXAMPLE, COUNT_UP].map(|command| shell.run(command, &[]));

    // Assert
    assert!(matches!(outcomes, [CommandOutcome::NotImplemented { .. }, CommandOutcome::Unknown]), "outcomes: {outcomes:?}");
    let row = entry_of(menu_at(&shell, &["View"]).get("rows").unwrap_or(&Value::Null), SHOW_EXAMPLE);
    assert_eq!((row.get("label"), row.get("isImplemented")), (Some(&json!("Git Changes")), Some(&json!(false))), "row: {row}");
    assert_eq!(menu_outline(&shell, &["Analyze"]), Vec::<String>::new());
    assert!(!toolbar_outline(&shell).contains(&COUNT_UP.to_owned()));
    assert_eq!(shell.state("shell.status-bar").get("items"), None);
    assert_eq!(shell.state(COUNT_STATE), Value::Null);
}

#[test]
fn register_example_when_it_is_called_twice_should_fail_at_its_first_command() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    shell.context.update(|app| register_example(app, &shell.docking)).expect("the feature is new");

    // Act
    let result = shell.context.update(|app| register_example(app, &shell.docking));

    // Assert
    let error = result.expect_err("the feature is there already");
    assert_eq!(error, RegistrationError::Command(CommandError::DuplicateId { id: CommandId::new(SHOW_EXAMPLE) }));
    assert!(error.to_string().contains(SHOW_EXAMPLE), "the message names what is there already: {error}");
}

/// A feature registers before the shortcuts are bound and before the main window opens, so its keys work like the shell's, and what it shows is drawn again
/// when its own entity changes.
#[test]
fn simulate_keystrokes_when_the_shortcuts_of_the_feature_are_pressed_should_run_its_commands_and_draw_the_change() {
    // Arrange
    let mut shell = FileCommandShell::new().expect("the shell can be set up");
    shell.context.update(|app| register_example(app, &shell.docking)).expect("the feature is new");
    let close = [("toolWindow", EXAMPLE_WINDOW.as_str())];
    shell.run("window.close-tool-window", &close);
    let mut window = shell.open_window();
    shell.show(EXPLORER);
    window.run_until_parked();
    let item = "view.git-changes-status-bar-item";
    let width_at_first = window.debug_bounds(item).expect("the status bar item is drawn").size.width;
    let is_open = |current: &FileCommandShell| current.context.read(|app| current.docking.read(app).layout().is_open(EXAMPLE_WINDOW));
    let was_open = is_open(&shell);

    // Act
    for _ in 0..10 {
        window.simulate_keystrokes("ctrl-alt-u");
    }
    window.simulate_keystrokes("ctrl-0 ctrl-g");
    window.run_until_parked();

    // Assert
    assert_eq!(shell.state(COUNT_STATE), json!(10));
    assert_eq!((was_open, is_open(&shell)), (false, true), "the shortcut of the placeholder's place shows the feature's window");
    let width_at_last = window.debug_bounds(item).expect("the status bar item is still drawn").size.width;
    assert!(width_at_last > width_at_first, "`counted 10` is wider than `counted 0`: {width_at_first:?}, {width_at_last:?}");
}
