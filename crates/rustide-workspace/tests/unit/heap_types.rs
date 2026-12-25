//! Unit tests for [`HeapTypes`].

use rustide_heap_snapshot::{HeapSnapshotError, MAXIMUM_TYPE_COUNT, SnapshotPart, TypeNumber};
use rustide_process_diagnostics::{RuntimeModuleId, RuntimeTypeId, ToldType};

use crate::heap_types::HeapTypes;

/// Returns what a runtime tells of the type `id` with `name`.
fn told(id: u64, name: &str) -> ToldType {
    let (id, module_id) = (RuntimeTypeId::new(id), RuntimeModuleId::new(1));
    ToldType { id, module_id, name: name.to_owned(), is_array: true, is_delegate: false, has_finalizer: false }
}

/// Covers MEMPROF-053: the name can come before the first object of the type, after it or never.
#[test]
fn into_parts_when_types_were_seen_in_any_order_should_give_each_one_number_and_its_name() {
    // Arrange
    let mut types = HeapTypes::default();
    types.tell(&told(7, "Before")).expect("there is room");
    let numbers = [9, 7, 9, 8].map(|id| types.number_of(RuntimeTypeId::new(id)));
    types.tell(&told(9, "Old")).expect("there is room");
    types.tell(&told(9, "New\r\nline")).expect("there is room");
    types.tell(&told(9, "")).expect("there is room");

    // Act
    let (types, found) = types.into_parts();

    // Assert
    assert_eq!(numbers, [Ok(1), Ok(0), Ok(1), Ok(2)]);
    let names: Vec<_> = types.iter().map(|kind| (kind.id.get(), kind.name.as_deref(), kind.is_array)).collect();
    assert_eq!(names, [(7, Some("Before"), true), (9, Some("New\u{FFFD}\u{FFFD}line"), true), (8, None, false)]);
    assert_eq!((found.find(RuntimeTypeId::new(9)), found.find(RuntimeTypeId::new(1))), (Some(TypeNumber::new(1)), None));
}

/// Covers MEMPROF-124: there are never more types than allowed, not even for a moment.
#[test]
fn number_of_when_there_are_too_many_types_should_fail() {
    // Arrange
    let mut types = HeapTypes::default();
    let limit = u64::try_from(MAXIMUM_TYPE_COUNT).expect("the limit is small");
    for id in 0..limit {
        types.number_of(RuntimeTypeId::new(id)).expect("there is room");
    }

    // Act
    let results = (types.number_of(RuntimeTypeId::new(limit)), types.number_of(RuntimeTypeId::new(0)));

    // Assert
    assert_eq!(results.0, Err(HeapSnapshotError::TooMany { part: SnapshotPart::Types, limit, count: limit + 1 }));
    assert_eq!((results.1, types.count()), (Ok(0), MAXIMUM_TYPE_COUNT));
}
