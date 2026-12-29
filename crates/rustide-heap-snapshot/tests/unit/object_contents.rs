//! Unit tests for [`ObjectContents`] and [`AddressWidth`].

use rustide_testkit::Override;

use crate::{
    AddressWidth, AnalysisProgress, FieldValue, HeapSnapshotError, ObjectContents, ObjectNumber, SnapshotPart, TypeLayout,
    fixtures::{ContentsFixture, ContentsOverrides, layouts},
};

/// Covers MEMPROF-084: the bytes of every object are found, also behind the first of those whose place is kept.
#[test]
fn values_of_when_there_are_many_objects_should_return_the_values_of_each() {
    // Arrange
    let texts: Vec<String> = (0..200).map(|number| "x".repeat(number % 7) + &number.to_string()).collect();
    let nodes: Vec<(i32, u64)> = (0..200).map(|number| (number - 100, 0x5000)).collect();
    let overrides = ContentsOverrides { texts: Override::Fixed(texts.clone()), nodes: Override::Fixed(nodes.clone()) };
    let heap = ContentsFixture::default().create_with(overrides);
    let (objects, contents) = (heap.objects(), heap.contents());
    let values_of = |object| contents.values_of(&objects.as_objects(), ObjectNumber::new(object)).expect("the object is there");

    // Act
    let read_texts: Vec<Option<String>> = (0..200).map(|object| values_of(object).text(0..100)).collect();
    let read_nodes: Vec<Vec<FieldValue>> = (200..400).map(|object| values_of(object).fields().map(|(_, value)| value).collect()).collect();

    // Assert
    assert_eq!(read_texts, texts.into_iter().map(Some).collect::<Vec<_>>());
    let expected = nodes.into_iter().map(|(count, next)| vec![FieldValue::Reference(next), FieldValue::Signed(count.into())]);
    assert_eq!(read_nodes, expected.collect::<Vec<_>>());
}

/// Covers MEMPROF-084.
#[test]
fn values_of_when_the_object_is_not_there_should_return_none() {
    // Arrange
    let heap = ContentsFixture::default().create();
    let objects = heap.objects();

    // Act
    let contents = heap.contents();
    let values = contents.values_of(&objects.as_objects(), ObjectNumber::new(1_000));

    // Assert
    assert!(values.is_none(), "an object that is not there has values");
}

/// Covers MEMPROF-124.
#[test]
fn new_when_the_bytes_or_layouts_do_not_fit_should_return_the_difference() {
    // Arrange
    let heap = ContentsFixture::default().create();
    let (objects, bytes) = (heap.objects(), heap.object_bytes().concat());
    let length = bytes.len();
    let new = |given: Vec<u8>, layouts: Vec<TypeLayout>| {
        let progress = AnalysisProgress::default();
        ObjectContents::new(&objects.as_objects(), given.into(), layouts, AddressWidth::Eight, &progress).map(|contents| contents.bytes().len())
    };

    // Act
    let results = [new(bytes.clone(), layouts()), new(vec![0; length - 1], layouts()), new(vec![0; length + 1], layouts()), new(bytes, Vec::new())];

    // Assert
    let mismatch = |part, expected, actual| Err(HeapSnapshotError::LengthMismatch { part, expected, actual });
    let expected = [
        Ok(length),
        mismatch(SnapshotPart::Contents, length, length - 1),
        mismatch(SnapshotPart::Contents, length, length + 1),
        mismatch(SnapshotPart::Layouts, 2, 0),
    ];
    assert_eq!(results, expected);
}

/// Covers MEMPROF-125.
#[test]
fn new_when_canceled_should_return_canceled() {
    // Arrange
    let heap = ContentsFixture::default().create();
    let progress = AnalysisProgress::default();
    progress.cancel();

    // Act
    let result = ObjectContents::new(&heap.objects().as_objects(), heap.object_bytes().concat().into(), layouts(), AddressWidth::Eight, &progress);

    // Assert
    assert_eq!(result.err(), Some(HeapSnapshotError::Canceled));
}

/// Covers MEMPROF-144: what is written down about the contents, as in a log, has none of them.
#[test]
fn debug_when_called_should_not_show_a_text() {
    // Arrange
    let texts = Override::Fixed(vec!["A".repeat(20)]);
    let heap = ContentsFixture::default().create_with(ContentsOverrides { texts, ..ContentsOverrides::default() });
    let (objects, contents) = (heap.objects(), heap.contents());

    // Act
    let shown = format!("{contents:?} {:?}", contents.values_of(&objects.as_objects(), ObjectNumber::new(0)));

    // Assert
    assert!(!shown.contains("65") && !shown.contains("AA"), "the text is shown: {shown}");
}

/// Covers MEMPROF-104.
#[test]
fn from_bytes_when_no_computer_has_the_width_should_return_none() {
    // Act
    let widths = [4, 8, 0, 16].map(AddressWidth::from_bytes);

    // Assert
    assert_eq!(widths, [Some(AddressWidth::Four), Some(AddressWidth::Eight), None, None]);
}

/// Covers MEMPROF-124: a size that no object can have gives no bytes.
#[test]
fn kept_of_when_the_size_is_smaller_than_the_head_should_return_nothing() {
    // Act
    let kept = [AddressWidth::Four.kept_of(12), AddressWidth::Eight.kept_of(24), AddressWidth::Eight.kept_of(15)];

    // Assert
    assert_eq!(kept, [4, 8, 0]);
}
