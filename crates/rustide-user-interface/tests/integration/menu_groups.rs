//! Integration tests for [`MenuGroup`]: the rows features add to the menus of the menu strip, read as automation does and drawn in a headless main window.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use gpui::{App, Modifiers, point, px};
use rustide_commands::{Command, CommandError, CommandId, MenuItem};
use rustide_theme::Theme;
use rustide_user_interface::{
    CommandDispatcher, CommandHandler, GroupPlace, MenuGroup, RegistrationError, register_menu_group, register_menu_group_rows, register_submenu_rows,
};
use serde_json::{Value, json};

use crate::{
    file_command_shell::{FileCommandShell, entry_of},
    shell_outline::{SEPARATOR, menu_at, menu_outline},
};

/// A menu of the strip that is only a title so far.
const TITLE_ONLY: &[&str] = &["Analyze"];

/// The commands of a group's rows.
type Commands = &'static [&'static str];

/// Returns a group of command rows for the menu or submenu at `menu`.
fn group(id: &'static str, menu: &'static [&'static str], place: u32, commands: &[&'static str]) -> MenuGroup {
    MenuGroup { id, menu, place: GroupPlace::new(place), items: commands.iter().map(|command| MenuItem::Command(CommandId::new(command))).collect() }
}

/// Registers `groups` in this order, stopping at the first that fails.
fn register(shell: &FileCommandShell, groups: impl IntoIterator<Item = MenuGroup>) -> Result<(), RegistrationError> {
    shell.context.update(|app| groups.into_iter().try_for_each(|group| register_menu_group(app, group)))
}

/// Registers the command `id`, called `label`, with a handler that does nothing.
fn register_working(shell: &FileCommandShell, id: &'static str, label: &'static str) -> Result<(), CommandError> {
    let handler: CommandHandler = Rc::new(|_, _| Ok(()));
    shell.context.update(|app| CommandDispatcher::register(app, Command::new(CommandId::new(id), label), Some(handler)))
}

/// Returns whether the menu or submenu at `path` is drawn as implemented.
fn is_implemented(shell: &FileCommandShell, path: &[&str]) -> Option<bool> {
    menu_at(shell, path).get("isImplemented").and_then(Value::as_bool)
}

/// A menu that was only a title gets its rows from features, in the order of their places.
#[test]
fn register_menu_group_when_features_register_in_any_order_should_order_the_groups_by_place() {
    // Arrange
    let groups = [
        group("test.first", TITLE_ONLY, 100, &["test.a", "test.b"]),
        group("test.second", TITLE_ONLY, 250, &["test.c"]),
        group("test.third", TITLE_ONLY, 1_000, &["test.d"]),
    ];

    for order in [[0, 1, 2], [2, 1, 0], [1, 2, 0]] {
        let shell = FileCommandShell::new().expect("the shell can be set up");
        let before = menu_outline(&shell, TITLE_ONLY);

        // Act
        let result = register(&shell, order.map(|index| groups[index].clone()));

        // Assert
        assert_eq!(result, Ok(()), "order: {order:?}");
        assert_eq!(before, Vec::<String>::new(), "the menu had no rows");
        assert_eq!(menu_outline(&shell, TITLE_ONLY), ["test.a", "test.b", SEPARATOR, "test.c", SEPARATOR, "test.d"], "order: {order:?}");
    }
}

#[test]
fn register_menu_group_when_places_are_equal_should_order_the_groups_by_their_ids() {
    // Arrange
    let groups = [group("test.alpha", TITLE_ONLY, 100, &["test.of-alpha"]), group("test.beta", TITLE_ONLY, 100, &["test.of-beta"])];

    for order in [[0, 1], [1, 0]] {
        let shell = FileCommandShell::new().expect("the shell can be set up");

        // Act
        let result = register(&shell, order.map(|index| groups[index].clone()));

        // Assert
        assert_eq!(result, Ok(()), "order: {order:?}");
        assert_eq!(menu_outline(&shell, TITLE_ONLY), ["test.of-alpha", SEPARATOR, "test.of-beta"], "order: {order:?}");
    }
}

/// The shell's own groups stand at 100, 200, 300 and so on, so a feature finds a place before, between and after them; at an equal place the shell's group
/// comes first. A document is open, because without one the first group of the View menu is left out (MENUBAR-024).
#[test]
fn register_menu_group_when_the_menu_has_rows_of_the_shell_should_place_the_group_among_the_shells_groups() {
    // Arrange
    let menus: [&'static [&'static str]; 3] = [&["File"], &["File", "Open"], &["View"]];
    let cases = [
        ("before the first group", 50, 0),
        ("at the first group's place", 100, 1),
        ("between two groups", 150, 1),
        ("just before the second group", 199, 1),
        ("after all groups", 100_000, usize::MAX),
    ];

    for menu in menus {
        for (case, place, shell_groups_before) in cases {
            let shell = FileCommandShell::new().expect("the shell can be set up");
            shell.open("groups.txt");
            let mut expected: Vec<Vec<String>> = menu_outline(&shell, menu).split(|name| name == SEPARATOR).map(<[String]>::to_vec).collect();
            expected.insert(shell_groups_before.min(expected.len()), vec!["test.contributed".to_owned()]);

            // Act
            let result = register(&shell, [group("test.contributed", menu, place, &["test.contributed"])]);

            // Assert
            assert_eq!(result, Ok(()), "case: {menu:?}, {case}");
            assert_eq!(menu_outline(&shell, menu), expected.join(&SEPARATOR.to_owned()), "case: {menu:?}, {case}");
        }
    }
}

#[test]
fn register_menu_group_when_groups_are_empty_should_leave_no_stray_separators() {
    // Arrange
    let cases: [(&str, [Commands; 3], &[&str]); 6] = [
        ("all empty", [&[], &[], &[]], &[]),
        ("the first empty", [&[], &["test.b"], &["test.c"]], &["test.b", SEPARATOR, "test.c"]),
        ("the middle one empty", [&["test.a"], &[], &["test.c"]], &["test.a", SEPARATOR, "test.c"]),
        ("the last empty", [&["test.a"], &["test.b"], &[]], &["test.a", SEPARATOR, "test.b"]),
        ("only the middle one filled", [&[], &["test.b"], &[]], &["test.b"]),
        ("none empty", [&["test.a"], &["test.b"], &["test.c"]], &["test.a", SEPARATOR, "test.b", SEPARATOR, "test.c"]),
    ];

    for (case, [first, second, third], expected) in cases {
        let shell = FileCommandShell::new().expect("the shell can be set up");
        let file_menu = menu_outline(&shell, &["File"]);
        let groups = [
            group("test.first", TITLE_ONLY, 100, first),
            group("test.second", TITLE_ONLY, 200, second),
            group("test.third", TITLE_ONLY, 300, third),
            group("test.file", &["File"], 150, &[]),
        ];

        // Act
        let result = register(&shell, groups);

        // Assert
        assert_eq!(result, Ok(()), "case: {case}");
        assert_eq!(menu_outline(&shell, TITLE_ONLY), expected, "case: {case}");
        assert_eq!(menu_outline(&shell, &["File"]), file_menu, "case: {case}: an empty group changes nothing between the shell's groups");
    }
}

/// The menus of the strip are fixed (MENUBAR-001), so a wrong title is a mistake that is reported at once.
#[test]
fn register_menu_group_when_the_strip_has_no_such_menu_should_fail_and_add_nothing() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let menus = shell.state("shell.menus");
    let cases: [(&str, &'static [&'static str]); 4] =
        [("an unknown title", &["Reports"]), ("a submenu of an unknown title", &["Reports", "Old"]), ("another case", &["file"]), ("no title", &[])];

    for (case, menu) in cases {
        let title = menu.first().copied().unwrap_or_default();

        // Act
        let result = register(&shell, [group("test.misplaced", menu, 100, &["test.a"])]);

        // Assert
        let error = result.expect_err("no such menu is in the strip");
        assert_eq!(error, RegistrationError::UnknownMenu { menu: title }, "case: {case}");
        assert!(error.to_string().contains(title), "case: {case}: the message names the menu: {error}");
        assert_eq!(shell.state("shell.menus"), menus, "case: {case}");
    }
    assert_eq!(register(&shell, [group("test.misplaced", TITLE_ONLY, 100, &["test.a"])]), Ok(()), "the refused groups did not take the id");
}

#[test]
fn register_menu_group_when_the_id_is_taken_should_fail_and_keep_the_first_group() {
    // Arrange
    let cases: [(&str, &'static [&'static str]); 2] = [("the same menu", TITLE_ONLY), ("another menu", &["Extensions"])];

    for (case, menu) in cases {
        let shell = FileCommandShell::new().expect("the shell can be set up");
        register(&shell, [group("test.taken", TITLE_ONLY, 100, &["test.first"])]).expect("the id is new");
        let menus = shell.state("shell.menus");

        // Act
        let result = register(&shell, [group("test.taken", menu, 200, &["test.second"])]);

        // Assert
        assert_eq!(result, Err(RegistrationError::DuplicateGroup { id: "test.taken" }), "case: {case}");
        assert_eq!(shell.state("shell.menus"), menus, "case: {case}");
    }
}

/// A submenu that the shell lists without rows is filled the same way as a menu that is only a title.
#[test]
fn register_menu_group_when_it_names_an_empty_submenu_of_the_shell_should_fill_it() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let submenu: &'static [&'static str] = &["File", "Recent Files"];
    let file_menu = menu_outline(&shell, &["File"]);
    register_working(&shell, "test.window", "Window").expect("the id is new");
    let is_implemented_before = is_implemented(&shell, submenu);

    // Act
    let result = register(&shell, [group("test.later", submenu, 200, &["test.later"]), group("test.windows", submenu, 100, &["test.window"])]);

    // Assert
    assert_eq!(result, Ok(()));
    assert_eq!(menu_outline(&shell, submenu), ["test.window", SEPARATOR, "test.later"]);
    assert_eq!(menu_outline(&shell, &["File"]), file_menu, "the menu around the submenu stays as it is");
    assert_eq!((is_implemented_before, is_implemented(&shell, submenu)), (Some(false), Some(true)), "NOTDONE-002: now something in it works");
}

/// Features add to each other's submenus without knowing who registers first. The groups of rows that a submenu row brings itself stand at 100, 200 and so
/// on, like the shell's.
#[test]
fn register_menu_group_when_a_submenu_comes_from_a_feature_should_fill_it_in_any_order() {
    // Arrange
    let owner = MenuGroup {
        id: "test.owner",
        menu: TITLE_ONLY,
        place: GroupPlace::new(100),
        items: vec![MenuItem::Submenu {
            label: "Reports",
            items: vec![MenuItem::Command(CommandId::new("test.own")), MenuItem::Separator, MenuItem::Command(CommandId::new("test.own-last"))],
        }],
    };
    let guest = MenuGroup {
        id: "test.guest",
        menu: &["Analyze", "Reports"],
        place: GroupPlace::new(150),
        items: vec![MenuItem::Command(CommandId::new("test.guest")), MenuItem::Submenu { label: "Old", items: Vec::new() }],
    };
    let groups = [owner, guest, group("test.deeper", &["Analyze", "Reports", "Old"], 100, &["test.deep"])];

    for order in [[0, 1, 2], [2, 1, 0], [1, 0, 2]] {
        let shell = FileCommandShell::new().expect("the shell can be set up");

        // Act
        let result = register(&shell, order.map(|index| groups[index].clone()));

        // Assert
        assert_eq!(result, Ok(()), "order: {order:?}");
        assert_eq!(menu_outline(&shell, TITLE_ONLY), ["Reports >"], "order: {order:?}");
        assert_eq!(
            menu_outline(&shell, &["Analyze", "Reports"]),
            ["test.own", SEPARATOR, "test.guest", "Old >", SEPARATOR, "test.own-last"],
            "order: {order:?}"
        );
        assert_eq!(menu_outline(&shell, &["Analyze", "Reports", "Old"]), ["test.deep"], "order: {order:?}");
    }
}

/// When the feature that brings the submenu is not there, what others add to it is not shown anywhere (AGENTS.md rule 60).
#[test]
fn register_menu_group_when_no_row_opens_the_submenu_should_leave_the_menus_as_they_are() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let menus = shell.state("shell.menus");

    // Act
    let result = register(&shell, [group("test.guest", &["Analyze", "Reports"], 100, &["test.guest"])]);

    // Assert
    assert_eq!(result, Ok(()));
    assert_eq!(shell.state("shell.menus"), menus);
}

/// Covers NOTDONE-001 and NOTDONE-005: contributed rows ask the command registry each time they are read, as the shell's own rows do.
#[test]
fn register_menu_group_when_the_rows_commands_differ_should_show_each_row_as_the_command_registry_says() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    register_working(&shell, "test.stopped", "Stop").expect("the id is new");
    shell
        .context
        .update(|app| {
            CommandDispatcher::set_enablement(app, CommandId::new("test.stopped"), Rc::new(|_| false));
            CommandDispatcher::register(app, Command::new(CommandId::new("test.planned"), "Plan...").with_shortcut("Ctrl+Alt+P").not_implemented(), None)
        })
        .expect("the id is new");
    let commands = ["test.synchronize", "test.stopped", "test.planned"];
    let read_rows = || {
        let rows = menu_at(&shell, TITLE_ONLY).get("rows").cloned().unwrap_or_default();
        commands.map(|command| ["label", "shortcut", "isEnabled", "isImplemented"].map(|name| entry_of(&rows, command).get(name).cloned().unwrap_or_default()))
    };

    // Act
    register(&shell, [group("test.marks", TITLE_ONLY, 100, &commands)]).expect("the id is new");
    let at_first = read_rows();
    register_working(&shell, "test.synchronize", "Synchronize").expect("the id is new");
    shell.context.update(|app| {
        CommandDispatcher::set_label(app, CommandId::new("test.synchronize"), Rc::new(|_| "Synchronize main".into()));
        CommandDispatcher::set_enablement(app, CommandId::new("test.stopped"), Rc::new(|_| true));
    });
    let later = read_rows();

    // Assert
    let planned = [json!("Plan..."), json!("Ctrl+Alt+P"), json!(true), json!(false)];
    assert_eq!(
        at_first,
        [[json!("test.synchronize"), Value::Null, json!(true), json!(false)], [json!("Stop"), Value::Null, json!(false), json!(true)], planned.clone(),]
    );
    assert_eq!(later, [[json!("Synchronize main"), Value::Null, json!(true), json!(true)], [json!("Stop"), Value::Null, json!(true), json!(true)], planned]);
}

/// Covers NOTDONE-002: the title of a menu that features fill stays red until one of its rows works.
#[test]
fn register_menu_group_when_a_row_becomes_implemented_should_take_the_mark_off_the_menus_title() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let without_rows = is_implemented(&shell, TITLE_ONLY);

    // Act
    register(&shell, [group("test.title", TITLE_ONLY, 100, &["test.works-later"])]).expect("the id is new");
    let before = is_implemented(&shell, TITLE_ONLY);
    register_working(&shell, "test.works-later", "Works Later").expect("the id is new");
    let after = is_implemented(&shell, TITLE_ONLY);

    // Assert
    assert_eq!([without_rows, before, after], [Some(false), Some(false), Some(true)]);
}

#[test]
fn simulate_click_when_a_contributed_row_is_clicked_in_the_open_menu_should_run_its_command() {
    // Arrange
    let mut shell = FileCommandShell::new().expect("the shell can be set up");
    let runs = Rc::new(Cell::new(0));
    let handler_runs = Rc::clone(&runs);
    let handler: CommandHandler = Rc::new(move |_, _| {
        handler_runs.set(handler_runs.get() + 1);
        Ok(())
    });
    let command = Command::new(CommandId::new("test.first-row"), "First Row");
    shell.context.update(|app| CommandDispatcher::register(app, command, Some(handler))).expect("the id is new");
    register(&shell, [group("test.top", &["File"], 1, &["test.first-row"])]).expect("the id is new");
    let mut window = shell.open_window();
    let metrics = Theme::dark().metrics;
    let file_title = point(px(metrics.frame_margin.get() + metrics.menu_item_padding.get()), px(metrics.menu_strip_height.get() / 2.0));

    // Act
    window.simulate_click(file_title, Modifiers::none());
    window.run_until_parked();
    let menu = window.debug_bounds("menu-0").expect("the File menu is open");
    window.simulate_click(point(menu.center().x, menu.top() + px(metrics.menu_row_height.get() / 2.0)), Modifiers::none());
    window.run_until_parked();

    // Assert
    assert_eq!(runs.get(), 1, "the group before the shell's groups is the first row of the drawn menu");
}

/// Covers the submenu rows extension point (GITBAR-013, GITMENU-005) and NOTDONE-007: a submenu takes its rows from the feature each time the menus are read.
/// It is marked as not implemented only until a feature gives its rows, and is dimmed while the feature has none.
#[test]
fn register_submenu_rows_when_registered_should_fill_the_submenu_each_time_the_menus_are_read() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    register_working(&shell, "test.report", "Report").expect("the id is new");
    let provided: Rc<RefCell<Vec<MenuItem>>> = Rc::new(RefCell::new(Vec::new()));
    let rows = Rc::clone(&provided);
    let submenu = MenuItem::Submenu { label: "Reports", items: Vec::new() };
    let group = MenuGroup { id: "test.submenu", menu: &["Analyze"], place: GroupPlace::new(100), items: vec![submenu] };
    shell.context.update(|app| register_menu_group(app, group)).expect("the menu is new");
    let without_feature = menu_at(&shell, &["Analyze"]).pointer("/rows/0").cloned().unwrap_or_default();
    shell.context.update(|app| register_submenu_rows(app, "Reports", Rc::new(move |_| rows.borrow().clone()))).expect("the submenu rows are new");
    let before = (menu_outline(&shell, &["Analyze", "Reports"]), is_implemented(&shell, &["Analyze", "Reports"]));
    let parent_before = menu_at(&shell, &["Analyze"]).pointer("/rows/0").cloned().unwrap_or_default();

    // Act
    *provided.borrow_mut() = vec![MenuItem::Command(CommandId::new("test.report"))];
    let after = (menu_outline(&shell, &["Analyze", "Reports"]), is_implemented(&shell, &["Analyze", "Reports"]));
    let parent_after = menu_at(&shell, &["Analyze"]).pointer("/rows/0").cloned().unwrap_or_default();

    // Assert
    let look = |row: &Value| (row.get("isImplemented").cloned(), row.get("isEnabled").cloned());
    assert_eq!(look(&without_feature), (Some(json!(false)), None), "the submenu is drawn in red while no feature gives its rows");
    assert_eq!(before, (Vec::new(), Some(true)), "the feature is there");
    assert_eq!(look(&parent_before), (Some(json!(true)), Some(json!(false))), "the submenu is dimmed while the feature has no rows");
    assert_eq!(after, (vec!["test.report".to_owned()], Some(true)), "the rows come from the feature");
    assert_eq!(look(&parent_after), (Some(json!(true)), None), "the submenu opens once there is a row");
}

/// Covers DOCK-037: a group takes its rows from the feature each time the menus are read, whichever of the two is registered first, and is gone with its
/// separator while it has none.
#[test]
fn register_menu_group_rows_when_registered_should_fill_the_group_each_time_the_menus_are_read() {
    for are_rows_first in [true, false] {
        // Arrange
        let shell = FileCommandShell::new().expect("the shell can be set up");
        let provided: Rc<RefCell<Vec<MenuItem>>> = Rc::new(RefCell::new(Vec::new()));
        let register_rows = || {
            let rows = Rc::clone(&provided);
            shell.context.update(|app| register_menu_group_rows(app, "test.changing", Rc::new(move |_| rows.borrow().clone())))
        };
        let register_groups =
            || register(&shell, [group("test.changing", TITLE_ONLY, 100, &["test.own"]), group("test.fixed", TITLE_ONLY, 200, &["test.fixed"])]);

        // Act
        let results = if are_rows_first { [register_rows(), register_groups()] } else { [register_groups(), register_rows()] };
        let while_empty = menu_outline(&shell, TITLE_ONLY);
        *provided.borrow_mut() = vec![MenuItem::Command(CommandId::new("test.a")), MenuItem::Command(CommandId::new("test.b"))];

        // Assert
        assert_eq!(results, [Ok(()), Ok(())], "the rows first: {are_rows_first}");
        assert_eq!(while_empty, ["test.fixed"], "the rows first: {are_rows_first}");
        assert_eq!(menu_outline(&shell, TITLE_ONLY), ["test.a", "test.b", SEPARATOR, "test.fixed"], "the rows first: {are_rows_first}");
    }
}

#[test]
fn register_menu_group_rows_when_the_group_takes_its_rows_already_should_fail() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let provider = || Rc::new(|_: &App| Vec::new());
    shell.context.update(|app| register_menu_group_rows(app, "test.changing", provider())).expect("the group is new");

    // Act
    let again = shell.context.update(|app| register_menu_group_rows(app, "test.changing", provider()));

    // Assert
    assert_eq!(again, Err(RegistrationError::DuplicateGroup { id: "test.changing" }));
}

#[test]
fn register_submenu_rows_when_the_label_has_rows_already_should_fail() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let provider = || Rc::new(|_: &App| Vec::new());
    shell.context.update(|app| register_submenu_rows(app, "Reports", provider())).expect("the label is new");

    // Act
    let again = shell.context.update(|app| register_submenu_rows(app, "Reports", provider()));

    // Assert
    assert_eq!(again, Err(RegistrationError::DuplicateSubmenu { label: "Reports" }));
}
