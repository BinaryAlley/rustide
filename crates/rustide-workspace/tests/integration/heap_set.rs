//! Integration tests for the sets of a [`rustide_workspace::KeptHeap`]: what is in them, what they retain, and where they are in the heap.

use rustide_heap_snapshot::{AnalysisProgress, HeapGeneration, ObjectNumber, SortDirection, TypeNumber, TypeTotal};
use rustide_process_diagnostics::{HeapPart, ObjectAddress, RuntimeTypeId, ToldGeneration, ToldObject, ToldRoot, ToldRootKind, fixtures::FakeHeapStep};
use rustide_workspace::{HeapSet, KeptHeap, MemoryQueryError, ObjectListColumn, WantedSet};

use crate::memory_session::{heap_of, session_with, take};

/// Returns the small heap with an object of 40 bytes that waits for its finalizer, and with stretches for all but that one.
fn heap_with_a_waiting_object() -> KeptHeap {
    let waiting = ToldObject { address: ObjectAddress::new(0x60_000), size: 40, type_id: RuntimeTypeId::new(0x13), reference_count: 0 };
    let root = ToldRoot {
        object: waiting.address,
        kind: ToldRootKind::Finalizer,
        is_pinning: false,
        is_weak: false,
        is_interior: false,
        is_counted: false,
        method: None,
    };
    let stretch = |part, start, length| FakeHeapStep::Generation(ToldGeneration { part, start: ObjectAddress::new(start), length });
    let added = [
        FakeHeapStep::Objects(2, vec![waiting]),
        FakeHeapStep::Roots(1, vec![root]),
        stretch(HeapPart::Generation2, 0x2000, 100),
        stretch(HeapPart::Large, 0x3000, 200_000),
    ];
    let (_computer, profiler, mut session) = session_with(&FakeHeapStep::small_heap_with(&added, FakeHeapStep::is_collection_end));
    let id = take(&profiler, &mut session);
    heap_of(&session, id)
}

/// Returns the addresses of the objects of `set`.
#[expect(clippy::expect_used, reason = "A test cannot go on without it.")]
fn addresses(heap: &KeptHeap, set: &HeapSet) -> Vec<u64> {
    let objects = heap.objects_of_set(set, ObjectListColumn::Address, SortDirection::Ascending, &AnalysisProgress::default()).expect("nobody cancels");
    objects.into_iter().filter_map(|object| heap.address_of(object)).collect()
}

/// Covers MEMPROF-052, MEMPROF-063, MEMPROF-064, MEMPROF-067, MEMPROF-068 and MEMPROF-077.
#[test]
fn choose_when_sets_are_wanted_should_give_their_objects_and_sizes() {
    // Arrange
    let heap = heap_with_a_waiting_object();
    let [list, action] = [0x2000, 0x2020].map(|address| heap.object_at(address).expect("the object is there"));
    let of_the_list = heap.choose(&WantedSet::RetainedByObject(list), &AnalysisProgress::default()).expect("all is known").set;
    let array = TypeNumber::new(2);
    let cases: [(&str, WantedSet, &[u64], u64); 8] = [
        ("a type", WantedSet::OfType(HeapSet::all(), array), &[0x3000], 200_000),
        ("what an object retains", WantedSet::RetainedByObject(list), &[0x2000, 0x2020, 0x3000], 200_056),
        ("a type of that", WantedSet::OfType(of_the_list.clone(), array), &[0x3000], 200_000),
        ("a type that is not in it", WantedSet::OfType(of_the_list, TypeNumber::new(3)), &[], 0),
        // The list refers to the array too, so the delegate holds only itself.
        ("what a set retains", WantedSet::RetainedBySet(HeapSet::of_type(TypeNumber::new(1))), &[0x2020], 24),
        ("a part of the heap", WantedSet::OfGeneration(HeapSet::all(), HeapGeneration::Generation2), &[0x2000, 0x2020], 56),
        ("what waits for a finalizer", WantedSet::WaitingForFinalizer, &[0x60_000], 40),
        ("what is pinned", WantedSet::Pinned, &[0x2000], 32),
    ];

    for (case, wanted, expected, bytes) in cases {
        // Act
        let chosen = heap.choose(&wanted, &AnalysisProgress::default()).expect("all is known");

        // Assert
        assert_eq!(addresses(&heap, &chosen.set), expected, "{case}");
        let object_count = u64::try_from(expected.len()).unwrap_or_default();
        assert_eq!((chosen.total, chosen.only.is_some()), (TypeTotal { object_count, bytes }, object_count == 1), "{case}");
    }
    assert_eq!(heap.type_of(action), Some(TypeNumber::new(1)));
}

/// Covers MEMPROF-061 and MEMPROF-064.
#[test]
fn figures_of_when_the_set_is_a_part_should_count_only_what_is_in_it() {
    // Arrange
    let heap = heap_with_a_waiting_object();
    let progress = AnalysisProgress::default();
    let array = heap.object_at(0x3000).expect("the object is there");
    let set = heap.choose(&WantedSet::RetainedByObject(array), &progress).expect("all is known").set;

    // Act
    let figures = heap.figures_of(&set, &progress).expect("nobody cancels");
    let of_all = heap.figures_of(&HeapSet::all(), &progress).expect("nobody cancels");

    // Assert
    let counts: Vec<u64> = figures.totals().iter().map(|total| total.object_count).collect();
    assert_eq!((counts, figures.total().bytes), (vec![0, 0, 1, 0], 200_000));
    assert_eq!((figures.retained_sizes(), figures.retained_total()), (Some(&[0, 0, 200_000, 0][..]), Some(200_000)));
    assert_eq!((of_all.total(), of_all.retained_total(), of_all.retained_sizes()), (heap.total(), heap.held_bytes(), heap.type_retained_sizes()));
}

/// Covers MEMPROF-066, MEMPROF-067, MEMPROF-068 and MEMPROF-077.
#[test]
fn fill_when_the_runtime_told_the_stretches_should_tell_how_full_each_is() {
    // Arrange
    let heap = heap_with_a_waiting_object();
    let progress = AnalysisProgress::default();

    // Act
    let fills = heap.fill(&progress).expect("nobody cancels");
    let totals = heap.generation_totals(&HeapSet::all(), &progress).expect("nobody cancels");
    let largest = heap.largest_of(&HeapSet::all(), 2, &progress).expect("all is known");
    let outermost = heap.outermost_by_type(&progress).expect("all is known");

    // Assert
    let told: Vec<_> = fills.iter().map(|fill| (fill.generation, fill.total_bytes, fill.used.bytes, fill.pinned.bytes)).collect();
    assert_eq!(told, [(HeapGeneration::Generation2, 100, 56, 32), (HeapGeneration::Large, 200_000, 200_000, 0), (HeapGeneration::Other, 0, 40, 0)]);
    assert_eq!(totals.map(|total| total.object_count), [0, 0, 2, 1, 0, 1]);
    assert_eq!(largest.into_iter().filter_map(|object| heap.address_of(object)).collect::<Vec<_>>(), [0x2000, 0x3000]);
    assert_eq!(outermost.iter().map(|total| total.bytes).collect::<Vec<_>>(), [200_056, 0, 0, 40]);
}

/// Covers MEMPROF-081 to MEMPROF-083.
#[test]
fn references_of_when_objects_refer_to_each_other_should_tell_both_directions() {
    // Arrange
    let heap = heap_with_a_waiting_object();
    let [list, action, array] = [0x2000, 0x2020, 0x3000].map(|address| heap.object_at(address).expect("the object is there"));

    // Act
    let paths = heap.paths_to_roots(array, &AnalysisProgress::default()).expect("the references are known");

    // Assert
    assert!(heap.references_of(list).is_some_and(|targets| targets.contains(&action.get()) && targets.contains(&array.get())));
    assert_eq!(heap.holders_of(array), Some(&[list.get(), action.get()][..]));
    assert_eq!((paths.path_count(), paths.path(0)), (1, Some(vec![array, list])));
    assert_eq!((heap.branches_of(array, &paths), heap.is_held(array)), (vec![list], Some(true)));
}

/// Covers MEMPROF-130.
#[test]
fn choose_when_canceled_should_end() {
    // Arrange
    let heap = heap_with_a_waiting_object();
    let progress = AnalysisProgress::default();
    progress.cancel();
    let wanted = [
        WantedSet::RetainedBySet(HeapSet::all()),
        WantedSet::RetainedByObject(ObjectNumber::new(0)),
        WantedSet::OfGeneration(HeapSet::all(), HeapGeneration::Large),
    ];

    for set in wanted {
        // Act
        let result = heap.choose(&set, &progress);

        // Assert
        assert!(matches!(result, Err(MemoryQueryError::Analysis { .. })), "{set:?} {result:?}");
    }
}
