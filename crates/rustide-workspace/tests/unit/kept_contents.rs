//! Unit tests for what a [`KeptHeap`] with contents tells: its values, its equal strings, and the objects that nothing holds.

use rustide_heap_snapshot::{AnalysisProgress, FieldValue, HeapGeneration, HeapSnapshotError, ObjectNumber, SortDirection, TypeNumber, TypeTotal};

use crate::{
    HeapSet, KeptHeap, MemoryQueryError, ObjectListColumn, WantedSet,
    fixtures::{heap_with_contents, objects_and_links, told_contents},
};

/// Returns the numbers of the objects of `set`.
fn members(heap: &KeptHeap, set: &HeapSet) -> Vec<u32> {
    let sorted = heap.objects_of_set(set, ObjectListColumn::Address, SortDirection::Ascending, &AnalysisProgress::default());
    sorted.expect("nobody cancels").into_iter().map(ObjectNumber::get).collect()
}

/// Returns the heap without its contents, whose objects are linked.
fn heap_without_contents() -> KeptHeap {
    let (objects, links) = objects_and_links();
    let mut heap = KeptHeap::new(objects.into());
    heap.add_links(links.into());
    heap
}

/// Covers MEMPROF-105: what nothing holds is in no number and in no set but its own.
#[test]
fn choose_when_nothing_holds_some_objects_should_leave_them_out_of_every_other_set() {
    // Arrange
    let (heap, progress) = (heap_with_contents(), AnalysisProgress::default());
    let of_type = |number| WantedSet::OfType(HeapSet::all(), TypeNumber::new(number));
    let cases: [(WantedSet, &[u32], u64); 4] = [
        (of_type(0), &[0, 1], 52),
        (of_type(1), &[3], 32),
        (WantedSet::OfGeneration(HeapSet::all(), HeapGeneration::Generation2), &[0, 1, 3], 84),
        (WantedSet::NotHeld, &[2, 4], 62),
    ];
    for (wanted, expected, bytes) in cases {
        // Act
        let chosen = heap.choose(&wanted, &progress).expect("all is known");

        // Assert
        assert_eq!((members(&heap, &chosen.set), chosen.total.bytes), (expected.to_vec(), bytes), "{wanted:?}");
    }
    let totals = [(2, 52), (1, 32)].map(|(object_count, bytes)| TypeTotal { object_count, bytes });
    assert_eq!((heap.type_totals(), heap.total()), (&totals[..], TypeTotal { object_count: 3, bytes: 84 }));
    assert_eq!((members(&heap, &HeapSet::all()), heap.held_bytes()), (vec![0, 1, 3], Some(84)));
}

/// Covers MEMPROF-105: a snapshot that the runtime has told can have such objects too, but counts them.
#[test]
fn choose_when_the_snapshot_is_not_from_a_dump_should_still_know_what_nothing_holds() {
    // Arrange
    let heap = heap_without_contents();

    // Act
    let chosen = heap.choose(&WantedSet::NotHeld, &AnalysisProgress::default()).expect("the objects are linked");

    // Assert
    assert_eq!((members(&heap, &chosen.set), heap.total().object_count), (vec![2, 4], 5));
}

/// Covers MEMPROF-084.
#[test]
fn values_of_when_the_snapshot_has_contents_should_return_texts_fields_and_names() {
    // Arrange
    let heap = heap_with_contents();
    let [text, holder] = [0, 3].map(ObjectNumber::new);

    // Act
    let shown = heap.values_of(text).and_then(|values| values.text(0..1_000));
    let fields = heap.values_of(holder).map(|values| values.fields().map(|(field, value)| (field.name.clone(), value)).collect::<Vec<_>>());

    // Assert
    assert_eq!((shown.as_deref(), heap.has_contents(), heap.missing_bytes()), (Some("ab"), true, Some(3)));
    assert_eq!(fields, Some(vec![("Next".to_owned(), FieldValue::Reference(0x1000)), ("Count".to_owned(), FieldValue::Signed(7))]));
    assert_eq!((heap.reference_name(holder, text).as_deref(), heap.reference_name(text, holder)), (Some("Next"), None));
}

/// Covers MEMPROF-067: strings that nothing holds do not count.
#[test]
fn equal_strings_when_texts_repeat_should_give_the_groups_as_sets() {
    // Arrange
    let (heap, progress) = (heap_with_contents(), AnalysisProgress::default());

    // Act
    let found = heap.equal_strings(&HeapSet::all(), &progress).expect("nobody cancels");
    let sets = [Some(0), None, Some(9)].map(|place| heap.choose(&WantedSet::WithEqualText(found.clone(), place), &progress).expect("all is known"));

    // Assert
    assert_eq!((found.groups().len(), found.wasted_bytes(), found.string_count()), (1, 26, 2));
    assert_eq!(sets.map(|chosen| members(&heap, &chosen.set)), [vec![0, 1], vec![0, 1], Vec::new()]);
}

/// Covers MEMPROF-112: without a dump there are no texts, which is not the same as no equal ones.
#[test]
fn equal_strings_when_the_snapshot_has_no_contents_should_say_so() {
    // Arrange
    let heap = heap_without_contents();

    // Act
    let result = heap.equal_strings(&HeapSet::all(), &AnalysisProgress::default());

    // Assert
    assert_eq!(result.err(), Some(MemoryQueryError::WithoutContents));
    assert_eq!((heap.has_contents(), heap.missing_bytes()), (false, None));
    assert!(heap.values_of(ObjectNumber::new(0)).is_none(), "there are values without contents");
}

/// Covers MEMPROF-125.
#[test]
fn with_contents_when_canceled_should_end() {
    // Arrange
    let ((objects, links), progress) = (objects_and_links(), AnalysisProgress::default());
    progress.cancel();

    // Act
    let result = objects.with_contents(None, (told_contents().contents(), 0), &links, &progress);

    // Assert
    assert_eq!(result.err(), Some(HeapSnapshotError::Canceled));
}
