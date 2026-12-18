//! Unit tests for [`BackgroundDrop`].

use std::sync::Arc;

use gpui::TestAppContext;

use crate::BackgroundDrop;

#[test]
fn drop_when_the_value_was_not_taken_should_leave_it_to_the_background_executor() {
    // Arrange
    let context = TestAppContext::single();
    let value = Arc::new(());
    let holder = BackgroundDrop::new(Arc::clone(&value), context.executor());

    // Act
    drop(holder);

    // Assert
    let right_after = Arc::strong_count(&value);
    context.run_until_parked();
    assert_eq!((right_after, Arc::strong_count(&value)), (2, 1));
}

#[test]
fn take_when_called_twice_should_return_the_value_once() {
    // Arrange
    let context = TestAppContext::single();
    let mut holder = BackgroundDrop::new("value", context.executor());

    // Act
    let taken = [holder.take(), holder.take()];

    // Assert
    assert_eq!(taken, [Some("value"), None]);
}
