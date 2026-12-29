//! Unit tests for [`ObjectSet`].

use crate::{HeapSnapshotError, ObjectNumber, ObjectSet, object_bits::ObjectBits, object_set::Members};

#[test]
fn objects_when_set_is_a_range_should_keep_its_order() {
    // Arrange
    let set = ObjectSet::from_range(&[5, 2, 9]);

    // Act
    let objects: Vec<ObjectNumber> = set.objects().collect();

    // Assert
    assert_eq!(objects, [5, 2, 9].map(ObjectNumber::new));
    assert_eq!(set.object_count(), 3);
}

#[test]
fn from_bits_when_set_is_small_or_large_should_hold_the_same_objects() {
    // Arrange
    let cases: [(&str, Vec<u32>); 4] =
        [("none", vec![]), ("few", vec![0, 63, 64, 999]), ("many", (0..1_000).step_by(3).collect()), ("all", (0..1_000).collect())];

    for (case, members) in cases {
        let mut bits = ObjectBits::new(1_000).expect("there is memory");
        for member in &members {
            assert!(bits.insert(*member), "{member} was in it already");
        }

        // Act
        let set = ObjectSet::from_bits(bits).expect("there is memory");

        // Assert
        assert_eq!(set.object_count(), members.len(), "case: {case}");
        assert!(set.objects().map(ObjectNumber::get).eq(members.iter().copied()), "case: {case}");
        assert_eq!(matches!(set.0, Members::Marked(_)), members.len() > 1_000 / 32, "case: {case}");
    }
}

/// Covers MEMPROF-121: all objects of a snapshot are kept as their number alone.
#[test]
fn every_when_asked_for_should_have_each_object_once() {
    // Act
    let set = ObjectSet::every(70);

    // Assert
    assert!(set.objects().map(ObjectNumber::get).eq(0..70));
    let bits = set.as_bits(70).expect("there is memory");
    assert_eq!((set.object_count(), bits.count(), bits.contains(69), bits.contains(70)), (70, 70, true, false));
}

/// Covers MEMPROF-121.
#[test]
fn of_chosen_when_objects_are_in_any_order_should_have_each_once() {
    // Arrange
    let chosen = [9, 2, 9, 5, 4_000].map(|number| Ok(ObjectNumber::new(number)));

    // Act
    let set = ObjectSet::of_chosen(1_000, chosen.into_iter()).expect("there is memory");
    let failed = ObjectSet::of_chosen(1_000, [Err(HeapSnapshotError::Canceled)].into_iter());

    // Assert
    assert_eq!(set.objects().map(ObjectNumber::get).collect::<Vec<_>>(), [2, 5, 9]);
    assert_eq!(failed.map(|empty| empty.object_count()), Err(HeapSnapshotError::Canceled));
}
