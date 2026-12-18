//! Unit tests for [`ToolbarGroup`].

use std::rc::Rc;

use gpui::{App, TestAppContext};
use rustide_commands::CommandId;

use crate::{GroupPlace, ToolbarButton, ToolbarGroup, ToolbarItem, register_toolbar_group, toolbar_group::toolbar_with_groups};

/// The documented answer to a group that holds separators all the same.
#[test]
fn toolbar_with_groups_when_a_group_holds_separators_should_drop_them_and_end_the_group_with_one() {
    // Arrange
    let context = TestAppContext::single();
    let own_count = context.read(toolbar_with_groups).len();
    let button = || ToolbarItem::Button(ToolbarButton::new(CommandId::new("test.button"), "collapse-all", "Button"));
    let items = Rc::new(move |_: &App| vec![ToolbarItem::Separator, button(), ToolbarItem::Separator, button()]);
    context.update(|app| register_toolbar_group(app, ToolbarGroup { id: "test.separated", place: GroupPlace::new(1), items })).expect("the id is new");

    // Act
    let toolbar = context.read(toolbar_with_groups);

    // Assert
    assert_eq!(toolbar.len(), own_count + 3);
    assert!(matches!(toolbar[..3], [ToolbarItem::Button(_), ToolbarItem::Button(_), ToolbarItem::Separator]), "toolbar: {toolbar:?}");
}
