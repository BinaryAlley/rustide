//! Unit tests for [`SurvivalTracker`].

use crate::{
    HeapPart, ObjectAddress, SurvivalError, SurvivedCollection, SurvivedStretch, ToldGeneration, survival_record::SurvivalRecord,
    survival_tracker::SurvivalTracker,
};

/// The thread that writes when a test does not say otherwise.
const WRITER: u64 = 1;

/// Returns the start of the collection `number`, for which the program stands still.
const fn started(number: u32, generation: u32) -> SurvivalRecord {
    SurvivalRecord::Started { number, generation, is_in_background: false }
}

/// Returns the start of the collection `number` in the background.
const fn started_in_background(number: u32) -> SurvivalRecord {
    SurvivalRecord::Started { number, generation: 2, is_in_background: true }
}

/// Returns the end of the collection `number`.
const fn ended(number: u32, generation: u32) -> SurvivalRecord {
    SurvivalRecord::Ended { number, generation }
}

/// Returns `length` bytes of `part` from `start` on.
const fn told(part: HeapPart, start: u64, length: u64) -> ToldGeneration {
    ToldGeneration { part, start: ObjectAddress::new(start), length }
}

/// Returns the stretch that went from `from` to `to`.
const fn stretch(from: u64, to: u64, length: u64) -> SurvivedStretch {
    SurvivedStretch { from: ObjectAddress::new(from), to: ObjectAddress::new(to), length }
}

/// Returns the block `index` of stretches that stayed.
fn staying(index: u32, stretches: &[SurvivedStretch]) -> SurvivalRecord {
    SurvivalRecord::Survivors { index, is_moved: false, is_full: false, stretches: stretches.to_vec() }
}

/// Returns the block `index` of stretches that moved.
fn moved(index: u32, stretches: &[SurvivedStretch]) -> SurvivalRecord {
    SurvivalRecord::Survivors { index, is_moved: true, is_full: false, stretches: stretches.to_vec() }
}

/// Returns `record` as a block that had no room for more.
fn full(record: SurvivalRecord) -> SurvivalRecord {
    match record {
        SurvivalRecord::Survivors { index, is_moved, stretches, .. } => SurvivalRecord::Survivors { index, is_moved, is_full: true, stretches },
        other => other,
    }
}

/// Returns the heap before every collection of these tests: one stretch for each part.
fn heap() -> Vec<ToldGeneration> {
    vec![
        told(HeapPart::Generation0, 0x1000, 0x1000),
        told(HeapPart::Generation1, 0x2000, 0x1000),
        told(HeapPart::Generation2, 0x3000, 0x1000),
        told(HeapPart::Large, 0x10_0000, 0x10_0000),
        told(HeapPart::Pinned, 0x20_0000, 0x1000),
    ]
}

/// Lets a new tracker take `records`, all of the thread [`WRITER`], and returns the collections or why it gave up.
fn track(records: Vec<SurvivalRecord>) -> Result<Vec<SurvivedCollection>, SurvivalError> {
    let mut tracker = SurvivalTracker::new(1_000);
    records.into_iter().try_for_each(|record| tracker.take(WRITER, record))?;
    Ok(tracker.take_finished())
}

/// Returns the collection `number` of the generations up to `generation` in the order in which a runtime tells it, with `survivors` in its middle.
fn collection(number: u32, generation: u32, survivors: Vec<SurvivalRecord>) -> Vec<SurvivalRecord> {
    let before = heap().into_iter().map(SurvivalRecord::Generation);
    [started(number, generation)].into_iter().chain(before).chain(survivors).chain([ended(number, generation)]).collect()
}

/// Covers MEMPROF-044: a collection looks only at the generations up to its oldest one, and at large and pinned objects only with the oldest of all.
#[test]
fn take_when_a_collection_has_ended_should_give_what_it_has_looked_at() {
    for (generation, expected) in [(0, 1), (1, 2), (2, 5)] {
        // Act
        let finished = track(collection(7, generation, vec![staying(0, &[stretch(0x1000, 0x1000, 64)])]));

        // Assert
        let expected = SurvivedCollection { number: 7, collected: heap()[..expected].to_vec(), survivors: vec![stretch(0x1000, 0x1000, 64)] };
        assert_eq!(finished, Ok(vec![expected]), "generation {generation}");
    }
}

/// Covers MEMPROF-044: large and pinned objects are told apart from the others, and the numbers of the blocks begin anew each time.
#[test]
fn take_when_large_objects_are_told_first_should_take_the_blocks_of_all_parts() {
    // Arrange
    let (large, pinned) = (stretch(0x10_0000, 0x10_0000, 0x8000), stretch(0x20_0000, 0x20_0000, 64));
    let (small, moving) = (stretch(0x1000, 0x1000, 64), stretch(0x2000, 0x1040, 64));

    // Act
    let finished = track(collection(1, 2, vec![staying(0, &[large]), staying(0, &[pinned]), moved(0, &[moving]), staying(0, &[small])]));

    // Assert
    let survivors = finished.expect("nothing is missing").remove(0).survivors;
    assert_eq!(survivors, vec![large, pinned, moving, small]);
}

/// Covers MEMPROF-044: with a thread for each processor the blocks of all threads are counted apart.
#[test]
fn take_when_several_threads_tell_survivors_should_count_the_blocks_of_each() {
    // Arrange
    let mut tracker = SurvivalTracker::new(1_000);
    let blocks = [(1, 0, 0x1000), (2, 0, 0x1100), (1, 1, 0x1200), (2, 1, 0x1300)];
    let start = [started(1, 0)].into_iter().chain(heap().into_iter().map(SurvivalRecord::Generation));
    start.map(|record| tracker.take(WRITER, record)).collect::<Result<(), _>>().expect("a collection can start");

    // Act
    for (writer_id, index, address) in blocks {
        tracker.take(writer_id, staying(index, &[stretch(address, address, 64)])).expect("no block is missing");
    }
    tracker.take(WRITER, SurvivalRecord::Summary { has_moved: false }).expect("the summary fits");
    tracker.take(WRITER, ended(1, 0)).expect("the collection can end");

    // Assert
    assert_eq!(tracker.take_finished().remove(0).survivors.len(), blocks.len());
    assert!(tracker.take_finished().is_empty(), "each collection is given once");
}

/// Covers MEMPROF-044: a collection in the background looks at the old, large and pinned objects, and others run while it does. It is known when the next one
/// starts after it has told its survivors, or when it ends.
#[test]
fn take_when_a_collection_runs_in_the_background_should_give_it_in_the_order_of_the_survivors() {
    // Arrange
    let old = stretch(0x3000, 0x3000, 64);
    let start = || [started_in_background(4)].into_iter().chain(heap().into_iter().map(SurvivalRecord::Generation)).collect::<Vec<_>>();
    let young = |number| collection(number, 0, vec![staying(0, &[stretch(0x1000, 0x1000, 64)])]);
    let survivors = || vec![staying(0, &[old])];
    let cases = [
        ("nothing else runs", [start(), survivors(), vec![ended(4, 2)]].concat(), vec![4]),
        ("one runs before the survivors", [start(), young(5), survivors(), vec![ended(4, 2)]].concat(), vec![5, 4]),
        ("one runs after the survivors", [start(), survivors(), young(5), vec![ended(4, 2)]].concat(), vec![4, 5]),
    ];

    for (case, records, expected) in cases {
        // Act
        let finished = track(records).unwrap_or_else(|error| panic!("case: {case}, {error}"));

        // Assert
        assert_eq!(finished.iter().map(|collection| collection.number).collect::<Vec<_>>(), expected, "case: {case}");
        let background = finished.iter().find(|collection| collection.number == 4).expect("it was told");
        assert_eq!((background.collected.as_slice(), background.survivors.as_slice()), (&heap()[2..], &[old][..]), "case: {case}");
    }
}

/// Covers MEMPROF-044: a stream can begin in the middle of a collection. What is told of it is left out, until the program has stood still for all objects.
#[test]
fn take_when_the_stream_begins_in_the_middle_of_a_collection_should_leave_that_out() {
    // Arrange
    let rest = vec![staying(3, &[stretch(0x3000, 0x3000, 64)]), ended(8, 2)];
    let whole = collection(9, 2, vec![staying(0, &[stretch(0x1000, 0x1000, 64)])]);

    // Act
    let (before, after) = (track([rest.clone(), whole.clone()].concat()), track([whole, rest].concat()));

    // Assert
    assert_eq!(before.map(|finished| finished.len()), Ok(1));
    assert!(matches!(after, Err(SurvivalError::Contradiction { .. })), "{after:?}");
}

/// Covers MEMPROF-044: whatever is missing is noticed by a number.
#[test]
fn take_when_something_is_missing_should_say_that_events_were_lost() {
    let block = |index| staying(index, &[stretch(0x1000, 0x1000, 64)]);
    let large = |index| staying(index, &[stretch(0x10_0000, 0x10_0000, 64)]);
    let cases = [
        ("a collection", [collection(1, 0, vec![block(0)]), collection(3, 0, vec![block(0)])].concat()),
        ("the first block", collection(1, 0, vec![block(1)])),
        ("a block in the middle", collection(1, 0, vec![block(0), block(2)])),
        ("a block of large objects", collection(1, 2, vec![large(0), large(2)])),
        ("the survivors of a collection in the background", vec![started_in_background(1), SurvivalRecord::Generation(heap()[2]), ended(1, 2)]),
    ];

    for (case, records) in cases {
        // Act
        let result = track(records);

        // Assert
        assert_eq!(result, Err(SurvivalError::EventsLost), "case: {case}");
    }
}

/// Covers MEMPROF-044: events that cannot follow each other end it.
#[test]
fn take_when_events_contradict_each_other_should_say_so() {
    let generations = || heap().into_iter().map(SurvivalRecord::Generation).collect::<Vec<_>>();
    let background = || [vec![started_in_background(1)], generations()].concat();
    let block = |is_moved| if is_moved { moved(0, &[stretch(0x3000, 0x3100, 64)]) } else { staying(0, &[stretch(0x3000, 0x3000, 64)]) };
    let cases = [
        ("one starts in another one", vec![started(1, 0), started(2, 0)]),
        ("two in the background", vec![started_in_background(1), started_in_background(2)]),
        ("everything is collected beside one in the background", vec![started_in_background(1), started(2, 2)]),
        ("another generation at the end", [vec![started(1, 0)], generations(), vec![ended(1, 1)]].concat()),
        ("no generations", vec![started(1, 0), ended(1, 0)]),
        ("the background moves objects", [background(), vec![block(true)]].concat()),
        ("survivors after they were told", [background(), vec![block(false)], collection(2, 0, vec![]), vec![block(false)]].concat()),
        ("survivors of no collection", [collection(1, 2, vec![block(false)]), vec![block(false)]].concat()),
    ];

    for (case, records) in cases {
        // Act
        let result = track(records);

        // Assert
        assert!(matches!(result, Err(SurvivalError::Contradiction { .. })), "case: {case}, {result:?}");
    }
}

/// Covers MEMPROF-044: a runtime that has filled one of its two blocks empties the other one too, and no number shows it.
#[test]
fn take_when_a_full_block_can_have_cost_others_should_give_up() {
    let (stays, moves) = ([stretch(0x1000, 0x1000, 64)], [stretch(0x1800, 0x2800, 64)]);
    let summary = |has_moved| SurvivalRecord::Summary { has_moved };
    let after = |start| SurvivalRecord::Generation(told(HeapPart::Generation0, start, 0x400));
    let cases = [
        ("both kinds, and one block is full", vec![full(staying(0, &stays)), moved(0, &moves), summary(true)], false),
        ("both kinds, and there is a second block", vec![moved(0, &moves), moved(1, &moves), staying(0, &stays), summary(true)], false),
        ("only staying ones although objects were moved", vec![full(staying(0, &stays)), summary(true)], false),
        ("only staying ones without a summary", vec![full(staying(0, &stays))], false),
        ("nobody told of what is in a generation afterwards", vec![full(moved(0, &moves)), summary(true), after(0x1000)], false),
        ("everything afterwards was told", vec![full(moved(0, &moves)), summary(true), after(0x2700)], true),
        ("no block is full", vec![staying(0, &stays), moved(0, &moves), summary(true)], true),
        ("nothing was moved", vec![full(staying(0, &stays)), staying(1, &stays), summary(false)], true),
        ("the full block is of large objects", vec![full(staying(0, &[stretch(0x10_0000, 0x10_0000, 64)])), moved(0, &moves), summary(true)], true),
    ];

    for (case, survivors, is_known) in cases {
        // Act
        let result = track(collection(1, 2, survivors));

        // Assert
        let expected = if is_known { None } else { Some(SurvivalError::SurvivorsLeftOut) };
        assert_eq!(result.err(), expected, "case: {case}");
    }
}

/// Covers MEMPROF-124: a runtime that never ends a collection fills no memory.
#[test]
fn take_when_there_is_more_than_the_limit_should_give_up() {
    // Arrange
    let few = [stretch(0x1000, 0x1000, 8); 3];
    let survivors = vec![started(1, 0), SurvivalRecord::Generation(heap()[0]), staying(0, &few), staying(1, &few)];
    let generations = [started(1, 0)].into_iter().chain(heap().into_iter().map(SurvivalRecord::Generation)).collect();

    for (case, records) in [("survivors", survivors), ("generations", generations)] {
        let mut tracker = SurvivalTracker::new(4);

        // Act
        let result = records.into_iter().try_for_each(|record: SurvivalRecord| tracker.take(WRITER, record));

        // Assert
        assert_eq!(result, Err(SurvivalError::TooMany { limit: 4 }), "case: {case}");
    }
}
