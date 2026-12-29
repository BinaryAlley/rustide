//! Integration tests for comparing two snapshots of a [`rustide_workspace::MemorySession`] object by object.

use std::{sync::Arc, time::Duration};

use rustide_heap_snapshot::{AnalysisProgress, ObjectChange, TypeNumber, TypeTotal};
use rustide_process_diagnostics::{
    HeapPart, ObjectAddress, RuntimeTypeId, SessionClock, SurvivalError, SurvivalEvent, SurvivedCollection, SurvivedStretch, ToldGeneration, ToldObject,
    fixtures::{FakeHeapRuntime, FakeHeapStep},
};
use rustide_workspace::{
    ChangedObjects, MemoryProfiler, MemoryQueryError, MemorySession, MemorySnapshotId, ObjectSums, UnfollowedError, WantedSet, fixtures::FakeMemoryProfiler,
};

use super::memory_session::{heap_of, take};

/// The number of the only program.
const PROCESS_ID: u32 = 1;
/// The type of the lists of the small heap, which has the number 0 in every snapshot here.
const LIST: u64 = 0x10;
/// The type of its delegates, which has the number 1.
const ACTION: u64 = 0x11;
/// The type of its arrays, which has the number 2.
const ARRAY: u64 = 0x12;

/// The stretches of the heap in every snapshot here: young objects and large ones.
const HEAP: [(HeapPart, u64, u64); 2] = [(HeapPart::Generation0, 0x1000, 0x2000), (HeapPart::Large, 0x10_0000, 0x1_0000)];

/// The objects of the first snapshot, each with its address, type and size.
pub(crate) const FIRST: [(u64, u64, u64); 3] = [(0x2000, LIST, 32), (0x2020, ACTION, 24), (0x10_0000, ARRAY, 1_000)];
/// The objects of the second one: the list has moved, there is another delegate, and the array is where it was.
pub(crate) const SECOND: [(u64, u64, u64); 3] = [(0x1000, LIST, 32), (0x1020, ACTION, 24), (0x10_0000, ARRAY, 1_000)];

/// Returns what a runtime tells for a snapshot with the collection `number` that finds `objects`.
fn snapshot_steps(number: u32, objects: &[(u64, u64, u64)]) -> Vec<FakeHeapStep> {
    let types = FakeHeapStep::small_heap().into_iter().filter(|step| matches!(step, FakeHeapStep::Types(_)));
    let told = objects.iter().map(|(address, type_id, size)| ToldObject {
        address: ObjectAddress::new(*address),
        size: *size,
        type_id: RuntimeTypeId::new(*type_id),
        reference_count: 0,
    });
    let stretches = HEAP.map(|(part, start, length)| FakeHeapStep::stretch(part, start, length));
    let mut steps = vec![FakeHeapStep::At(100), FakeHeapStep::Suspending, FakeHeapStep::At(200), FakeHeapStep::full_collection(number)];
    steps.extend(types);
    steps.push(FakeHeapStep::Objects(0, told.collect()));
    steps.extend(stretches);
    steps.extend([FakeHeapStep::At(700), FakeHeapStep::CollectionEnded(number), FakeHeapStep::At(900), FakeHeapStep::Resumed, FakeHeapStep::SequencePoint]);
    steps
}

/// Returns what a runtime tells of the collection `number` of the whole heap, which has left `survivors`, each with its old start, new start and length.
fn collected(number: u32, survivors: &[(u64, u64, u64)]) -> SurvivalEvent {
    let address = ObjectAddress::new;
    SurvivalEvent::Collected(SurvivedCollection {
        number,
        collected: HEAP.map(|(part, start, length)| ToldGeneration { part, start: address(start), length }).to_vec(),
        survivors: survivors.iter().map(|(from, to, length)| SurvivedStretch { from: address(*from), to: address(*to), length: *length }).collect(),
    })
}

/// The collections up to that of the first snapshot.
pub(crate) fn before_first() -> Vec<SurvivalEvent> {
    vec![collected(6, &[]), collected(7, &[(0x2000, 0x2000, 56), (0x10_0000, 0x10_0000, 1_000)])]
}

/// The collections from the first snapshot to the second one.
pub(crate) fn before_second() -> Vec<SurvivalEvent> {
    let large = (0x10_0000, 0x10_0000, 1_000);
    vec![collected(8, &[(0x2000, 0x1800, 32), large]), collected(9, &[(0x1800, 0x1000, 32), (0x2800, 0x1020, 24), large])]
}

/// Starts a session on `computer` that follows objects if `follows_objects` holds.
pub(crate) fn begin(computer: &FakeMemoryProfiler, follows_objects: bool) -> (MemoryProfiler, MemorySession) {
    let program = computer.add_program(PROCESS_ID, "Shop", FakeHeapRuntime::telling(&[]));
    let profiler = computer.start();
    profiler.set_follows_objects(follows_objects);
    let session = profiler.begin_session(program, &SessionClock::start());
    (profiler, session)
}

/// Takes a snapshot with the collection `number` that finds `objects`, while the runtime tells `events` of its collections.
pub(crate) fn take_with(
    computer: &FakeMemoryProfiler,
    (profiler, session): (&MemoryProfiler, &mut MemorySession),
    (number, objects): (u32, &[(u64, u64, u64)]),
    events: Vec<SurvivalEvent>,
) -> MemorySnapshotId {
    computer.add_program(PROCESS_ID, "Shop", FakeHeapRuntime::telling(&snapshot_steps(number, objects)));
    computer.tell_survival_at_next_snapshot(events);
    take(profiler, session)
}

/// Compares the two snapshots, and returns the sums or why there are none.
#[expect(clippy::unwrap_in_result, reason = "What fails here is no part of what the tests look at, and a test cannot go on without it.")]
#[expect(clippy::expect_used, reason = "A test cannot go on without it.")]
fn compare(profiler: &MemoryProfiler, session: &mut MemorySession, ids: [MemorySnapshotId; 2]) -> Result<ObjectSums, UnfollowedError> {
    session.compare(ids[0], ids[1]).expect("both can be compared");
    FakeMemoryProfiler::settle(profiler, session);
    let comparison = session.comparison().expect("the comparison is there");
    let objects = comparison.objects().expect("the comparison is finished").map(drop).map_err(Clone::clone);
    objects.map(|()| comparison.object_sums().expect("the objects are known"))
}

/// Covers MEMPROF-043 and MEMPROF-044: a delegate that is gone and one that has come are told apart, although by type nothing has changed.
#[test]
fn compare_when_the_objects_were_followed_should_tell_surviving_new_and_dead_ones() {
    // Arrange
    let computer = FakeMemoryProfiler::new();
    let (profiler, mut session) = begin(&computer, true);
    let first = take_with(&computer, (&profiler, &mut session), (7, &FIRST), before_first());
    let second = take_with(&computer, (&profiler, &mut session), (9, &SECOND), before_second());

    // Act
    let sums = compare(&profiler, &mut session, [first, second]);

    // Assert
    assert_eq!(sums, Ok(ObjectSums { survived: 1_032, new: 24, dead: 24 }));
    assert_eq!(computer.survival_watch_count(), 1, "one stream does for all snapshots");
    let objects = session.comparison().and_then(|comparison| comparison.objects()?.ok().cloned()).expect("the objects are known");
    let cases = [
        (first, ObjectChange::Surviving, None, 2),
        (first, ObjectChange::Dead, None, 1),
        (first, ObjectChange::New, None, 0),
        (second, ObjectChange::Surviving, None, 2),
        (second, ObjectChange::New, Some(1), 1),
        (second, ObjectChange::New, Some(0), 0),
        (second, ObjectChange::Dead, None, 0),
    ];
    for (id, change, kind, expected) in cases {
        let changed = ChangedObjects { comparison: Arc::clone(&objects), change, is_newer: id == second, kind: kind.map(TypeNumber::new) };
        let chosen = heap_of(&session, id).choose(&WantedSet::Changed(changed), &AnalysisProgress::default());
        assert_eq!(chosen.map(|chosen| chosen.total.object_count), Ok::<_, MemoryQueryError>(expected), "{change:?} of {kind:?} in {id:?}");
    }
}

/// Covers MEMPROF-044: without the setting nothing is asked of the runtime, and the comparison by type says why it is all there is.
#[test]
fn compare_when_nobody_wants_objects_to_be_followed_should_say_so() {
    // Arrange
    let computer = FakeMemoryProfiler::new();
    let (profiler, mut session) = begin(&computer, false);
    let first = take_with(&computer, (&profiler, &mut session), (7, &FIRST), before_first());
    let second = take_with(&computer, (&profiler, &mut session), (9, &SECOND), before_second());

    // Act
    let sums = compare(&profiler, &mut session, [first, second]);

    // Assert
    assert_eq!((sums, computer.survival_watch_count()), (Err(UnfollowedError::Off), 0));
}

/// Covers MEMPROF-044: whatever is not known leaves the comparison by type with the reason, and never a wrong number.
#[test]
fn compare_when_something_about_a_collection_is_not_known_should_say_why() {
    let lost = || SurvivalEvent::Ended(SurvivalError::EventsLost);
    let wrong_place = vec![collected(8, &[]), collected(9, &[])];
    let elsewhere = vec![collected(9, &[(0x2000, 0x1400, 32)])];
    let twice = vec![collected(9, &[(0x2000, 0x1000, 128), (0x2020, 0x1000, 128)])];
    let cases = [
        ("events were lost", [before_second(), vec![lost()]].concat(), Err("Survival")),
        ("events were lost before the first collection", vec![lost()], Err("Survival")),
        ("the collection of the snapshot was never told", vec![collected(8, &[])], Err("Untold")),
        ("a survivor is not there", elsewhere, Err("Analysis")),
        ("two survivors are at one place", twice, Err("Analysis")),
        ("nothing has survived", wrong_place, Ok(ObjectSums { survived: 0, new: 1_056, dead: 1_056 })),
    ];

    for (case, events, expected) in cases {
        // Arrange
        let computer = FakeMemoryProfiler::new();
        computer.set_survival_limit(Duration::from_millis(500));
        let (profiler, mut session) = begin(&computer, true);
        let first = take_with(&computer, (&profiler, &mut session), (7, &FIRST), before_first());
        let second = take_with(&computer, (&profiler, &mut session), (9, &SECOND), events);

        // Act
        let sums = compare(&profiler, &mut session, [first, second]);

        // Assert
        match expected {
            Err(name) => assert!(matches!(&sums, Err(error) if format!("{error:?}").starts_with(name)), "case: {case}, {sums:?}"),
            Ok(known) => assert_eq!(sums, Ok(known), "case: {case}"),
        }
        let types = session.comparison().map(|comparison| format!("{:?}", comparison.state()));
        assert!(types.is_some_and(|state| state.starts_with("Finished")), "case: {case}: the types are compared all the same");
    }
}

/// Covers MEMPROF-044: after something was lost the next snapshot begins anew, and a snapshot between two others can go.
#[test]
fn compare_when_a_later_snapshot_begins_anew_should_know_the_objects_again() {
    // Arrange
    let computer = FakeMemoryProfiler::new();
    computer.set_survival_limit(Duration::from_millis(500));
    let (profiler, mut session) = begin(&computer, true);
    let lost = vec![SurvivalEvent::Ended(SurvivalError::EventsLost)];
    let first = take_with(&computer, (&profiler, &mut session), (3, &FIRST), lost);
    let second = take_with(&computer, (&profiler, &mut session), (7, &FIRST), before_first());
    let third = take_with(&computer, (&profiler, &mut session), (9, &SECOND), before_second());
    let staying = [(0x1000, 0x1000, 56), (0x10_0000, 0x10_0000, 1_000)];
    let fourth = take_with(&computer, (&profiler, &mut session), (10, &SECOND), vec![collected(10, &staying)]);
    assert!(session.delete_snapshot(third));

    // Act
    let (over_the_gap, over_the_deleted) = (compare(&profiler, &mut session, [first, second]), compare(&profiler, &mut session, [fourth, second]));

    // Assert
    assert!(matches!(over_the_gap, Err(UnfollowedError::Survival { .. })), "{over_the_gap:?}");
    assert_eq!(over_the_deleted, Ok(ObjectSums { survived: 1_032, new: 24, dead: 24 }));
    assert_eq!(computer.survival_watch_count(), 2);
}

/// Covers MEMPROF-044: switching the setting off ends the listening, and what was followed before stays known.
#[test]
fn compare_when_the_setting_is_switched_off_should_know_only_the_snapshots_before() {
    // Arrange
    let computer = FakeMemoryProfiler::new();
    let (profiler, mut session) = begin(&computer, true);
    let first = take_with(&computer, (&profiler, &mut session), (7, &FIRST), before_first());
    let second = take_with(&computer, (&profiler, &mut session), (9, &SECOND), before_second());
    profiler.set_follows_objects(false);
    let third = take_with(&computer, (&profiler, &mut session), (10, &SECOND), Vec::new());

    // Act
    let (before, after) = (compare(&profiler, &mut session, [first, second]), compare(&profiler, &mut session, [second, third]));

    // Assert
    assert!(before.is_ok(), "{before:?}");
    assert_eq!(after, Err(UnfollowedError::Off));
}

/// Covers MEMPROF-045: a snapshot from a file is compared by type, although the session follows its own objects.
#[test]
fn compare_when_a_snapshot_comes_from_a_file_should_say_so() {
    // Arrange
    let computer = FakeMemoryProfiler::new();
    let (profiler, mut session) = begin(&computer, true);
    let first = take_with(&computer, (&profiler, &mut session), (7, &FIRST), before_first());
    let path = computer.temporary_folder().join("saved.rtsnapshot");
    let copy = session.copy_for_file(first).expect("the snapshot is complete");
    profiler.save_snapshot(&copy, &path, &|| Ok(()), &AnalysisProgress::default()).expect("the file can be written");
    let opened = session.add_opened(profiler.open_snapshot(&path, &AnalysisProgress::default()).expect("the file can be read"));

    // Act
    let sums = compare(&profiler, &mut session, [first, opened]);

    // Assert
    assert_eq!(sums, Err(UnfollowedError::FromFile));
    assert_eq!(heap_of(&session, opened).total(), TypeTotal { object_count: 3, bytes: 1_056 });
}
