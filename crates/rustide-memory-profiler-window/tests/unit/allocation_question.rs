//! Unit tests for the names of what allocations are about.

use rustide_heap_snapshot::{AllocationPart, AllocationSubject};

use super::{AllocationView, subject_of_row, subject_row};

/// Covers MEMPROF-140: the name of each row leads back to what it is about.
#[test]
fn subject_of_row_when_it_is_the_name_of_a_row_should_return_its_subject() {
    let subjects = [
        AllocationSubject::Type(0),
        AllocationSubject::Method(12),
        AllocationSubject::Place(u32::MAX),
        AllocationSubject::Part(AllocationPart::Type, 1),
        AllocationSubject::Part(AllocationPart::Namespace, 2),
        AllocationSubject::Part(AllocationPart::Assembly, 3),
    ];

    for subject in subjects {
        // Act
        let row = subject_row(subject);

        // Assert
        assert_eq!(subject_of_row(&row), Some(subject), "{row}");
    }
}

/// Covers MEMPROF-140: everything else is the name of no row.
#[test]
fn subject_of_row_when_the_text_is_no_name_should_return_none() {
    for row in ["", "-", "type", "type-", "type-x", "type-+1", "type--1", "type-4294967296", "part-1", "part-method-1", "thread-1", "Type-1", " type-1"] {
        // Act
        let subject = subject_of_row(row);

        // Assert
        assert_eq!(subject, None, "{row:?}");
    }
}

/// Covers MEMPROF-140: each view has a name of its own.
#[test]
fn named_when_it_is_the_name_of_a_view_should_return_that() {
    for view in AllocationView::ALL {
        // Act
        let found = AllocationView::named(view.name());

        // Assert
        assert_eq!(found, Some(view));
    }
    assert_eq!(AllocationView::named("nothing"), None);
}
