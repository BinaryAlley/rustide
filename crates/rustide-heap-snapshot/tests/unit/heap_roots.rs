//! Unit tests for [`HeapRoots`].

use crate::{AnalysisProgress, HeapRoot, HeapRoots, HeapSnapshotError, ObjectNumber, RootKind, SnapshotPart};

#[test]
fn new_when_roots_are_in_any_order_should_put_those_of_an_object_together() {
    // Arrange
    let root = |object, kind, number| HeapRoot { object: ObjectNumber::new(object), kind, number };
    let handle = root(4, RootKind::Handle, 0);
    let local_variable = root(4, RootKind::LocalVariable, 1);
    let static_field = root(1, RootKind::StaticField, 2);

    // Act
    let roots = HeapRoots::new(5, vec![handle, local_variable, static_field], &AnalysisProgress::default()).expect("the objects are there");

    // Assert
    assert_eq!(roots.held_objects(), [1, 4]);
    assert_eq!(roots.roots_of(ObjectNumber::new(4)), [local_variable, handle]);
    assert_eq!(roots.roots_of(ObjectNumber::new(2)), []);
    assert!(roots.holds(ObjectNumber::new(1)) && !roots.holds(ObjectNumber::new(2)));
}

#[test]
fn new_when_a_handle_is_weak_should_leave_it_out() {
    // Arrange
    let weak = HeapRoot { object: ObjectNumber::new(0), kind: RootKind::WeakHandle, number: 0 };

    // Act
    let roots = HeapRoots::new(1, vec![weak], &AnalysisProgress::default()).expect("the object is there");

    // Assert
    assert_eq!((roots.held_objects(), roots.holds(ObjectNumber::new(0))), (&[][..], false));
}

#[test]
fn new_when_a_root_holds_an_object_that_is_not_there_should_return_out_of_range() {
    // Arrange
    let root = HeapRoot { object: ObjectNumber::new(3), kind: RootKind::Other, number: 0 };

    // Act
    let result = HeapRoots::new(3, vec![root], &AnalysisProgress::default());

    // Assert
    assert_eq!(result.err(), Some(HeapSnapshotError::OutOfRange { part: SnapshotPart::Roots, place: 0, number: 3, count: 3 }));
}

#[test]
fn new_when_canceled_should_return_canceled() {
    // Arrange
    let root = HeapRoot { object: ObjectNumber::new(0), kind: RootKind::Other, number: 0 };
    let progress = AnalysisProgress::default();
    progress.cancel();

    // Act
    let result = HeapRoots::new(1, vec![root], &progress);

    // Assert
    assert_eq!(result.err(), Some(HeapSnapshotError::Canceled));
}
