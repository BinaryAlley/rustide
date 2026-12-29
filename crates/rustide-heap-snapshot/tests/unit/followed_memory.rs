//! Unit tests for [`FollowedMemory`] and the [`MemoryTrail`](crate::MemoryTrail) that it gives.

use proptest::{collection::vec, option, prelude::*};

use crate::{
    AnalysisProgress, CollectionOutcome, FollowedMemory, FollowedPlace, HeapGeneration, HeapSnapshotError, HeapStretch, HeapStretches, MemoryTrail,
    MovedStretch, SnapshotPart,
};

/// How many objects the heap of the slow way has.
const SLOT_COUNT: usize = 24;
/// How many bytes each of them has.
const SLOT_LENGTH: u64 = 32;
/// Where that heap begins.
const HEAP_START: u64 = 0x1000;

/// Returns the stretches with these starts and lengths.
fn stretches(spans: &[(u64, u64)]) -> HeapStretches {
    HeapStretches::new(spans.iter().map(|(start, length)| HeapStretch { start: *start, length: *length, generation: HeapGeneration::Generation2 }).collect())
}

/// Returns the outcome of a collection that has looked at `looked_at` and left `survivors`, each with its old start, new start and length.
fn outcome(looked_at: &[(u64, u64)], survivors: &[(u64, u64, u64)]) -> CollectionOutcome {
    let survivors = survivors.iter().map(|(from, to, length)| MovedStretch { from: *from, to: *to, length: *length }).collect();
    CollectionOutcome::new(looked_at, survivors, &AnalysisProgress::default()).expect("the stretches fit together")
}

/// Follows `heap` through `outcomes`.
fn trail_through(heap: &HeapStretches, outcomes: &[CollectionOutcome]) -> MemoryTrail {
    let progress = AnalysisProgress::default();
    let mut memory = FollowedMemory::new(heap, FollowedMemory::MAXIMUM_PIECES).expect("there is memory");
    for outcome in outcomes {
        memory.follow(outcome, &progress).expect("it can be followed");
    }
    memory.into_trail(&progress).expect("there is memory")
}

/// Covers MEMPROF-044: what a collection has looked at is freed unless it was told, and all else stays where it is.
#[test]
fn follow_when_a_collection_moves_some_objects_should_know_where_everything_is() {
    // Arrange
    let heap = stretches(&[(0x1000, 0x1000), (0x2000, 0x1000)]);
    let first = outcome(&[(0x1000, 0x1000)], &[(0x1100, 0x1000, 0x80), (0x1800, 0x8000, 0x100)]);
    let second = outcome(&[(0x1000, 0x1000)], &[(0x1040, 0x1200, 0x20)]);

    // Act
    let trail = trail_through(&heap, &[first, second]);

    // Assert
    let cases = [
        ("moved twice", 0x1150, FollowedPlace::At(0x1210)),
        ("moved out of what the second one looks at", 0x1808, FollowedPlace::At(0x8008)),
        ("survived only the first one", 0x1100, FollowedPlace::Freed),
        ("never told", 0x1000, FollowedPlace::Freed),
        ("nobody has looked at it", 0x2010, FollowedPlace::At(0x2010)),
        ("behind the last stretch", 0x3000, FollowedPlace::Outside),
        ("before the first one", 0xFFF, FollowedPlace::Outside),
    ];
    for (case, address, expected) in cases {
        assert_eq!(trail.place_of(address), expected, "case: {case}");
    }
}

/// Covers MEMPROF-044: an object that is moved into the room of a generation that was not looked at takes the place of what was free there.
#[test]
fn follow_when_objects_move_into_free_room_should_not_have_two_things_at_one_place() {
    // Arrange
    let heap = stretches(&[(0x1000, 0x100), (0x2000, 0x1000)]);

    // Act
    let trail = trail_through(&heap, &[outcome(&[(0x1000, 0x100)], &[(0x1000, 0x2400, 0x40)])]);

    // Assert
    assert_eq!([0x1000, 0x2400, 0x2440].map(|address| trail.place_of(address)), [FollowedPlace::At(0x2400), FollowedPlace::Freed, FollowedPlace::At(0x2440)]);
}

/// Covers MEMPROF-132: collections of objects that came after the snapshot do not cut its heap into pieces, and pieces that belong together become one again.
#[test]
fn piece_count_when_nothing_is_torn_apart_should_stay_small() {
    // Arrange
    let progress = AnalysisProgress::default();
    let mut memory = FollowedMemory::new(&stretches(&[(0x1000, 0x1000)]), FollowedMemory::MAXIMUM_PIECES).expect("there is memory");
    let halves = outcome(&[(0x1000, 0x1000)], &[(0x1000, 0x5000, 0x800), (0x1800, 0x5800, 0x800)]);

    // Act
    memory.follow(&outcome(&[(0x9000, 0x1000)], &[(0x9000, 0x9000, 0x40)]), &progress).expect("it can be followed");
    memory.follow(&halves, &progress).expect("it can be followed");

    // Assert
    assert_eq!(memory.piece_count(), 1);
}

/// Covers MEMPROF-124: a heap in too many pieces is given up, and so is one that nobody wants to follow any more.
#[test]
fn follow_when_it_cannot_go_on_should_return_why() {
    // Arrange
    let survivors: Vec<_> = (0..64).map(|number| (0x1000 + number * 64, 0x1000 + number * 64, 32)).collect();
    let (outcome, heap) = (outcome(&[(0x1000, 0x1000)], &survivors), stretches(&[(0x1000, 0x1000)]));
    let canceled = AnalysisProgress::default();
    canceled.cancel();
    let follow = |maximum, progress: &AnalysisProgress| FollowedMemory::new(&heap, maximum).and_then(|mut memory| memory.follow(&outcome, progress));

    // Act
    let results = [follow(63, &AnalysisProgress::default()), follow(64, &AnalysisProgress::default()), follow(64, &canceled)];

    // Assert
    let too_many = HeapSnapshotError::TooMany { part: SnapshotPart::Survivors, limit: 63, count: 64 };
    assert_eq!(results, [Err(too_many), Ok(()), Err(HeapSnapshotError::Canceled)]);
}

/// A collection of the slow way.
#[derive(Debug, Clone)]
struct SlowCollection {
    /// The first slot that it looks at.
    first: usize,
    /// How many slots it looks at.
    count: usize,
    /// For each slot whether what is there survives, and how far away it looks for a new place.
    fates: Vec<Option<usize>>,
    /// Which empty slots get a new object before the next collection.
    refilled: Vec<bool>,
}

/// What is in a slot of the slow way: the slot at the snapshot, or `None` for an object that came later.
type SlowSlot = Option<Option<usize>>;

impl SlowCollection {
    /// Changes `slots` object by object, and returns what a runtime would tell of it, in no order.
    fn run(&self, slots: &mut [SlowSlot]) -> CollectionOutcome {
        let address = |slot: usize| HEAP_START + u64::try_from(slot).expect("there are few slots") * SLOT_LENGTH;
        let looked_at = self.first..(self.first + self.count).min(SLOT_COUNT);
        let mut found: Vec<_> = looked_at.clone().filter_map(|slot| Some((slot, slots[slot].take()?, self.fates[slot]?))).collect();
        // Those that stay have their places before any other looks for one.
        found.sort_by_key(|(_, _, distance)| *distance != 0);
        let mut survivors = Vec::new();
        for (slot, content, distance) in found {
            let target = (0..SLOT_COUNT).map(|step| (slot + distance + step) % SLOT_COUNT).find(|target| slots[*target].is_none());
            let target = target.expect("there is as much room as before");
            slots[target] = Some(content);
            survivors.push((address(slot), address(target), SLOT_LENGTH));
        }
        survivors.reverse();
        for slot in (0..SLOT_COUNT).filter(|slot| self.refilled[*slot]) {
            slots[slot].get_or_insert(None);
        }
        let length = u64::try_from(looked_at.len()).expect("there are few slots") * SLOT_LENGTH;
        outcome(&[(address(looked_at.start), length)], &survivors)
    }
}

/// Generates collections of the slow way.
fn slow_collection() -> impl Strategy<Value = SlowCollection> {
    let fates = vec(option::weighted(0.8, prop_oneof![Just(0), 0..SLOT_COUNT]), SLOT_COUNT);
    (0..SLOT_COUNT, 1..=SLOT_COUNT, fates, vec(any::<bool>(), SLOT_COUNT)).prop_map(|(first, count, fates, refilled)| SlowCollection {
        first,
        count,
        fates,
        refilled,
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// Covers MEMPROF-044: following stretches comes to the same as moving every object by itself, however the collections cut the heap.
    #[test]
    fn follow_when_there_are_many_collections_should_agree_with_moving_each_object(collections in vec(slow_collection(), 0..10)) {
        // Arrange
        let mut slots: Vec<SlowSlot> = (0..SLOT_COUNT).map(|slot| Some(Some(slot))).collect();
        let outcomes: Vec<_> = collections.iter().map(|collection| collection.run(&mut slots)).collect();
        let heap = stretches(&[(HEAP_START, 5 * SLOT_LENGTH), (HEAP_START + 5 * SLOT_LENGTH, 19 * SLOT_LENGTH)]);

        // Act
        let trail = trail_through(&heap, &outcomes);

        // Assert
        for origin in 0..SLOT_COUNT {
            let offset = u64::try_from(origin).expect("there are few slots");
            let now = slots.iter().position(|slot| *slot == Some(Some(origin)));
            for inside in [0, SLOT_LENGTH - 1] {
                let expected = now.map_or(FollowedPlace::Freed, |slot| {
                    FollowedPlace::At(HEAP_START + u64::try_from(slot).expect("there are few slots") * SLOT_LENGTH + inside)
                });
                prop_assert_eq!(trail.place_of(HEAP_START + offset * SLOT_LENGTH + inside), expected, "object {}", origin);
            }
        }
    }
}
