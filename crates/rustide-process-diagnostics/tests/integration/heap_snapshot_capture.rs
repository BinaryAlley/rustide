//! Integration tests for [`HeapSnapshotCapture`], with a runtime that the tests control.

use std::{fs, path::PathBuf, time::Duration};

use rustide_process_diagnostics::{
    HeapBlock, HeapPart, HeapSnapshotCapture, HeapSnapshotError, HeapSnapshotEvent, HeapSnapshotGap, HeapSnapshotLimit, HeapSnapshotStage, ObjectAddress,
    ProcessDiagnosticsError, SessionClock, ToldGeneration, ToldHeap, ToldObject, ToldRoot, ToldRootKind, ToldType,
    fixtures::{DrivenHeapSnapshot, FakeHeapRequest, FakeHeapRuntime, FakeHeapStep, FakeHeapTrace},
};
use tempfile::TempDir;

/// The keywords for collections, types, the heap, a collection now and the names of types, and the one without which a runtime does not tell the stretches of
/// the generations (MEMPROF-110).
const SNAPSHOT_KEYWORDS: u64 = 0x198_0001 | 0x40_0000;

/// What the file and the numbers of a finished snapshot said, which are gone with it.
#[derive(Debug)]
pub(super) struct TakenHeap {
    /// How many objects it has.
    pub(super) object_count: u64,
    /// How long the program stood still.
    standstill: Duration,
    /// Everything in the file.
    pub(super) blocks: Vec<HeapBlock>,
}

/// Returns a folder for the file of a snapshot, and the path of that file, which does not exist.
#[expect(clippy::expect_used, reason = "a temporary folder that cannot be created must fail the test that needs it")]
pub(super) fn place() -> (TempDir, PathBuf) {
    let folder = tempfile::tempdir().expect("a folder for the snapshot can be made");
    let path = folder.path().join("snapshot.heap");
    (folder, path)
}

/// Takes a snapshot of the process of `runtime` up to its end, and returns what it has come to. When it is finished, all of its file is read, which has to have
/// as many objects and references as the snapshot says; when it has failed, no file may be left. A thread that panics brings no end, which fails here too.
#[expect(clippy::expect_used, clippy::panic_in_result_fn, reason = "a snapshot that breaks these rules must fail every test")]
pub(super) fn take(runtime: &FakeHeapRuntime) -> Result<TakenHeap, HeapSnapshotError> {
    let (_folder, path) = place();
    let (_capture, events) = runtime.start(&SessionClock::start(), path.clone());
    let outcome = DrivenHeapSnapshot::new(events).outcome().expect("every snapshot that nobody cancels has an end");
    assert_eq!(outcome.is_ok(), path.exists(), "a snapshot has a file and a failure has none: {outcome:?}");
    let heap = outcome?;
    let blocks = blocks(&heap);
    let graph = graph(&blocks);
    let reference_count = graph.iter().map(|(_, targets)| targets.len()).sum::<usize>();
    assert_eq!((usize::try_from(heap.object_count()), usize::try_from(heap.reference_count())), (Ok(graph.len()), Ok(reference_count)));
    Ok(TakenHeap { object_count: heap.object_count(), standstill: heap.standstill(), blocks })
}

/// Returns everything in the file of `heap`.
#[expect(clippy::expect_used, reason = "a file that cannot be read must fail the test that reads it")]
pub(super) fn blocks(heap: &ToldHeap) -> Vec<HeapBlock> {
    let mut reader = heap.open().expect("the file of a finished snapshot can be read");
    let mut blocks = Vec::new();
    while let Some(block) = reader.next_block().expect("the file of a finished snapshot is whole") {
        blocks.push(block);
    }
    blocks
}

/// Returns the objects in `blocks`, each with the addresses that it refers to. Every reference has to belong to an object.
pub(super) fn graph(blocks: &[HeapBlock]) -> Vec<(ToldObject, Vec<ObjectAddress>)> {
    let mut targets = blocks.iter().filter_map(|block| if let HeapBlock::References(targets) = block { Some(targets) } else { None }).flatten().copied();
    let objects = blocks.iter().filter_map(|block| if let HeapBlock::Objects(objects) = block { Some(objects) } else { None }).flatten().copied();
    let graph = objects.map(|object| (object, targets.by_ref().take(usize::try_from(object.reference_count).unwrap_or(usize::MAX)).collect())).collect();
    assert_eq!(targets.next(), None, "every reference belongs to an object");
    graph
}

/// Returns whether `runtime` was asked to stop the stream with the snapshot, for which this waits a very long time.
fn is_stopped(runtime: &FakeHeapRuntime) -> bool {
    let was_stopped = || runtime.snapshot_session().is_some_and(|(_, was_stopped)| was_stopped);
    runtime.requests_when(|_| was_stopped());
    was_stopped()
}
/// Covers MEMPROF-032, MEMPROF-110 and MEMPROF-111: a full collection and all that is needed is asked for, in the form in which the program waits for room.
#[test]
fn start_when_the_runtime_is_new_should_ask_it_to_collect_and_to_wait_for_room() {
    // Arrange
    let runtime = FakeHeapRuntime::telling(&FakeHeapStep::small_heap());

    // Act
    take(&runtime).expect("the heap is told completely");

    // Assert
    let requests = runtime.requests();
    let snapshots = requests.iter().filter(|request| request.is_for_snapshot()).collect::<Vec<_>>();
    let [FakeHeapRequest::Collect { command, buffer_megabytes, waits_for_room, describes_code, provider, keywords, level, .. }] = snapshots.as_slice() else {
        panic!("one snapshot is asked for once: {requests:?}");
    };
    assert_eq!((*command, *waits_for_room, *buffer_megabytes, *describes_code), (7, true, 1_024, false));
    assert_eq!(provider, "Microsoft-Windows-DotNETRuntime");
    assert_eq!(*keywords, SNAPSHOT_KEYWORDS);
    assert!(*level >= 4, "all of these events are informational, which is level 4: {level}");
}

/// Covers MEMPROF-111: a runtime before .NET 11 does not know the newest form.
#[test]
fn start_when_the_runtime_does_not_know_the_newest_form_should_ask_in_the_older_one() {
    // Arrange
    let runtime = FakeHeapRuntime::telling(&FakeHeapStep::small_heap()).of_older_version();

    // Act
    let result = take(&runtime);

    // Assert
    let requests = runtime.requests();
    let asked = requests.iter().filter_map(|request| match request {
        FakeHeapRequest::Collect { session, command, buffer_megabytes, describes_code, keywords, .. } if request.is_for_snapshot() => {
            assert_eq!((*buffer_megabytes, *describes_code, *keywords), (1_024, false, SNAPSHOT_KEYWORDS));
            Some((*command, session.is_some()))
        }
        FakeHeapRequest::Collect { .. } | FakeHeapRequest::Stop(_) | FakeHeapRequest::Nonsense(_) => None,
    });
    assert_eq!(asked.collect::<Vec<_>>(), [(7, false), (3, true)]);
    assert_eq!(result.expect("the heap is told completely").object_count, 3);
}

/// Covers MEMPROF-053 and MEMPROF-110: a runtime names a type only once for all that listen, and again after a stream was opened and closed.
#[test]
fn start_when_called_should_open_and_stop_a_short_stream_before_it_asks_for_the_snapshot() {
    // Arrange
    let runtime = FakeHeapRuntime::telling(&FakeHeapStep::small_heap());

    // Act
    take(&runtime).expect("the heap is told completely");

    // Assert
    let requests = runtime.requests();
    let snapshot = requests.iter().position(FakeHeapRequest::is_for_snapshot).expect("a snapshot is asked for");
    let earlier = &requests[..snapshot];
    let opened = earlier.iter().find_map(|request| if let FakeHeapRequest::Collect { session, .. } = request { *session } else { None });
    assert!(opened.is_some_and(|session| earlier.contains(&FakeHeapRequest::Stop(session))), "{requests:?}");
    assert!(!requests.iter().any(|request| matches!(request, FakeHeapRequest::Nonsense(_))), "{requests:?}");
}

/// Covers MEMPROF-110, MEMPROF-111 and MEMPROF-116: the file has everything that the runtime told, and which reference belongs to which object.
#[test]
fn open_when_the_heap_was_told_should_give_everything_that_the_runtime_told() {
    for address_length in [8, 4] {
        // Arrange
        let steps = FakeHeapStep::small_heap();
        let runtime = FakeHeapRuntime::sending(FakeHeapTrace::new(address_length).with_steps(&steps).into_bytes());

        // Act
        let read = take(&runtime).expect("the heap is told completely").blocks;

        // Assert
        let [first, second, third] = FakeHeapStep::small_heap_objects();
        let expected = [(first, vec![second.address, third.address]), (second, vec![third.address]), (third, Vec::new())];
        assert_eq!(graph(&read), expected, "addresses of {address_length} bytes");
        for step in steps {
            let told = match step {
                FakeHeapStep::Types(types) => HeapBlock::Types(types),
                FakeHeapStep::StaticFields(fields) => HeapBlock::StaticFields(fields),
                FakeHeapStep::Roots(_, roots) => HeapBlock::Roots(roots),
                FakeHeapStep::WeakPairs(_, pairs) => HeapBlock::WeakPairs(pairs),
                FakeHeapStep::Objects(_, objects) => HeapBlock::Objects(objects),
                FakeHeapStep::References(_, targets) => HeapBlock::References(targets),
                FakeHeapStep::Generation(told) => HeapBlock::Generation(told),
                FakeHeapStep::Suspending
                | FakeHeapStep::Resumed
                | FakeHeapStep::CollectionStarted { .. }
                | FakeHeapStep::CollectionEnded(_)
                | FakeHeapStep::Event(..)
                | FakeHeapStep::EventOfAnotherProvider(..)
                | FakeHeapStep::Lost(_)
                | FakeHeapStep::OnThread(_)
                | FakeHeapStep::NumberFrom(_)
                | FakeHeapStep::At(_)
                | FakeHeapStep::SequencePoint
                | FakeHeapStep::SequencePointWith(_)
                | FakeHeapStep::Settled
                | FakeHeapStep::EmptyPart(..) => continue,
            };
            assert!(read.contains(&told), "addresses of {address_length} bytes: {told:?} is not in {read:?}");
        }
    }
}

/// Covers MEMPROF-110: the stretches that the runtime tells before the objects are those from before the collection, which has moved the objects.
#[test]
fn open_when_generations_were_told_twice_should_give_those_after_the_collection() {
    // Arrange
    let part = |part, start| ToldGeneration { part, start: ObjectAddress::new(start), length: 0x1000 };
    let parts = [HeapPart::Generation0, HeapPart::Generation1, HeapPart::Generation2, HeapPart::Large, HeapPart::Pinned];
    let before = parts.map(|name| FakeHeapStep::Generation(part(name, 0x1_0000)));
    let after = parts.map(|name| part(name, 0x2000));
    let mut steps = FakeHeapStep::small_heap_with(&after.map(FakeHeapStep::Generation), FakeHeapStep::is_collection_end);
    steps.splice(4..4, before);

    // Act
    let read = take(&FakeHeapRuntime::telling(&steps)).expect("the heap is told completely").blocks;

    // Assert
    let told = read.iter().filter_map(|block| if let HeapBlock::Generation(told) = block { Some(*told) } else { None });
    assert_eq!(told.collect::<Vec<_>>(), after);
}

/// Covers MEMPROF-110: a newer runtime can have parts of the heap that nobody knows yet. The stretch stays, so that its objects are not taken for others.
#[test]
fn open_when_a_part_of_the_heap_is_unknown_should_give_it_with_its_number() {
    // Arrange
    let stretches = [HeapPart::Unknown(5), HeapPart::Large, HeapPart::Unknown(u8::MAX)].map(|part| ToldGeneration {
        part,
        start: ObjectAddress::new(0x3000),
        length: 0x1000,
    });
    let steps = FakeHeapStep::small_heap_with(&stretches.map(FakeHeapStep::Generation), FakeHeapStep::is_collection_end);

    // Act
    let read = take(&FakeHeapRuntime::telling(&steps)).expect("the heap is told completely").blocks;

    // Assert
    let told = read.iter().filter_map(|block| if let HeapBlock::Generation(told) = block { Some(*told) } else { None });
    assert_eq!(told.collect::<Vec<_>>(), stretches);
}

/// Covers MEMPROF-058: a runtime tells of local variables that hold nothing at the moment, which are no roots.
#[test]
fn open_when_a_local_variable_holds_nothing_should_leave_it_out() {
    // Arrange
    let root = |address| ToldRoot {
        object: ObjectAddress::new(address),
        kind: ToldRootKind::LocalVariable,
        is_pinning: false,
        is_weak: false,
        is_interior: false,
        is_counted: false,
        method: None,
    };
    let steps = FakeHeapStep::small_heap_with(&[FakeHeapStep::Roots(1, vec![root(0), root(0x3000), root(0)])], FakeHeapStep::is_collection_end);

    // Act
    let read = take(&FakeHeapRuntime::telling(&steps)).expect("the heap is told completely").blocks;

    // Assert
    let roots = read.iter().filter_map(|block| if let HeapBlock::Roots(roots) = block { Some(roots) } else { None }).flatten().collect::<Vec<_>>();
    assert_eq!(roots.last(), Some(&&root(0x3000)));
    assert!(roots.iter().all(|read_root| read_root.object.get() != 0), "{roots:?}");
}

/// Covers MEMPROF-053: an object whose type was never named is there all the same.
#[test]
fn open_when_the_runtime_did_not_name_a_type_should_give_its_objects() {
    // Arrange
    let runtime = FakeHeapRuntime::telling(&FakeHeapStep::small_heap_without(|step| matches!(step, FakeHeapStep::Types(_))));

    // Act
    let read = take(&runtime).expect("the heap is told completely").blocks;

    // Assert
    assert_eq!(graph(&read).iter().map(|(object, _)| *object).collect::<Vec<_>>(), FakeHeapStep::small_heap_objects());
}

/// Covers MEMPROF-110: only the collection that was asked for tells the heap. Others can come first, and other providers have events with the same numbers.
#[test]
fn start_when_other_collections_and_events_come_first_should_take_only_its_own() {
    // Arrange
    let other = |generation, reason, manner| FakeHeapStep::CollectionStarted { number: 1, generation, reason, manner };
    let nonsense = vec![0xEE; 40];
    let cases = [
        ("a young collection", vec![other(0, 0, 0), FakeHeapStep::CollectionEnded(1)]),
        ("one in the background", vec![other(2, 1, 1), FakeHeapStep::CollectionEnded(1)]),
        ("one that the program needed", vec![other(2, 0, 0), FakeHeapStep::CollectionEnded(1)]),
        ("one that the program asked for", vec![FakeHeapStep::full_collection(1), FakeHeapStep::CollectionEnded(1)]),
        ("one that goes on", vec![other(2, 0, 1)]),
        ("events of another provider", [1, 2, 15, 16, 18, 19].map(|event| FakeHeapStep::EventOfAnotherProvider(event, nonsense.clone())).to_vec()),
        ("an event that nobody knows", vec![FakeHeapStep::Event(FakeHeapStep::UNKNOWN_EVENT, nonsense)]),
    ];

    for (case, earlier) in cases {
        let steps = [earlier, FakeHeapStep::small_heap()].concat();

        // Act
        let result = take(&FakeHeapRuntime::telling(&steps));

        // Assert
        let heap = result.unwrap_or_else(|error| panic!("case: {case}, {error:?}"));
        assert_eq!(heap.object_count, 3, "case: {case}");
    }
}

/// Covers MEMPROF-036 and MEMPROF-111: each block that is missing makes the snapshot incomplete, and the error says what is missing.
#[test]
fn start_when_a_numbered_block_is_missing_should_say_which_kind() {
    // Arrange
    let objects = FakeHeapStep::small_heap_objects();
    let again = FakeHeapStep::small_heap_with(&[FakeHeapStep::Objects(0, vec![objects[0]])], |step| matches!(step, FakeHeapStep::Objects(1, _)));
    let cases = [
        ("the first objects", FakeHeapStep::small_heap_without(FakeHeapStep::is_first_objects), HeapSnapshotGap::ObjectBlocks),
        ("the same objects again", again, HeapSnapshotGap::ObjectBlocks),
        ("the first references", FakeHeapStep::small_heap_without(|step| matches!(step, FakeHeapStep::References(0, _))), HeapSnapshotGap::ReferenceBlocks),
        (
            "roots between two blocks",
            FakeHeapStep::small_heap_with(&[FakeHeapStep::Roots(2, Vec::new())], FakeHeapStep::is_collection_end),
            HeapSnapshotGap::RootBlocks,
        ),
        (
            "pairs between two blocks",
            FakeHeapStep::small_heap_with(&[FakeHeapStep::WeakPairs(2, Vec::new())], FakeHeapStep::is_collection_end),
            HeapSnapshotGap::WeakPairBlocks,
        ),
    ];

    for (case, steps, gap) in cases {
        let runtime = FakeHeapRuntime::telling(&steps);

        // Act
        let result = take(&runtime);

        // Assert
        assert_eq!(result.expect_err(case), HeapSnapshotError::Incomplete { gap }, "case: {case}");
        assert!(is_stopped(&runtime), "case: {case}");
    }
}

/// Covers MEMPROF-036: the last block of a kind has no number after it that would show that it is missing, so the references are counted.
#[test]
fn start_when_there_are_not_as_many_references_as_announced_should_say_how_many() {
    // Arrange
    let one_more = FakeHeapStep::References(2, vec![ObjectAddress::new(0x2000)]);
    let cases = [
        ("the last references are missing", FakeHeapStep::small_heap_without(|step| matches!(step, FakeHeapStep::References(1, _))), 3, 1),
        ("the last objects are missing", FakeHeapStep::small_heap_with(&[one_more], FakeHeapStep::is_collection_end), 3, 4),
    ];

    for (case, steps, announced, told) in cases {
        // Act
        let result = take(&FakeHeapRuntime::telling(&steps));

        // Assert
        let gap = HeapSnapshotGap::ReferenceCount { announced, told };
        assert_eq!(result.expect_err(case), HeapSnapshotError::Incomplete { gap }, "case: {case}");
    }
}

/// Covers MEMPROF-036: a runtime numbers the events of each thread also when it drops them.
#[test]
fn start_when_the_numbers_of_the_events_have_a_gap_should_say_so() {
    // Arrange
    let other_thread = |steps: &[FakeHeapStep]| [&[FakeHeapStep::OnThread(77)], steps, &[FakeHeapStep::OnThread(FakeHeapTrace::THREAD_ID)]].concat();
    let unknown = FakeHeapStep::Event(FakeHeapStep::UNKNOWN_EVENT, Vec::new());
    let on_other = other_thread(&[unknown.clone(), FakeHeapStep::Lost(3), unknown.clone()]);
    let last_on_other = other_thread(&[unknown, FakeHeapStep::Lost(1), FakeHeapStep::SequencePoint]);
    let only_lost = [FakeHeapStep::SequencePointWith(vec![(78, 5)])];
    let cases = [
        ("one between two events", FakeHeapStep::small_heap_with(&[FakeHeapStep::Lost(1)], FakeHeapStep::is_first_objects)),
        (
            "one between two blocks of the stream",
            FakeHeapStep::small_heap_with(&[FakeHeapStep::SequencePoint, FakeHeapStep::Lost(1)], FakeHeapStep::is_first_objects),
        ),
        ("the first ones", FakeHeapStep::small_heap_with(&[FakeHeapStep::Lost(2)], |step| matches!(step, FakeHeapStep::At(_)))),
        ("on another thread", FakeHeapStep::small_heap_with(&on_other, FakeHeapStep::is_first_objects)),
        ("the last one of another thread", FakeHeapStep::small_heap_with(&last_on_other, FakeHeapStep::is_collection_end)),
        ("all of a thread", FakeHeapStep::small_heap_with(&only_lost, FakeHeapStep::is_collection_end)),
    ];

    for (case, steps) in cases {
        // Act
        let result = take(&FakeHeapRuntime::telling(&steps));

        // Assert
        assert_eq!(result.expect_err(case), HeapSnapshotError::Incomplete { gap: HeapSnapshotGap::EventNumbers }, "case: {case}");
    }
}

/// Covers MEMPROF-036: what looks like a gap to a careless reader. The number of a thread that has ended is given to a new one, which counts from 1.
#[test]
fn start_when_a_thread_begins_anew_or_takes_turns_should_finish() {
    // Arrange
    let unknown = || FakeHeapStep::Event(FakeHeapStep::UNKNOWN_EVENT, Vec::new());
    let back = || FakeHeapStep::OnThread(FakeHeapTrace::THREAD_ID);
    let anew = [FakeHeapStep::OnThread(77), unknown(), unknown(), unknown(), FakeHeapStep::NumberFrom(1), unknown(), unknown(), back()];
    let turns = [FakeHeapStep::OnThread(77), unknown(), back(), unknown(), FakeHeapStep::OnThread(77), unknown(), back(), FakeHeapStep::SequencePoint];
    let behind = [FakeHeapStep::SequencePointWith(vec![(FakeHeapTrace::THREAD_ID, 1)])];
    let cases = [("a new thread", anew.as_slice()), ("two threads in turn", turns.as_slice()), ("a sequence point that is behind", behind.as_slice())];

    for (case, added) in cases {
        // Act
        let result = take(&FakeHeapRuntime::telling(&FakeHeapStep::small_heap_with(added, FakeHeapStep::is_first_objects)));

        // Assert
        assert_eq!(result.unwrap_or_else(|error| panic!("case: {case}, {error:?}")).object_count, 3, "case: {case}");
    }
}

/// Covers MEMPROF-036 and the program that ends while it tells its objects: without the end of the collection there is no snapshot.
#[test]
fn start_when_the_end_of_the_collection_is_not_told_should_say_so() {
    // Arrange
    let steps = FakeHeapStep::unfinished_small_heap();
    let stream = FakeHeapTrace::new(8).with_steps(&steps).into_bytes();
    let other_end = FakeHeapTrace::new(8).with_steps(&steps).with_steps(&[FakeHeapStep::CollectionEnded(99)]).into_bytes();
    let cases = [
        ("the connection is closed", stream.clone(), false),
        ("the stream ends", [stream.clone(), vec![1]].concat(), false),
        ("the program ends", stream, true),
        ("another collection ends", other_end, false),
    ];

    for (case, bytes, has_ended) in cases {
        let runtime = FakeHeapRuntime::closing_after(bytes);
        let (_folder, path) = place();
        let (_capture, events) = runtime.start(&SessionClock::start(), path.clone());
        if has_ended {
            runtime.requests_when(|requests| requests.iter().any(FakeHeapRequest::is_for_snapshot));
            runtime.end();
        }

        // Act
        let outcome = DrivenHeapSnapshot::new(events).outcome();

        // Assert
        let error = outcome.expect("nobody cancels the snapshot").expect_err(case);
        assert_eq!(error, HeapSnapshotError::Incomplete { gap: HeapSnapshotGap::CollectionEnd }, "case: {case}");
        assert!(!path.exists(), "case: {case}");
    }
}

/// Covers MEMPROF-033: the tile shows what goes on and how many objects have arrived.
#[test]
fn next_when_the_heap_is_told_should_give_a_progress_that_only_goes_forward() {
    // Arrange
    let steps = FakeHeapStep::unfinished_small_heap();
    let stream = FakeHeapTrace::new(8).with_steps(&steps).into_bytes();
    let (_folder, path) = place();
    let (_capture, events) = FakeHeapRuntime::sending(stream).start(&SessionClock::start(), path);
    let mut driven = DrivenHeapSnapshot::new(events);
    let mut progress = Vec::new();

    // Act
    while progress.last().is_none_or(|(_, object_count)| *object_count != 3) {
        let Some(HeapSnapshotEvent::Progressed(step)) = driven.next_event() else { panic!("the runtime goes on telling after {progress:?}") };
        progress.push((step.stage, step.object_count));
    }

    // Assert
    assert!(progress.is_sorted(), "{progress:?}");
    assert_eq!(progress.last(), Some(&(HeapSnapshotStage::Telling, 3)));
}

/// Covers MEMPROF-033: before the first object the program collects, which can take long by itself.
#[test]
fn next_when_the_collection_has_only_begun_should_say_that_it_collects() {
    // Arrange
    let steps = [FakeHeapStep::Suspending, FakeHeapStep::full_collection(1)];
    let (_folder, path) = place();
    let (_capture, events) = FakeHeapRuntime::telling(&steps).start(&SessionClock::start(), path);

    // Act
    let event = DrivenHeapSnapshot::new(events).next_event();

    // Assert
    let is_collecting = matches!(&event, Some(HeapSnapshotEvent::Progressed(step)) if step.stage == HeapSnapshotStage::Collecting && step.object_count == 0);
    assert!(is_collecting, "{event:?}");
}

/// Covers MEMPROF-116: nobody has to read the progress, and it does not pile up.
#[test]
fn next_when_nobody_has_read_for_long_should_give_only_the_newest_progress() {
    // Arrange
    let objects = |index| FakeHeapStep::Objects(index, vec![ToldObject { reference_count: 0, ..FakeHeapStep::small_heap_objects()[0] }; 100]);
    let begin = [FakeHeapStep::full_collection(1)];
    let many = (0..500).flat_map(|index| [objects(index), FakeHeapStep::SequencePoint]).collect::<Vec<_>>();
    let runtime = FakeHeapRuntime::telling(&[&begin[..], &many, &[FakeHeapStep::CollectionEnded(1)]].concat());
    let (_folder, path) = place();
    let (_capture, events) = runtime.start(&SessionClock::start(), path);
    runtime.requests_when(|_| runtime.snapshot_session().is_some_and(|(_, was_stopped)| was_stopped));

    // Act
    let (progress, outcome) = DrivenHeapSnapshot::new(events).read_rest();

    // Assert
    assert!(progress.len() <= 2, "{} steps waited", progress.len());
    assert_eq!(outcome.expect("nobody cancels the snapshot").expect("the heap is told completely").object_count(), 50_000);
}

/// Covers MEMPROF-033: the program stands still from when the runtime begins to stop its threads until they go on, not in earlier collections.
#[test]
fn standstill_when_the_heap_was_told_should_be_the_time_in_which_the_threads_stood_still() {
    // Arrange
    let earlier = [
        FakeHeapStep::At(10),
        FakeHeapStep::Suspending,
        FakeHeapStep::CollectionStarted { number: 1, generation: 0, reason: 0, manner: 0 },
        FakeHeapStep::CollectionEnded(1),
        FakeHeapStep::At(20),
        FakeHeapStep::Resumed,
    ];
    let steps = [&earlier[..], &FakeHeapStep::small_heap()].concat();

    // Act
    let standstill = take(&FakeHeapRuntime::telling(&steps)).expect("the heap is told completely").standstill;

    // Assert
    assert_eq!(standstill, Duration::from_millis(900 - 100));
}

/// Covers MEMPROF-032 and MEMPROF-110: the runtime is told to stop, because it would go on telling of each collection.
#[test]
fn start_when_the_heap_was_told_should_ask_the_runtime_to_stop() {
    // Arrange
    let runtime = FakeHeapRuntime::telling(&FakeHeapStep::small_heap());

    // Act
    take(&runtime).expect("the heap is told completely");

    // Assert
    assert!(is_stopped(&runtime));
    assert!(runtime.is_left_alone(), "no thread goes on");
}

/// Covers MEMPROF-035: whatever it waits for, a canceled snapshot ends without a result, a failure or a file.
#[test]
fn drop_when_the_snapshot_is_not_finished_should_end_it_without_a_file() {
    // Arrange
    let steps = FakeHeapStep::unfinished_small_heap();
    let cases = [
        ("nobody listens", FakeHeapRuntime::not_listening()),
        ("no answer", FakeHeapRuntime::silent()),
        ("no collection", FakeHeapRuntime::telling(&[])),
        ("half of the heap", FakeHeapRuntime::telling(&steps)),
    ];

    for (case, runtime) in cases {
        let clock = SessionClock::start();
        clock.pause();
        let (_folder, path) = place();
        let (capture, events) = runtime.start(&clock, path.clone());

        // Act
        drop(capture);

        // Assert
        let outcome = DrivenHeapSnapshot::new(events).outcome();
        assert!(outcome.is_none(), "case: {case}, {outcome:?}");
        assert!(runtime.is_left_alone(), "case: {case}");
        assert!(!path.exists(), "case: {case}");
    }
}

/// Covers MEMPROF-035: canceling ends it as dropping does, but leaves deleting a file that has just been finished to whoever drops the capture.
#[test]
fn cancel_when_the_heap_was_told_and_nobody_has_read_that_should_leave_the_file_to_the_drop() {
    // Arrange
    let runtime = FakeHeapRuntime::telling(&FakeHeapStep::small_heap());
    let (_folder, path) = place();
    let (capture, mut events) = runtime.start(&SessionClock::start(), path.clone());
    events.wait_until_gone();

    // Act
    capture.cancel();
    let was_there = path.exists();
    let next = events.next_blocking();
    drop(capture);

    // Assert
    assert!(was_there && next.is_none(), "{was_there} {next:?}");
    assert!(!path.exists());
}

/// Covers MEMPROF-035: the runtime is told to stop, so that the program does not wait for room that nobody makes.
#[test]
fn drop_when_the_runtime_tells_the_heap_should_ask_it_to_stop() {
    // Arrange
    let steps = FakeHeapStep::unfinished_small_heap();
    let runtime = FakeHeapRuntime::telling(&steps);
    let (_folder, path) = place();
    let (capture, events) = runtime.start(&SessionClock::start(), path.clone());
    let mut driven = DrivenHeapSnapshot::new(events);
    while !matches!(driven.next_event(), Some(HeapSnapshotEvent::Progressed(step)) if step.object_count == 3) {}

    // Act
    drop(capture);

    // Assert
    let outcome = driven.outcome();
    assert!(outcome.is_none(), "{outcome:?}");
    assert!(runtime.is_left_alone());
    assert!(is_stopped(&runtime));
    assert!(!path.exists());
}

/// Covers MEMPROF-035 and MEMPROF-038: nothing else deletes the file, also when nobody has read that the snapshot is finished.
#[test]
fn drop_when_the_snapshot_is_finished_should_delete_the_file_with_the_heap() {
    // Arrange
    let runtime = FakeHeapRuntime::telling(&FakeHeapStep::small_heap());
    let (folder, path) = place();
    let (capture, events) = runtime.start(&SessionClock::start(), path.clone());
    let heap = DrivenHeapSnapshot::new(events).outcome().expect("nobody cancels the snapshot").expect("the heap is told completely");
    let unread_path = folder.path().join("unread.heap");
    let (unread_capture, unread_events) = runtime.start(&SessionClock::start(), unread_path.clone());
    let is_second_stopped = |requests: &[FakeHeapRequest]| {
        requests.iter().filter(|request| request.is_for_snapshot()).count() == 2 && runtime.snapshot_session().is_some_and(|(_, was_stopped)| was_stopped)
    };
    runtime.requests_when(is_second_stopped);

    // Act
    drop(capture);
    let was_there = path.exists();
    assert_eq!(heap.path(), path);
    drop(heap);
    drop((unread_capture, unread_events));

    // Assert
    assert!(was_there, "a finished snapshot does not need its capture");
    assert!(!path.exists());
    assert!(runtime.is_left_alone());
    assert!(!unread_path.exists());
}

/// Covers MEMPROF-039: a runtime that does not begin in time has failed, and the error says how.
#[test]
fn start_when_the_runtime_does_not_begin_in_time_should_say_why() {
    // Arrange
    let limit = Duration::from_millis(50);
    let runtime = |error| HeapSnapshotError::Runtime { error };
    let cases = [
        (FakeHeapRuntime::not_listening(), runtime(ProcessDiagnosticsError::NoRuntime { limit })),
        (FakeHeapRuntime::silent(), runtime(ProcessDiagnosticsError::NoAnswer { limit })),
        // The first collection is not the one that was asked for.
        (
            FakeHeapRuntime::telling(&[FakeHeapStep::CollectionStarted { number: 1, generation: 0, reason: 0, manner: 0 }]),
            HeapSnapshotError::NotBegun { limit },
        ),
    ];

    for (process, expected) in cases {
        // Act
        let result = take(&process.with_begin_limit(limit));

        // Assert
        let error = result.expect_err("the runtime never begins");
        // On a busy computer the time can be over before the last of these runtimes has answered.
        let is_late_answer = matches!(expected, HeapSnapshotError::NotBegun { .. }) && error == runtime(ProcessDiagnosticsError::NoAnswer { limit });
        assert!(error == expected || is_late_answer, "{error:?} in the place of {expected:?}");
    }
}

/// Covers MEMPROF-039: a runtime that has begun and sends no more has failed, and is asked to stop.
#[test]
fn start_when_the_runtime_falls_silent_should_say_so() {
    // Arrange
    let steps = FakeHeapStep::unfinished_small_heap();
    let limit = Duration::from_millis(50);
    let runtime = FakeHeapRuntime::telling(&steps).with_silence_limit(limit);

    // Act
    let result = take(&runtime);

    // Assert
    assert_eq!(result.expect_err("the runtime never goes on"), HeapSnapshotError::Silent { limit });
    assert!(is_stopped(&runtime));
}

/// Covers MEMPROF-037 and MEMPROF-039: a program that is paused cannot answer, which is no failure.
#[test]
fn start_when_the_program_is_paused_should_not_count_the_pause_against_the_runtime() {
    // Arrange
    let clock = SessionClock::start();
    clock.pause();
    let limit = Duration::from_millis(1);
    let runtime = FakeHeapRuntime::telling(&FakeHeapStep::small_heap()).not_ready_for(50).with_begin_limit(limit).with_silence_limit(limit);
    let (_folder, path) = place();

    // Act
    let (_capture, events) = runtime.start(&clock, path);

    // Assert
    let heap = DrivenHeapSnapshot::new(events).outcome().expect("nobody cancels the snapshot").expect("the heap is told completely");
    assert_eq!(heap.object_count(), 3);
}

/// Covers MEMPROF-039 and MEMPROF-111: only the refusal that means an unknown form leads to the older one.
#[test]
fn start_when_the_runtime_refuses_should_report_its_code() {
    // Arrange
    let code = 0x8013_1387;
    let runtime = FakeHeapRuntime::refusing(code);

    // Act
    let result = take(&runtime);

    // Assert
    let expected = HeapSnapshotError::Runtime { error: ProcessDiagnosticsError::RuntimeRefused { code } };
    assert_eq!(result.expect_err("the runtime refuses"), expected);
    assert_eq!(runtime.requests().iter().filter(|request| request.is_for_snapshot()).count(), 1);
}

/// Covers MEMPROF-116: without a place for the file the program is left alone, and a file that is there already stays as it is.
#[test]
fn start_when_the_file_cannot_be_made_should_not_disturb_the_program() {
    // Arrange
    let (folder, taken) = place();
    fs::write(&taken, "something else").expect("the file can be written");
    let cases = [("the file is there already", taken.clone()), ("the folder is missing", folder.path().join("missing").join("snapshot.heap"))];

    for (case, path) in cases {
        let runtime = FakeHeapRuntime::telling(&FakeHeapStep::small_heap());

        // Act
        let (_capture, events) = runtime.start(&SessionClock::start(), path);

        // Assert
        let error = DrivenHeapSnapshot::new(events).outcome().expect("nobody cancels the snapshot").expect_err(case);
        assert!(matches!(&error, HeapSnapshotError::FileFailed { reason } if !reason.is_empty()), "case: {case}, {error:?}");
        assert_eq!(runtime.requests(), [], "case: {case}");
    }
    assert_eq!(fs::read_to_string(&taken).expect("the file is still there"), "something else");
}

/// Covers MEMPROF-124.
#[test]
fn maximum_when_called_should_be_the_limit_of_the_specification() {
    // Arrange
    let cases = [
        (HeapSnapshotLimit::Objects, 1_000_000_000),
        (HeapSnapshotLimit::References, 4_000_000_000),
        (HeapSnapshotLimit::Types, 1_000_000),
        (HeapSnapshotLimit::BlockSize, 4 * 1024 * 1024),
    ];

    for (limit, expected) in cases {
        // Act
        let maximum = limit.maximum();

        // Assert
        assert_eq!(maximum, expected, "{limit:?}");
    }
}

/// Covers MEMPROF-036, MEMPROF-039 and MEMPROF-124: the line in the tile says which rule or limit it was.
#[test]
fn to_string_when_called_should_differ_for_every_rule_and_limit() {
    // Arrange
    let gaps = [
        HeapSnapshotGap::ObjectBlocks,
        HeapSnapshotGap::ReferenceBlocks,
        HeapSnapshotGap::RootBlocks,
        HeapSnapshotGap::WeakPairBlocks,
        HeapSnapshotGap::ReferenceCount { announced: 3, told: 1 },
        HeapSnapshotGap::EventNumbers,
        HeapSnapshotGap::CollectionEnd,
    ];
    let limits = [HeapSnapshotLimit::Objects, HeapSnapshotLimit::References, HeapSnapshotLimit::Types, HeapSnapshotLimit::BlockSize];
    let limit = Duration::from_secs(30);
    let errors = gaps
        .map(|gap| HeapSnapshotError::Incomplete { gap })
        .into_iter()
        .chain(limits.map(|passed| HeapSnapshotError::LimitExceeded { limit: passed }))
        .chain([HeapSnapshotError::NotBegun { limit }, HeapSnapshotError::Silent { limit }])
        .collect::<Vec<_>>();

    // Act
    let mut messages = errors.iter().map(ToString::to_string).collect::<Vec<_>>();

    // Assert
    assert!(messages.iter().all(|message| !message.is_empty()));
    messages.sort();
    messages.dedup();
    assert_eq!(messages.len(), errors.len(), "{messages:?}");
}

/// Covers MEMPROF-124: at each limit the snapshot is still taken.
#[test]
fn start_when_the_heap_is_as_large_as_it_may_be_should_finish() {
    // Arrange
    let runtime = FakeHeapRuntime::telling(&FakeHeapStep::small_heap())
        .with_maximum(HeapSnapshotLimit::Objects, 3)
        .with_maximum(HeapSnapshotLimit::References, 3)
        .with_maximum(HeapSnapshotLimit::Types, 4);

    // Act
    let result = take(&runtime);

    // Assert
    assert_eq!(result.expect("no limit is passed").object_count, 3);
}

/// Covers MEMPROF-124: a name that is too long is cut between two characters and says so, and the heap is told all the same.
#[test]
fn open_when_a_name_is_very_long_should_cut_it() {
    // Arrange
    assert_eq!(ToldType::MAXIMUM_NAME_LENGTH, 4_096);
    let cut = |character: &str| character.repeat(4_095) + "…";
    let cases = [
        ("as long as it may be", "x".repeat(4_096), "x".repeat(4_096)),
        ("one character more", "x".repeat(4_097), cut("x")),
        ("as long as it may be, in characters that are two units each", "\u{1F980}".repeat(4_096), "\u{1F980}".repeat(4_096)),
        ("one more of those", "\u{1F980}".repeat(4_097), cut("\u{1F980}")),
        ("much longer", "\u{DF}".repeat(100_000), cut("\u{DF}")),
    ];

    for (case, name, expected) in cases {
        let mut steps = FakeHeapStep::small_heap();
        for step in &mut steps {
            if let FakeHeapStep::Types(types) = step {
                types[0].name.clone_from(&name);
            } else if let FakeHeapStep::StaticFields(fields) = step {
                fields[0].name.clone_from(&name);
            }
        }

        // Act
        let result = take(&FakeHeapRuntime::telling(&steps));

        // Assert
        let read = result.unwrap_or_else(|error| panic!("case: {case}, {error:?}")).blocks;
        let types = read.iter().find_map(|block| if let HeapBlock::Types(types) = block { Some(types) } else { None }).expect("the types were told");
        let fields = read.iter().find_map(|block| if let HeapBlock::StaticFields(fields) = block { Some(fields) } else { None }).expect("the fields were told");
        assert!(types[0].name == expected, "case: {case}, {} characters", types[0].name.chars().count());
        assert!(fields[0].name == expected, "case: {case}, {} characters", fields[0].name.chars().count());
        assert_eq!((types.len(), fields.len(), types[1].name.as_str(), fields[1].is_of_thread), (4, 2, "System.Action", true), "case: {case}");
    }
}

/// Covers MEMPROF-107: a drive that is almost full is not filled further, and the program is not disturbed for it.
#[test]
fn start_when_too_little_space_is_free_should_not_disturb_the_program() {
    // Arrange
    let runtime = FakeHeapRuntime::telling(&FakeHeapStep::small_heap()).with_free_space([HeapSnapshotCapture::MINIMUM_FREE_SPACE - 1]);

    // Act
    let result = take(&runtime);

    // Assert
    let error = result.expect_err("the drive is almost full");
    assert!(matches!(&error, HeapSnapshotError::FileFailed { reason } if reason.contains("free")), "{error:?}");
    assert_eq!(runtime.requests(), []);
}

/// Covers MEMPROF-107: other programs fill the drive too while the events arrive, and the runtime is told to stop then.
#[test]
fn start_when_the_drive_fills_up_meanwhile_should_end_the_snapshot() {
    // Arrange
    let minimum = HeapSnapshotCapture::MINIMUM_FREE_SPACE;
    let runtime = FakeHeapRuntime::telling(&FakeHeapStep::small_heap()).with_free_space_interval(1).with_free_space([minimum, minimum, minimum - 1]);

    // Act
    let result = take(&runtime);

    // Assert
    let error = result.expect_err("the drive fills up");
    assert!(matches!(&error, HeapSnapshotError::FileFailed { reason } if reason.contains("free")), "{error:?}");
    assert!(is_stopped(&runtime));
}

/// Covers MEMPROF-107: the limit itself is enough, and the drive is asked again only after each 64 MB, because the program stands still meanwhile.
#[test]
fn start_when_just_enough_space_is_free_should_finish() {
    // Arrange
    let minimum = HeapSnapshotCapture::MINIMUM_FREE_SPACE;
    let small_heap = || FakeHeapRuntime::telling(&FakeHeapStep::small_heap());
    let cases = [
        ("the limit at each time", small_heap().with_free_space_interval(1).with_free_space([minimum])),
        ("less, but nobody asks so soon", small_heap().with_free_space([minimum, 0])),
    ];
    assert_eq!((minimum, HeapSnapshotCapture::FREE_SPACE_INTERVAL), (1_024 * 1_024 * 1_024, 64 * 1_024 * 1_024));

    for (case, runtime) in cases {
        // Act
        let result = take(&runtime);

        // Assert
        assert_eq!(result.unwrap_or_else(|error| panic!("case: {case}, {error:?}")).object_count, 3, "case: {case}");
    }
}

/// Covers MEMPROF-010 and MEMPROF-039: a process that has ended already has no runtime.
#[test]
fn start_when_there_is_no_such_process_should_fail_and_leave_no_file() {
    // Arrange
    let (_folder, path) = place();

    // Act
    let (_capture, events) = HeapSnapshotCapture::start(u32::MAX, &SessionClock::start(), path.clone());

    // Assert
    let outcome = DrivenHeapSnapshot::new(events).outcome().expect("nobody cancels the snapshot");
    assert!(matches!(outcome, Err(HeapSnapshotError::Runtime { .. } | HeapSnapshotError::Incomplete { .. })), "{outcome:?}");
    assert!(!path.exists());
}

/// Covers MEMPROF-035: whoever has canceled learns when nothing is left of the snapshot, without looking for it again and again.
#[test]
fn wait_until_gone_when_the_snapshot_was_canceled_should_return_when_no_file_and_no_thread_is_left() {
    // Arrange
    let runtime = FakeHeapRuntime::telling(&FakeHeapStep::unfinished_small_heap());
    let (_folder, path) = place();
    let (capture, mut events) = runtime.start(&SessionClock::start(), path.clone());
    let first = events.next_blocking();
    drop(capture);
    let after_cancel = events.next_blocking();

    // Act
    events.wait_until_gone();

    // Assert
    assert!(matches!(first, Some(HeapSnapshotEvent::Progressed(_))), "{first:?}");
    assert!(after_cancel.is_none(), "{after_cancel:?}");
    assert!(!path.exists());
    assert!(runtime.is_left_alone() && is_stopped(&runtime));
}

/// Covers MEMPROF-033: a thread that has nothing else to do reads the same events as somebody who polls for them.
#[test]
fn next_blocking_when_the_heap_is_told_should_give_progress_and_one_end() {
    // Arrange
    let runtime = FakeHeapRuntime::telling(&FakeHeapStep::small_heap());
    let (_folder, path) = place();
    let (_capture, mut events) = runtime.start(&SessionClock::start(), path);
    let mut told = Vec::new();

    // Act
    while let Some(event) = events.next_blocking() {
        told.push(event);
    }

    // Assert
    let end = told.pop();
    assert!(matches!(end, Some(HeapSnapshotEvent::Finished(_))), "{end:?}");
    assert!(told.iter().all(|event| matches!(event, HeapSnapshotEvent::Progressed(_))), "{told:?}");
}
