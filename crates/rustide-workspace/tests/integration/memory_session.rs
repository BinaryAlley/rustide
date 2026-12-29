//! Integration tests for [`rustide_workspace::MemorySession`]: what a snapshot tells, the list of snapshots and comparing two.

use std::fs;

use rustide_heap_snapshot::{AnalysisProgress, HeapRoot, ObjectNumber, RootKind, SortDirection, TypeNumber, TypeTotal};
use rustide_process_diagnostics::{
    HeapPart, ObjectAddress, RuntimeModuleId, RuntimeTypeId, SessionClock, ToldGeneration, ToldObject, ToldType,
    fixtures::{FakeHeapRuntime, FakeHeapStep},
};
use rustide_workspace::{
    KeptHeap, MemoryComparisonState, MemoryProfiler, MemoryQueryError, MemorySession, MemorySessionError, MemorySnapshotId, MemorySnapshotState,
    ObjectListColumn, fixtures::FakeMemoryProfiler,
};

/// Returns a computer with one program whose runtime tells `steps`, its profiler and a session for it.
pub(crate) fn session_with(steps: &[FakeHeapStep]) -> (FakeMemoryProfiler, MemoryProfiler, MemorySession) {
    let computer = FakeMemoryProfiler::new();
    let program = computer.add_program(1, "Shop", FakeHeapRuntime::telling(steps));
    let profiler = computer.start();
    let session = profiler.begin_session(program, &SessionClock::start());
    (computer, profiler, session)
}

/// Takes a snapshot and waits until everything about it is known.
#[expect(clippy::expect_used, reason = "A test cannot go on without it.")]
pub(crate) fn take(profiler: &MemoryProfiler, session: &mut MemorySession) -> MemorySnapshotId {
    let id = session.take_snapshot().expect("a snapshot can be taken");
    FakeMemoryProfiler::settle(profiler, session);
    id
}

/// Returns the heap of the snapshot `id`.
#[expect(clippy::expect_used, reason = "A test cannot go on without it.")]
pub(crate) fn heap_of(session: &MemorySession, id: MemorySnapshotId) -> KeptHeap {
    session.snapshot(id).and_then(|snapshot| snapshot.heap().cloned()).expect("the snapshot can be opened")
}

/// Returns the small heap with one more array of 1,000 bytes, and what the runtime tells of `types` before that.
fn grown_heap(types: Vec<ToldType>) -> Vec<FakeHeapStep> {
    let added = ToldObject { address: ObjectAddress::new(0x50_000), size: 1_000, type_id: RuntimeTypeId::new(0x12), reference_count: 0 };
    FakeHeapStep::small_heap_with(&[FakeHeapStep::Types(types), FakeHeapStep::Objects(2, vec![added])], FakeHeapStep::is_collection_end)
}

/// Covers MEMPROF-030, MEMPROF-034, MEMPROF-050, MEMPROF-051 and MEMPROF-100.
#[test]
fn take_snapshot_when_the_heap_is_told_should_keep_its_types_with_all_sizes_and_no_file() {
    // Arrange
    let stretch = |start, length| FakeHeapStep::Generation(ToldGeneration { part: HeapPart::Generation2, start: ObjectAddress::new(start), length });
    let steps = FakeHeapStep::small_heap_with(&[stretch(0x2000, 100), stretch(0x3000, 200_000)], FakeHeapStep::is_collection_end);
    let (computer, profiler, mut session) = session_with(&steps);

    // Act
    let id = take(&profiler, &mut session);

    // Assert
    let snapshot = session.snapshot(id).expect("the snapshot is there");
    assert_eq!((snapshot.name(), snapshot.state()), ("Snapshot 1", &MemorySnapshotState::Complete));
    assert!(snapshot.process_bytes().is_some() && snapshot.standstill().is_some_and(|time| !time.is_zero()) && snapshot.progress().is_none());
    let heap = heap_of(&session, id);
    assert_eq!((heap.total(), heap.heap_bytes()), (TypeTotal { object_count: 3, bytes: 200_056 }, 200_100));
    let totals: Vec<_> = heap.type_totals().iter().map(|total| (total.object_count, total.bytes)).collect();
    assert_eq!(totals, [(1, 32), (1, 24), (1, 200_000), (0, 0)]);
    assert_eq!((heap.type_retained_sizes(), heap.held_bytes()), (Some(&[200_056, 24, 200_000, 0][..]), Some(200_056)));
    let array = heap.type_at(TypeNumber::new(2)).expect("the type is there");
    assert_eq!((array.name.as_deref(), array.is_array, heap.types().len()), (Some("Shop.Order[]"), true, 4));
    assert_eq!(fs::read_dir(computer.temporary_folder()).map(Iterator::count).ok(), Some(0));
}

/// Covers MEMPROF-055.
#[test]
fn objects_of_type_when_sorted_should_give_the_objects_of_that_type_alone() {
    // Arrange
    let (_computer, profiler, mut session) = session_with(&grown_heap(Vec::new()));
    let id = take(&profiler, &mut session);
    let heap = heap_of(&session, id);
    let cases = [
        (ObjectListColumn::Address, SortDirection::Ascending, [0x3000, 0x50_000]),
        (ObjectListColumn::Address, SortDirection::Descending, [0x50_000, 0x3000]),
        (ObjectListColumn::Size, SortDirection::Ascending, [0x50_000, 0x3000]),
        // Nothing holds the added one, so it retains nothing.
        (ObjectListColumn::RetainedSize, SortDirection::Descending, [0x3000, 0x50_000]),
    ];

    for (column, direction, expected) in cases {
        // Act
        let objects = heap.objects_of_type(TypeNumber::new(2), column, direction, &AnalysisProgress::default()).expect("all is known");

        // Assert
        let addresses: Vec<_> = objects.iter().filter_map(|object| heap.address_of(*object)).collect();
        assert_eq!(addresses, expected, "{column:?} {direction:?}");
    }
    let canceled = AnalysisProgress::default();
    canceled.cancel();
    let result = heap.objects_of_type(TypeNumber::new(2), ObjectListColumn::Size, SortDirection::Ascending, &canceled);
    assert!(matches!(result, Err(MemoryQueryError::Analysis { .. })), "{result:?}");
}

/// Covers MEMPROF-056 and MEMPROF-058.
#[test]
fn what_holds_when_an_object_is_held_should_lead_to_the_roots_with_their_names() {
    // Arrange
    let (_computer, profiler, mut session) = session_with(&FakeHeapStep::small_heap());
    let id = take(&profiler, &mut session);
    let heap = heap_of(&session, id);
    let [first, second, third] = [0x2000, 0x2020, 0x3000].map(|address| heap.object_at(address).expect("the object is there"));

    // Act
    let paths = heap.what_holds(third, &AnalysisProgress::default()).expect("the dominators are known");

    // Assert
    assert_eq!((paths.shared.first(), paths.ways.len(), paths.has_more), (Some(&third), 2, false));
    assert_eq!(paths.ways, [vec![first], vec![second, first]]);
    assert_eq!((heap.type_of(third), heap.size_of(third), heap.retained_size_of(first)), (Some(TypeNumber::new(2)), 200_000, Some(200_056)));
    let roots = heap.roots_of(first).expect("the roots are known");
    let kinds: Vec<_> = roots.iter().map(|root| root.kind).collect();
    let local = RootKind::LocalVariable;
    let (field, thread_field, other) = (RootKind::StaticField, RootKind::ThreadStaticField, RootKind::Other);
    let handles = [RootKind::Handle, RootKind::PinningHandle, RootKind::CountedHandle];
    assert_eq!(kinds, [&[local, local, local, field, thread_field][..], &handles, &[RootKind::Finalizer, other]].concat());
    let fields: Vec<_> = roots.iter().filter_map(|root| heap.static_field_of(root)).map(|known| (known.name.as_str(), known.type_number)).collect();
    assert_eq!(fields.len(), 2);
    assert_eq!(fields.first(), Some(&("s_orders", Some(TypeNumber::new(0)))));
    assert_eq!((heap.roots_of(third), heap.unknown_address_count()), (Some(&[][..]), Some(0)));
    let no_root = HeapRoot { object: ObjectNumber::new(0), kind: RootKind::StaticField, number: 99 };
    assert_eq!(heap.static_field_of(&no_root), None);
}

/// Covers MEMPROF-031, MEMPROF-035 and MEMPROF-038: names are counted, and a deleted snapshot does not give its number back.
#[test]
fn delete_snapshot_when_others_follow_should_keep_those_and_their_names() {
    // Arrange
    let (_computer, profiler, mut session) = session_with(&FakeHeapStep::small_heap());
    let [first, second] = [take(&profiler, &mut session), take(&profiler, &mut session)];
    session.compare(first, second).expect("both can be compared");

    // Act
    let was_there = (session.delete_snapshot(first), session.delete_snapshot(first));

    // Assert
    let third = take(&profiler, &mut session);
    let names: Vec<_> = session.snapshots().iter().map(|snapshot| (snapshot.id(), snapshot.name())).collect();
    assert_eq!((was_there, names), ((true, false), vec![(second, "Snapshot 2"), (third, "Snapshot 3")]));
    assert!(session.comparison().is_none());
    assert!(first < second && second < third);
}

/// Covers MEMPROF-031.
#[test]
fn rename_snapshot_when_the_name_is_unusual_should_make_it_one_short_line() {
    // Arrange
    let (_computer, profiler, mut session) = session_with(&FakeHeapStep::small_heap());
    let id = take(&profiler, &mut session);
    let long = "\u{e4}".repeat(300);
    let cases = [
        ("before the import", "before the import".to_owned()),
        ("  two\r\nlines\t ", "two lines".to_owned()),
        ("", "two lines".to_owned()),
        (" \n ", "two lines".to_owned()),
        (&long, "\u{e4}".repeat(200)),
    ];

    for (name, expected) in cases {
        // Act
        let result = session.rename_snapshot(id, name);

        // Assert
        assert_eq!((result, session.snapshot(id).map(|snapshot| snapshot.name().to_owned())), (Ok(()), Some(expected)), "{name:?}");
    }
    assert_eq!(session.rename_snapshot(MemorySnapshotId::new(99), "a"), Err(MemorySessionError::UnknownSnapshot));
}

/// Covers MEMPROF-040 and MEMPROF-041: the older snapshot comes first, whichever is named first, and types with another name are others.
#[test]
fn compare_when_the_program_has_grown_should_show_the_growth_of_each_type() {
    // Arrange
    let (computer, profiler, mut session) = session_with(&FakeHeapStep::small_heap());
    let first = take(&profiler, &mut session);
    let told = |id, name: &str| ToldType {
        id: RuntimeTypeId::new(id),
        module_id: RuntimeModuleId::new(0x90),
        name: name.to_owned(),
        is_array: false,
        is_delegate: false,
        has_finalizer: false,
    };
    let reused = told(0x11, "Shop.Reused");
    computer.add_program(1, "Shop", FakeHeapRuntime::telling(&grown_heap(vec![reused])));
    let second = take(&profiler, &mut session);

    // Act
    session.compare(second, first).expect("both can be compared");
    FakeMemoryProfiler::settle(&profiler, &mut session);

    // Assert
    let comparison = session.comparison().expect("the comparison is there");
    assert_eq!((comparison.before(), comparison.after()), (first, second));
    let MemoryComparisonState::Finished(rows) = comparison.state() else { panic!("{:?}", comparison.state()) };
    let differences: Vec<_> = rows.iter().map(|row| (row.type_before, row.type_after, row.object_difference(), row.byte_difference())).collect();
    let [list, action, array] = [0, 1, 2].map(|number| Some(TypeNumber::new(number)));
    assert_eq!(differences, [(array, array, 1, 1_000), (None, action, 1, 24), (list, list, 0, 0), (action, None, -1, -24)]);
    session.clear_comparison();
    assert!(session.comparison().is_none());
}

/// Covers MEMPROF-041: a new comparison ends the one before.
#[test]
fn compare_when_another_comparison_goes_on_should_show_only_the_new_one() {
    // Arrange
    let (_computer, profiler, mut session) = session_with(&FakeHeapStep::small_heap());
    let ids = [take(&profiler, &mut session), take(&profiler, &mut session), take(&profiler, &mut session)];
    session.compare(ids[0], ids[1]).expect("both can be compared");

    // Act
    session.compare(ids[1], ids[2]).expect("both can be compared");
    FakeMemoryProfiler::settle(&profiler, &mut session);

    // Assert
    let comparison = session.comparison().expect("the comparison is there");
    assert_eq!((comparison.before(), comparison.after()), (ids[1], ids[2]));
    assert!(matches!(comparison.state(), MemoryComparisonState::Finished(rows) if rows.len() == 3), "{comparison:?}");
}

#[test]
fn compare_when_the_snapshots_cannot_be_compared_should_say_why() {
    // Arrange
    let (computer, profiler, mut session) = session_with(&FakeHeapStep::small_heap());
    let first = take(&profiler, &mut session);
    computer.add_program(1, "Shop", FakeHeapRuntime::refusing(5));
    let failed = take(&profiler, &mut session);
    let missing = MemorySnapshotId::new(99);

    // Act
    let results = [session.compare(first, first), session.compare(first, failed), session.compare(missing, first)];

    // Assert
    assert_eq!(results, [Err(MemorySessionError::SameSnapshot), Err(MemorySessionError::NotOpen), Err(MemorySessionError::UnknownSnapshot)]);
}
