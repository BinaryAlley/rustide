//! Unit tests for [`AgentConnectionId`].

use crate::AgentConnectionId;

#[test]
fn new_when_numbers_differ_should_make_different_connections() {
    // Act
    let (first, second) = (AgentConnectionId::new(1), AgentConnectionId::new(u64::MAX));

    // Assert
    assert_ne!(first, second);
    assert_eq!((first.get(), second.get()), (1, u64::MAX));
}
