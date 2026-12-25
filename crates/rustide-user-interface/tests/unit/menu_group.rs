//! Unit tests for [`MenuGroup`].

use std::{cell::Cell, rc::Rc};

use gpui::TestAppContext;
use rustide_commands::{CommandId, MenuItem};

use crate::{
    CommandDispatcher, GroupPlace, MenuGroup,
    menu_group::{has_submenu_rows, menus_with_groups, set_submenu_icon, set_submenu_visibility, submenu_icon, visible_rows},
    register_menu_group, register_submenu_rows,
};

/// The documented answer to a group that holds separators all the same: they are dropped among its own rows, and kept as they are inside its submenus.
#[test]
fn menus_with_groups_when_a_group_holds_separators_should_drop_them_and_keep_those_in_its_submenus() {
    // Arrange
    let context = TestAppContext::single();
    let [first, second] = ["test.first", "test.second"].map(|id| MenuItem::Command(CommandId::new(id)));
    let submenu = MenuItem::Submenu { label: "Reports", items: vec![first.clone(), MenuItem::Separator, second.clone()] };
    let items = vec![MenuItem::Separator, first.clone(), MenuItem::Separator, submenu.clone(), second.clone(), MenuItem::Separator];
    context
        .update(|app| register_menu_group(app, MenuGroup { id: "test.separated", menu: &["Analyze"], place: GroupPlace::new(100), items }))
        .expect("the id is new");

    // Act
    let menus = context.read(menus_with_groups);

    // Assert
    let analyze = menus.into_iter().find(|menu| menu.label == "Analyze").map(|menu| menu.items);
    assert_eq!(analyze, Some(vec![first, submenu, second]));
}

#[test]
fn visible_rows_when_commands_are_not_visible_should_leave_out_their_rows_and_the_separators_they_leave_behind() {
    // Arrange
    let context = TestAppContext::single();
    let [shown, other, hidden] = ["test.shown", "test.other", "test.hidden"].map(|id| MenuItem::Command(CommandId::new(id)));
    let dimmed = MenuItem::DisabledCommand(CommandId::new("test.hidden"));
    let submenu = |items: Vec<MenuItem>| MenuItem::Submenu { label: "Reports", items };
    context.update(|app| CommandDispatcher::set_visibility(app, CommandId::new("test.hidden"), Rc::new(|_| false)));
    let cases = [
        ("nothing", Vec::new(), Vec::new()),
        ("no hidden row", vec![shown.clone(), MenuItem::Separator], vec![shown.clone(), MenuItem::Separator]),
        ("only hidden rows", vec![hidden.clone(), MenuItem::Separator, dimmed.clone()], Vec::new()),
        (
            "a hidden row in a group",
            vec![hidden.clone(), shown.clone(), MenuItem::Separator, other.clone()],
            vec![shown.clone(), MenuItem::Separator, other.clone()],
        ),
        (
            "a hidden group between two",
            vec![shown.clone(), MenuItem::Separator, hidden.clone(), MenuItem::Separator, other.clone()],
            vec![shown.clone(), MenuItem::Separator, other.clone()],
        ),
        ("a hidden group at the end", vec![shown.clone(), MenuItem::Separator, dimmed], vec![shown.clone()]),
        ("a hidden row in a submenu", vec![submenu(vec![hidden.clone(), other.clone()])], vec![submenu(vec![other])]),
        ("a submenu of hidden rows", vec![shown.clone(), submenu(vec![hidden])], vec![shown, submenu(Vec::new())]),
    ];

    for (case, items, expected) in cases {
        // Act
        let rows = context.read(|app| visible_rows(items, app));

        // Assert
        assert_eq!(rows, expected, "case: {case}");
    }
}

/// Covers MENUBAR-052: a submenu that is left out takes its row, its rows and the separator beside it along, also inside another submenu, and the last
/// visibility that a label was given counts.
#[test]
fn visible_rows_when_a_submenu_comes_and_goes_should_list_it_only_while_its_visibility_says_so() {
    // Arrange
    let context = TestAppContext::single();
    let row = MenuItem::Command(CommandId::new("test.shown"));
    let reports = MenuItem::Submenu { label: "Reports", items: vec![row.clone()] };
    let outer = |items: Vec<MenuItem>| MenuItem::Submenu { label: "Outer", items };
    let items = vec![reports.clone(), MenuItem::Separator, outer(vec![row.clone(), MenuItem::Separator, reports])];
    let is_there = Rc::new(Cell::new(false));
    let asked = Rc::clone(&is_there);
    context.update(|app| {
        set_submenu_visibility(app, "Reports", Rc::new(|_| true));
        set_submenu_visibility(app, "Reports", Rc::new(move |_| asked.get()));
    });

    // Act
    let left_out = context.read(|app| visible_rows(items.clone(), app));
    is_there.set(true);
    let listed = context.read(|app| visible_rows(items.clone(), app));

    // Assert
    assert_eq!(left_out, [outer(vec![row])]);
    assert_eq!(listed, items);
}

/// Covers MENUBAR-056: a submenu has the icon that its label was given last, and none before; the others have none.
#[test]
fn submenu_icon_when_a_label_was_given_icons_should_return_the_last_one() {
    // Arrange
    let context = TestAppContext::single();
    let before = context.read(|app| submenu_icon("Reports", app));
    context.update(|app| {
        set_submenu_icon(app, "Reports", "folder-open");
        set_submenu_icon(app, "Reports", "gear");
    });

    // Act
    let given = context.read(|app| ["Reports", "Outer"].map(|label| submenu_icon(label, app)));

    // Assert
    assert_eq!(before, None);
    assert_eq!(given, [Some("gear"), None]);
}

#[test]
fn has_submenu_rows_when_a_feature_gives_rows_or_none_should_say_whether_there_are_any() {
    // Arrange
    let context = TestAppContext::single();
    let count = Rc::new(Cell::new(0));
    let given = Rc::clone(&count);
    let without_feature = context.read(|app| has_submenu_rows("Reports", app));
    let rows = Rc::new(move |_: &gpui::App| vec![MenuItem::Command(CommandId::new("test.report")); given.get()]);
    context.update(|app| register_submenu_rows(app, "Reports", rows)).expect("the label is new");

    // Act
    let while_empty = context.read(|app| has_submenu_rows("Reports", app));
    count.set(1);
    let while_filled = context.read(|app| has_submenu_rows("Reports", app));

    // Assert
    assert_eq!([without_feature, while_empty, while_filled], [false, false, true]);
}
