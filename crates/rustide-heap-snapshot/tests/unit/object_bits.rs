//! Unit tests for [`ObjectBits`].

use crate::object_bits::ObjectBits;

#[test]
fn insert_when_object_is_new_known_or_not_there_should_say_whether_it_was_added() {
    // Arrange
    let mut bits = ObjectBits::new(65).expect("there is memory");
    let cases = [("new", 64, true), ("known", 64, false), ("not there", 65, false), ("far away", u32::MAX, false)];

    for (case, object, expected) in cases {
        // Act
        let was_added = bits.insert(object);

        // Assert
        assert_eq!(was_added, expected, "case: {case}");
    }
    assert!(bits.contains(64) && !bits.contains(65) && !bits.contains(0));
}

#[test]
fn numbers_when_called_should_return_the_objects_in_order() {
    // Arrange
    let mut bits = ObjectBits::new(200).expect("there is memory");
    for object in [199, 0, 64, 63] {
        assert!(bits.insert(object), "{object} was in it already");
    }

    // Act
    let numbers: Vec<u32> = bits.numbers().collect();

    // Assert
    assert_eq!((numbers, bits.count()), (vec![0, 63, 64, 199], 4));
}
