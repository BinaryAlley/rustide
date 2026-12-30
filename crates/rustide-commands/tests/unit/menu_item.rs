//! Unit tests for [`MenuItem`].

use crate::{Command, CommandId, CommandRegistry, MenuCommandRow, MenuItem};

#[test]
fn command_ids_when_menu_has_submenus_should_list_every_command_in_order() {
    // Arrange
    let items = vec![
        MenuItem::Submenu {
            label: "Open",
            items: vec![MenuItem::Command(CommandId::new("open.project")), MenuItem::Separator, MenuItem::Command(CommandId::new("open.file"))],
        },
        MenuItem::Separator,
        MenuItem::DisabledCommand(CommandId::new("paste")),
        MenuItem::Command(CommandId::new("exit")),
    ];

    // Act
    let ids = MenuItem::command_ids(&items);

    // Assert
    assert_eq!(ids, [CommandId::new("open.project"), CommandId::new("open.file"), CommandId::new("paste"), CommandId::new("exit")]);
}

/// Covers MENUBAR-052 and SECTX-025.
#[test]
fn without_stray_separators_when_rows_were_left_out_should_keep_a_separator_only_between_two_rows() {
    // Arrange
    let line = MenuItem::Separator;
    let [first, second] = ["test.first", "test.second"].map(|id| MenuItem::Command(CommandId::new(id)));
    let submenu = MenuItem::Submenu { label: "Reports", items: vec![line.clone(), first.clone()] };
    let cases = [
        ("no rows", Vec::new(), Vec::new()),
        ("only separators", vec![line.clone(), line.clone()], Vec::new()),
        ("nothing to take away", vec![first.clone(), line.clone(), second.clone()], vec![first.clone(), line.clone(), second.clone()]),
        ("at the beginning and the end", vec![line.clone(), line.clone(), first.clone(), line.clone()], vec![first.clone()]),
        ("several in a row", vec![first.clone(), line.clone(), line.clone(), line.clone(), second.clone()], vec![first, line, second]),
        ("inside a submenu", vec![submenu.clone()], vec![submenu]),
    ];

    for (case, rows, expected) in cases {
        // Act
        let kept = MenuItem::without_stray_separators(rows);

        // Assert
        assert_eq!(kept, expected, "case: {case}");
    }
}

/// Covers NOTDONE-001, NOTDONE-002 and the edge cases of specs/shell/not-implemented-marking.md.
#[test]
fn is_implemented_when_rows_differ_should_follow_their_commands_availability() {
    // Arrange
    let mut registry = CommandRegistry::default();
    registry.register(Command::new(CommandId::new("file.exit"), "Exit")).expect("the id is new");
    registry.register(Command::new(CommandId::new("edit.paste"), "Paste")).expect("the id is new");
    registry.register(Command::new(CommandId::new("file.print"), "Print...").not_implemented()).expect("the id is new");
    registry.register(Command::new(CommandId::new("file.save-as"), "Save As...").not_implemented()).expect("the id is new");
    let cases = [
        ("an implemented command row", MenuItem::Command(CommandId::new("file.exit")), true),
        ("a not-implemented command row", MenuItem::Command(CommandId::new("file.print")), false),
        ("a dimmed row of an implemented command is dimmed, not red", MenuItem::DisabledCommand(CommandId::new("edit.paste")), true),
        ("a dimmed row of a not-implemented command stays red", MenuItem::DisabledCommand(CommandId::new("file.save-as")), false),
        ("a row of a command that is not registered", MenuItem::Command(CommandId::new("file.unregistered")), false),
        ("a separator is never marked", MenuItem::Separator, true),
    ];

    for (case, item, expected) in cases {
        // Act
        let is_implemented = item.is_implemented(|id| registry.is_implemented(id));

        // Assert
        assert_eq!(is_implemented, expected, "case: {case}");
    }
}

/// Covers NOTDONE-002.
#[test]
fn is_implemented_when_rows_are_submenus_should_be_true_exactly_when_a_command_row_inside_is_implemented() {
    // Arrange
    let mut registry = CommandRegistry::default();
    registry.register(Command::new(CommandId::new("file.exit"), "Exit")).expect("the id is new");
    registry.register(Command::new(CommandId::new("file.print"), "Print...").not_implemented()).expect("the id is new");
    registry.register(Command::new(CommandId::new("file.save-as"), "Save As...").not_implemented()).expect("the id is new");
    let not_implemented_at_every_depth = MenuItem::Submenu {
        label: "Outer",
        items: vec![
            MenuItem::Command(CommandId::new("file.print")),
            MenuItem::Separator,
            MenuItem::Submenu { label: "Inner", items: vec![MenuItem::DisabledCommand(CommandId::new("file.save-as"))] },
            MenuItem::Submenu { label: "Empty", items: Vec::new() },
            MenuItem::Command(CommandId::new("file.unregistered")),
        ],
    };
    let implemented_two_levels_down = MenuItem::Submenu {
        label: "Outer",
        items: vec![
            MenuItem::Command(CommandId::new("file.print")),
            MenuItem::Submenu {
                label: "Inner",
                items: vec![MenuItem::Command(CommandId::new("file.save-as")), MenuItem::Command(CommandId::new("file.exit"))],
            },
        ],
    };
    let cases = [
        ("every command row at any depth is not implemented", not_implemented_at_every_depth, false),
        ("one command row two levels down is implemented", implemented_two_levels_down, true),
        ("a submenu with no rows offers nothing that works", MenuItem::Submenu { label: "Add", items: Vec::new() }, false),
        ("a submenu whose feature has nothing to offer now is built", MenuItem::submenu_of_feature("Git", Vec::new()), true),
        (
            "a submenu that holds one whose feature has nothing to offer now",
            MenuItem::Submenu { label: "Outer", items: vec![MenuItem::submenu_of_feature("Git", Vec::new())] },
            true,
        ),
        (
            "a submenu with separators and empty submenus but no command rows",
            MenuItem::Submenu { label: "Git", items: vec![MenuItem::Separator, MenuItem::Submenu { label: "Empty", items: Vec::new() }] },
            false,
        ),
    ];

    for (case, item, expected) in cases {
        // Act
        let is_implemented = item.is_implemented(|id| registry.is_implemented(id));

        // Assert
        assert_eq!(is_implemented, expected, "case: {case}");
    }
}

/// Covers NOTDONE-007: a submenu of a feature opens only while the feature gives it rows.
#[test]
fn submenu_of_feature_when_there_are_rows_or_none_should_open_only_with_some() {
    // Arrange
    let rows = vec![MenuItem::Command(CommandId::new("test.row"))];

    // Act
    let (empty, full) = (MenuItem::submenu_of_feature("Git", Vec::new()), MenuItem::submenu_of_feature("Git", rows.clone()));

    // Assert
    assert_eq!((empty.submenu_items(), full.submenu_items()), (None, Some(rows.as_slice())));
    assert_eq!(MenuItem::command_ids(&[empty]), []);
}

/// Covers QUICKACT-007: a row that opens a submenu lists its commands, and one without rows opens none.
#[test]
fn submenu_items_when_a_command_row_has_children_should_return_them() {
    // Arrange
    let (outer, inner) = (CommandId::new("test.outer"), CommandId::new("test.inner"));
    let children = vec![MenuItem::Command(inner)];
    let parent = MenuItem::CommandRow(MenuCommandRow::new(outer).with_children(children.clone()));
    let plain = MenuItem::CommandRow(MenuCommandRow::new(outer));
    let submenu = MenuItem::Submenu { label: "Empty", items: Vec::new() };

    // Assert
    assert_eq!(parent.submenu_items(), Some(children.as_slice()));
    assert_eq!((plain.submenu_items(), submenu.submenu_items()), (None, Some([].as_slice())));
    assert_eq!(MenuItem::command_ids(&[parent]), [outer, inner]);
}
