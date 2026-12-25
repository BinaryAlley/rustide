//! Unit tests for [`HeapTelling`].

use std::time::Duration;

use tempfile::TempDir;

use crate::{
    HeapBlock, HeapPart, HeapSnapshotStage, ObjectAddress, ToldGeneration,
    drive_space::DriveSpace,
    fixtures::{FakeHeapStep, FakeHeapTrace, FakeTrace},
    heap_end::HeapEnd,
    heap_file_writer::HeapFileWriter,
    heap_snapshot_limits::HeapSnapshotLimits,
    heap_telling::HeapTelling,
    trace_end::TraceEnd,
    trace_object_reader::TraceObjectReader,
};

/// The name of the runtime's own provider of events.
const RUNTIME_PROVIDER: &str = "Microsoft-Windows-DotNETRuntime";

/// Lets a new telling take in all of `stream`, and returns it, or why it ended before, with the folder of its file.
fn take_all(stream: &[u8]) -> (Result<HeapTelling, HeapEnd>, TempDir) {
    let folder = tempfile::tempdir().expect("a folder for the file can be made");
    let path = folder.path().join("snapshot.heap");
    let limits = HeapSnapshotLimits::default();
    let space = DriveSpace::new(&path, &limits, Box::new(|_| Ok(u64::MAX)));
    let mut telling = HeapTelling::new(limits, HeapFileWriter::create(path, space).expect("the file can be made"));
    let mut rest = stream;
    let mut reader = TraceObjectReader::new(move |buffer: &mut [u8]| {
        let count = rest.len().min(buffer.len());
        let (now, later) = rest.split_at(count);
        buffer[..count].copy_from_slice(now);
        rest = later;
        if count == 0 { Err(TraceEnd::Closed) } else { Ok(count) }
    });
    let end = loop {
        let result = reader.next_object().map_err(HeapEnd::from).and_then(|object| telling.take(&object));
        if let Err(end) = result {
            break end;
        }
    };
    (if end == TraceEnd::Closed.into() { Ok(telling) } else { Err(end) }, folder)
}

/// Returns the stream of a runtime that tells `steps`.
fn stream_of(steps: &[FakeHeapStep]) -> Vec<u8> {
    FakeHeapTrace::new(8).with_steps(steps).into_bytes()
}

/// Covers MEMPROF-033: a runtime writes the events of each thread together, so those of another thread can arrive earlier than they happened.
#[test]
fn finish_when_other_threads_stop_and_resume_the_program_should_go_by_the_times() {
    // Arrange
    let own = || FakeHeapStep::OnThread(FakeHeapTrace::THREAD_ID);
    let resumed_early = [FakeHeapStep::OnThread(5), FakeHeapStep::At(950), FakeHeapStep::Resumed, own(), FakeHeapStep::At(300)];
    let resumed_before = [FakeHeapStep::OnThread(5), FakeHeapStep::At(210), FakeHeapStep::Resumed, own(), FakeHeapStep::At(300)];
    let stopped_later = [FakeHeapStep::OnThread(5), FakeHeapStep::At(250), FakeHeapStep::Suspending, own()];
    let is_start = |step: &FakeHeapStep| matches!(step, FakeHeapStep::CollectionStarted { .. });
    let is_resumed = |step: &FakeHeapStep| *step == FakeHeapStep::Resumed;
    let mut early = FakeHeapStep::small_heap_without(is_resumed);
    early.splice(6..6, resumed_early);
    let mut untold = FakeHeapStep::small_heap_without(is_resumed);
    untold.splice(6..6, resumed_before.clone());
    let cases = [
        ("the threads go on before the end was told", early, 950 - 100),
        ("they went on after an earlier collection", FakeHeapStep::small_heap_with(&resumed_before, FakeHeapStep::is_first_objects), 900 - 100),
        ("nobody tells that they go on, only that they did before", untold, 700 - 100),
        // The start itself has the time 200 again.
        ("somebody else stops them later", FakeHeapStep::small_heap_with(&[&stopped_later[..], &[FakeHeapStep::At(200)]].concat(), is_start), 900 - 200),
    ];

    for (case, steps, expected) in cases {
        // Act
        let (result, _folder) = take_all(&stream_of(&steps));

        // Assert
        let telling = result.unwrap_or_else(|end| panic!("case: {case}, {end:?}"));
        let heap = telling.finish().expect("the heap was told completely");
        assert_eq!(heap.standstill(), Duration::from_millis(expected), "case: {case}");
    }
}

/// Covers MEMPROF-053 and MEMPROF-110: a collection of the program itself tells no objects. Its types are named only then, while all else in it is no part of
/// the snapshot, and its numbers of blocks begin anew.
#[test]
fn finish_when_a_collection_before_told_something_should_have_only_its_types() {
    // Arrange
    let small_heap = FakeHeapStep::small_heap();
    let (types, others) = small_heap.into_iter().partition::<Vec<_>, _>(|step| matches!(step, FakeHeapStep::Types(_)));
    let roots = others.iter().filter(|step| matches!(step, FakeHeapStep::Roots(..))).cloned().collect::<Vec<_>>();
    let before = [&[FakeHeapStep::full_collection(1)], types.as_slice(), &roots, &[FakeHeapStep::CollectionEnded(1)]].concat();

    // Act
    let (result, _folder) = take_all(&stream_of(&[before, others].concat()));

    // Assert
    let heap = result.expect("the heap is told completely").finish().expect("the heap was told completely");
    let mut reader = heap.open().expect("the file can be read");
    let mut blocks = Vec::new();
    while let Some(block) = reader.next_block().expect("the file is whole") {
        blocks.push(block);
    }
    let count = |is_counted: fn(&HeapBlock) -> bool| blocks.iter().filter(|block| is_counted(block)).count();
    let counts = [count(|block| matches!(block, HeapBlock::Types(_))), count(|block| matches!(block, HeapBlock::Roots(_)))];
    assert_eq!((counts, heap.object_count()), ([1, 1], 3));
}

/// Covers MEMPROF-032: the program goes on after the collection, and what its runtime tells of later ones changes nothing.
#[test]
fn take_when_the_heap_was_told_should_ignore_what_follows() {
    // Arrange
    let stretch = ToldGeneration { part: HeapPart::Large, start: ObjectAddress::new(1), length: 1 };
    let later = [FakeHeapStep::full_collection(8), FakeHeapStep::Generation(stretch), FakeHeapStep::Objects(0, Vec::new()), FakeHeapStep::CollectionEnded(7)];
    let steps = [FakeHeapStep::small_heap(), later.to_vec()].concat();

    // Act
    let (result, _folder) = take_all(&stream_of(&steps));

    // Assert
    let telling = result.expect("the heap is told completely");
    assert!(telling.has_ended() && telling.has_resumed());
    let progress = telling.progress().expect("the snapshot has begun");
    assert_eq!((progress.stage, progress.object_count), (HeapSnapshotStage::Telling, 3));
    assert_eq!(telling.finish().expect("the heap was told completely").object_count(), 3);
}

#[test]
fn finish_when_the_heap_was_not_told_completely_should_fail_and_delete_the_file() {
    for steps in [Vec::new(), FakeHeapStep::unfinished_small_heap()] {
        // Arrange
        let (telling, folder) = take_all(&stream_of(&steps));

        // Act
        let result = telling.expect("nothing is wrong with the stream").finish();

        // Assert
        assert!(result.is_err(), "{result:?}");
        assert_eq!(folder.path().read_dir().expect("the folder can be read").count(), 0);
    }
}

/// Covers MEMPROF-110: the number of a kind can be given to another event later, and the first version of the start of a collection does not say enough.
#[test]
fn take_when_a_kind_is_described_anew_should_go_by_the_last_description() {
    // Arrange
    let start = FakeHeapTrace::new(8).with_steps(&[FakeHeapStep::full_collection(1)]).into_bytes();
    let descriptions = |event, version| FakeTrace::new(0, 1).with_kind(1, RUNTIME_PROVIDER, 1, 2).with_kind(1, RUNTIME_PROVIDER, event, version).into_bytes();

    // Act
    let (begun, _first_folder) = take_all(&start);
    let known = [descriptions(1, 2), descriptions(1, 0), descriptions(4, 2)].map(|stream| {
        let (telling, _folder) = take_all(&stream);
        telling.map(|telling| telling.kinds.len())
    });

    // Assert
    assert_eq!(begun.map(|telling| telling.progress().map(|progress| progress.stage)).expect("nothing is wrong"), Some(HeapSnapshotStage::Collecting));
    assert_eq!(known, [Ok(1), Ok(0), Ok(0)]);
}

/// Covers MEMPROF-124: descriptions take a limited amount of memory.
#[test]
fn take_when_too_many_kinds_are_described_should_be_unreadable() {
    // Arrange
    let stream_with = |count| (1..=count).fold(FakeTrace::new(0, 1), |trace, kind| trace.with_kind(kind, RUNTIME_PROVIDER, 18, 0)).into_bytes();

    // Act
    let results = [64, 65].map(|count| take_all(&stream_with(count)).0.map(|telling| telling.kinds.len()));

    // Assert
    assert!(matches!(results, [Ok(64), Err(HeapEnd::Stream(TraceEnd::Unreadable(_)))]), "{results:?}");
}
