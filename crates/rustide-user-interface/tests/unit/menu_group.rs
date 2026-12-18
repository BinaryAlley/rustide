//! Unit tests for [`MenuGroup`].

use gpui::TestAppContext;
use rustide_commands::{CommandId, MenuItem};

use crate::{GroupPlace, MenuGroup, menu_group::menus_with_groups, register_menu_group};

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
