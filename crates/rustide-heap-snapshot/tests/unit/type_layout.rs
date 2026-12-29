//! Unit tests for [`TypeLayout`] and what it consists of.

use crate::{FieldKind, ObjectShape, TypeLayout};

/// Covers MEMPROF-084.
#[test]
fn from_number_when_given_the_number_of_a_shape_should_return_that_shape() {
    for shape in ObjectShape::ALL {
        // Act
        let read = ObjectShape::from_number(shape.number());

        // Assert
        assert_eq!(read, Some(shape));
    }
}

/// Covers MEMPROF-084.
#[test]
fn from_number_when_given_the_number_of_a_kind_should_return_that_kind() {
    for kind in FieldKind::ALL {
        // Act
        let read = FieldKind::from_number(kind.number());

        // Assert
        assert_eq!(read, Some(kind));
    }
}

/// Covers MEMPROF-124.
#[test]
fn from_number_when_nothing_has_the_number_should_return_none() {
    // Act
    let (shapes, kinds) = ([3, u32::MAX].map(ObjectShape::from_number), [16, u32::MAX].map(FieldKind::from_number));

    // Assert
    assert_eq!((shapes, kinds), ([None; 2], [None; 2]));
}

/// Covers MEMPROF-084.
#[test]
fn default_when_called_should_know_no_field() {
    // Act
    let layout = TypeLayout::default();

    // Assert
    assert_eq!((layout.shape, layout.fields.len()), (ObjectShape::Plain, 0));
}
