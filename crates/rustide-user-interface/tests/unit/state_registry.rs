//! Unit tests for [`StateRegistry`].

use std::rc::Rc;

use gpui::TestAppContext;
use serde_json::json;

use crate::StateRegistry;

#[test]
fn register_when_ids_are_new_should_list_them_sorted_and_read_them() {
    // Arrange
    let context = TestAppContext::single();

    // Act
    let registered = context.update(|app| {
        StateRegistry::register(app, "test.second", "The second.", Rc::new(|_| json!(2)))?;
        StateRegistry::register(app, "test.first", "The first.", Rc::new(|_| json!({ "value": 1 })))
    });

    // Assert
    assert_eq!(registered, Ok(()));
    assert_eq!(context.read(StateRegistry::states), [("test.first", "The first."), ("test.second", "The second.")]);
    assert_eq!(context.read(|app| StateRegistry::read(app, "test.first")), Some(json!({ "value": 1 })));
}

#[test]
fn register_when_id_is_taken_should_fail_and_keep_the_first() {
    // Arrange
    let context = TestAppContext::single();
    context.update(|app| StateRegistry::register(app, "test.state", "First.", Rc::new(|_| json!(1)))).expect("the id is new");

    // Act
    let second = context.update(|app| StateRegistry::register(app, "test.state", "Second.", Rc::new(|_| json!(2))));

    // Assert
    assert_eq!(second, Err("test.state"));
    assert_eq!(context.read(|app| StateRegistry::read(app, "test.state")), Some(json!(1)));
}

#[test]
fn read_when_nothing_is_registered_should_return_none() {
    // Arrange
    let context = TestAppContext::single();

    // Act
    let value = context.read(|app| StateRegistry::read(app, "test.missing"));

    // Assert
    assert_eq!(value, None);
    assert_eq!(context.read(StateRegistry::states), []);
}
