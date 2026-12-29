//! The mode `memory-profiler` of the harness: a snapshot of a made heap, with the threads, the file and the analysis of the real profiler (MEMPROF-131).

use std::{
    ops::Range,
    thread,
    time::{Duration, Instant},
};

use anyhow::{anyhow, bail};
use rustide_heap_snapshot::{AnalysisProgress, ObjectNumber, SortDirection, TypeNumber};
use rustide_platform::resident_memory_bytes;
use rustide_process_diagnostics::{
    ObjectAddress, RuntimeModuleId, RuntimeTypeId, SessionClock, ToldObject, ToldRoot, ToldRootKind, ToldType,
    fixtures::{FakeHeapRuntime, FakeHeapStep},
};
use rustide_workspace::{KeptHeap, MemorySnapshotStage, MemorySnapshotState, ObjectListColumn, fixtures::FakeMemoryProfiler};

/// How many objects the heap has.
const OBJECT_COUNT: u32 = 1_000_000;

/// How many types they have.
const TYPE_COUNT: u32 = 5_000;

/// The objects of the linked list.
const LINKED_LIST: Range<u32> = OBJECT_COUNT / 2..OBJECT_COUNT / 2 + OBJECT_COUNT / 50;

/// The array that holds a hundredth of all objects.
const ARRAY: u32 = 3;

/// How many of the first objects have a root.
const HELD_BY_ROOTS: u32 = 300;

/// How many bytes are between the beginnings of two objects, more than any of them has.
const OBJECT_DISTANCE: u64 = 64;

/// The address of the first object.
const FIRST_ADDRESS: u64 = 0x1_0000_0000;

/// The identifier of the first type.
const FIRST_TYPE: u64 = 0x10_0000;

/// How many objects or references one event tells.
const IN_ONE_EVENT: usize = 1_000;

/// For how many objects it is asked what holds them. The slowest one counts.
const ASKED_OBJECTS: usize = 20;

/// How long the whole snapshot may take before the harness gives up.
const PATIENCE: Duration = Duration::from_secs(120);

/// Where the references go that hold nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HeapShape {
    /// Back to the owner, to neighbors, or to a few objects that many know, as in most programs.
    Owners,
    /// Anywhere in the heap, so that the processor seldom has the next object in its cache: the hard case.
    Scattered,
}

/// What was measured of a snapshot. Times are in milliseconds.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SnapshotFigures {
    /// From the end of the events to the list of the types.
    pub(crate) types: f64,
    /// From there to all retained sizes.
    pub(crate) retained_sizes: f64,
    /// By how many bytes the memory of the process grew at the most meanwhile, where that can be read.
    pub(crate) most_memory: Option<u64>,
    /// What holds an object, for the slowest one.
    pub(crate) what_holds: f64,
    /// The objects of the largest type, sorted by what they retain.
    pub(crate) sorted_objects: f64,
}

/// Numbers that look random and are the same in every run (`SplitMix64`).
#[derive(Debug)]
struct Random(u64);

impl Random {
    /// Returns the next number below `limit`, which is not 0.
    fn below(&mut self, limit: u32) -> u32 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut bits = self.0;
        bits = (bits ^ (bits >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        bits = (bits ^ (bits >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        u32::try_from((bits ^ (bits >> 31)) % u64::from(limit.max(1))).unwrap_or_default()
    }
}

/// How the memory of the process grows, from what is read again and again.
#[derive(Debug, Default)]
struct MemoryGrowth {
    /// The least that there was so far.
    least: Option<u64>,
    /// The most that there was above the least before it. What the made runtime still frees at the beginning lowers the least and does not count.
    most_growth: Option<u64>,
}

impl MemoryGrowth {
    /// Reads how much there is now.
    fn read(&mut self) {
        let Some(now) = resident_memory_bytes() else { return };
        let least = self.least.map_or(now, |before| before.min(now));
        self.least = Some(least);
        self.most_growth = self.most_growth.max(Some(now.saturating_sub(least)));
    }
}

/// Takes a snapshot of a made heap of `shape`, and asks for what a person asks for.
pub(crate) fn measure_snapshot(shape: HeapShape) -> anyhow::Result<SnapshotFigures> {
    let computer = FakeMemoryProfiler::new();
    let program = computer.add_program(30, "Made", FakeHeapRuntime::telling(&made_heap(shape)));
    let profiler = computer.start();
    let mut session = profiler.begin_session(program, &SessionClock::start());
    let news = session.news();
    let begin = Instant::now();
    let id = session.take_snapshot().map_err(|error| anyhow!("the snapshot was not begun: {error:?}"))?;
    let (mut told, mut types, mut memory) = (None, None, MemoryGrowth::default());
    let retained_sizes = loop {
        while let Ok(next) = news.try_recv() {
            session.take_news(next);
        }
        let snapshot = session.snapshot(id).ok_or_else(|| anyhow!("the snapshot is gone"))?;
        if told.is_none() && snapshot.progress().is_some_and(|progress| is_told(progress.stage)) {
            told = Some(Instant::now());
        }
        if let Some(end_of_events) = told {
            memory.read();
            if types.is_none() && snapshot.heap().is_some() {
                types = Some(milliseconds_since(end_of_events));
            }
        }
        match (snapshot.state(), told) {
            (MemorySnapshotState::Complete, Some(end_of_events)) => break milliseconds_since(end_of_events),
            (MemorySnapshotState::Working, _) if begin.elapsed() < PATIENCE => thread::park_timeout(Duration::from_millis(1)),
            (state, _) => bail!("the snapshot was not worked out: {state:?}"),
        }
    };
    let heap = session.snapshot(id).and_then(|snapshot| snapshot.heap()).ok_or_else(|| anyhow!("the snapshot has no heap"))?;
    let (sorted_objects, what_holds) = ask(heap)?;
    let types = types.ok_or_else(|| anyhow!("the types were never listed"))?;
    Ok(SnapshotFigures { types, retained_sizes, most_memory: memory.most_growth, what_holds, sorted_objects })
}

/// Returns whether the runtime has told everything when the work is at `stage`.
const fn is_told(stage: MemorySnapshotStage) -> bool {
    match stage {
        MemorySnapshotStage::Starting | MemorySnapshotStage::Collecting | MemorySnapshotStage::Telling | MemorySnapshotStage::WritingDump => false,
        MemorySnapshotStage::ReadingDump
        | MemorySnapshotStage::ReadingObjects
        | MemorySnapshotStage::CountingTypes
        | MemorySnapshotStage::LinkingObjects
        | MemorySnapshotStage::FindingHolders
        | MemorySnapshotStage::WritingFile => true,
    }
}

/// Returns how long it takes to sort the objects of the largest type of `heap`, and to find what holds the slowest of some of them.
fn ask(heap: &KeptHeap) -> anyhow::Result<(f64, f64)> {
    let progress = AnalysisProgress::default();
    let largest = (0_u32..).zip(heap.type_totals()).max_by_key(|(_, total)| total.object_count).map(|(number, _)| TypeNumber::new(number));
    let largest = largest.ok_or_else(|| anyhow!("the heap has no types"))?;
    let begin = Instant::now();
    let objects = heap
        .objects_of_type(largest, ObjectListColumn::RetainedSize, SortDirection::Descending, &progress)
        .map_err(|error| anyhow!("the objects were not sorted: {error:?}"))?;
    let sorted = milliseconds_since(begin);
    let distance = objects.len().div_ceil(ASKED_OBJECTS).max(1);
    let mut slowest: f64 = 0.0;
    for object in objects.iter().step_by(distance) {
        let asked: ObjectNumber = *object;
        let asked_at = Instant::now();
        heap.what_holds(asked, &progress).map_err(|error| anyhow!("what holds an object was not found: {error:?}"))?;
        slowest = slowest.max(milliseconds_since(asked_at));
    }
    Ok((sorted, slowest))
}

/// Returns the milliseconds since `begin`.
fn milliseconds_since(begin: Instant) -> f64 {
    begin.elapsed().as_secs_f64() * 1_000.0
}

/// Returns what a runtime tells of a heap with [`OBJECT_COUNT`] objects and two and a half references for each. The objects are a tree of owners, in which a
/// third hold the others; a fiftieth are a list that is linked in both directions, and one array holds a hundredth. The rest of the references go where `shape`
/// says.
fn made_heap(shape: HeapShape) -> Vec<FakeHeapStep> {
    let mut random = Random(7);
    let (references, held_by_roots) = made_references(shape, &mut random);
    let mut rest = references.as_slice();
    let objects: Vec<ToldObject> = (0..OBJECT_COUNT)
        .map(|object| {
            let own = rest.iter().take_while(|(from, _)| *from == object).count();
            rest = rest.get(own..).unwrap_or_default();
            told_object(object, u64::try_from(own).unwrap_or(u64::MAX), &mut random)
        })
        .collect();
    let targets: Vec<ObjectAddress> = references.iter().map(|(_, to)| address_of(*to)).collect();
    let roots = held_by_roots.into_iter().map(|object| ToldRoot {
        object: address_of(object),
        kind: ToldRootKind::Handle,
        is_pinning: false,
        is_weak: false,
        is_interior: false,
        is_counted: false,
        method: None,
    });
    let mut steps = vec![FakeHeapStep::Suspending, FakeHeapStep::full_collection(FakeHeapStep::COLLECTION)];
    let types: Vec<ToldType> = (0..TYPE_COUNT).map(told_type).collect();
    steps.extend(types.chunks(IN_ONE_EVENT / 10).map(|some| FakeHeapStep::Types(some.to_vec())));
    steps.extend((0..).zip(objects.chunks(IN_ONE_EVENT)).map(|(number, some)| FakeHeapStep::Objects(number, some.to_vec())));
    steps.extend((0..).zip(targets.chunks(IN_ONE_EVENT)).map(|(number, some)| FakeHeapStep::References(number, some.to_vec())));
    steps.push(FakeHeapStep::Roots(0, roots.collect()));
    steps.extend([FakeHeapStep::CollectionEnded(FakeHeapStep::COLLECTION), FakeHeapStep::Resumed, FakeHeapStep::SequencePoint]);
    steps
}

/// Returns the references as pairs of an object and what it refers to, sorted, and the objects that have a root. Objects are numbered as they are in memory.
fn made_references(shape: HeapShape, random: &mut Random) -> (Vec<(u32, u32)>, Vec<u32>) {
    let owners: Vec<u32> = (0..OBJECT_COUNT).map(|object| owner_of(object, random)).collect();
    let mut references: Vec<(u32, u32)> = owners.iter().copied().zip(0..).skip(1).collect();
    for _ in 0..OBJECT_COUNT.div_ceil(2).saturating_mul(3) {
        let from = holder_near(random.below(OBJECT_COUNT));
        let to = match shape {
            HeapShape::Owners => other_target(from, &owners, random),
            HeapShape::Scattered => random.below(OBJECT_COUNT),
        };
        references.push((from, to));
    }
    references.extend(LINKED_LIST.skip(1).map(|object| (object, object.saturating_sub(1))));
    // Objects that belong together are near each other in memory, but not in the order in which they hold each other.
    let mut neighborhood: Vec<(u32, u32)> = (0..OBJECT_COUNT).map(|object| (object.saturating_add(random.below(20_000)), object)).collect();
    neighborhood.sort_unstable();
    let mut place_of = vec![0_u32; owners.len()];
    for (place, (_, object)) in (0..).zip(neighborhood) {
        if let Some(own) = place_of.get_mut(usize::try_from(object).unwrap_or_default()) {
            *own = place;
        }
    }
    let placed = |object: u32| usize::try_from(object).ok().and_then(|number| place_of.get(number)).copied().unwrap_or_default();
    for reference in &mut references {
        *reference = (placed(reference.0), placed(reference.1));
    }
    references.sort_unstable();
    (references, (0..HELD_BY_ROOTS).map(placed).collect())
}

/// Returns the object that holds `object`, which comes before it. The first one is held by none.
fn owner_of(object: u32, random: &mut Random) -> u32 {
    let before = object.saturating_sub(1);
    if object < 1_000 {
        return 0;
    }
    if LINKED_LIST.contains(&before) && LINKED_LIST.contains(&object) {
        return before;
    }
    match random.below(100) {
        0 => ARRAY,
        1..60 => holder_near(before.saturating_sub(random.below(2_999))),
        _ => holder_near(random.below(object)),
    }
}

/// Returns to what the object `from` of a heap with [`HeapShape::Owners`] refers beside those that it holds, where `owners` has the owner of each.
fn other_target(from: u32, owners: &[u32], random: &mut Random) -> u32 {
    match random.below(10) {
        0..4 => usize::try_from(from).ok().and_then(|number| owners.get(number)).copied().unwrap_or_default(),
        4..8 => from.saturating_add(random.below(2_000)).min(OBJECT_COUNT.saturating_sub(1)),
        _ => holder_near(random.below(1_000).pow(2)),
    }
}

/// Returns the last object up to `object` that holds others.
const fn holder_near(object: u32) -> u32 {
    object / 3 * 3
}

/// Returns the address of `object`.
fn address_of(object: u32) -> ObjectAddress {
    ObjectAddress::new(FIRST_ADDRESS.saturating_add(u64::from(object).saturating_mul(OBJECT_DISTANCE)))
}

/// Returns `object` with a type, of which a few have most of the objects, and a size.
fn told_object(object: u32, reference_count: u64, random: &mut Random) -> ToldObject {
    let dice = u64::from(random.below(1_000));
    let type_number = (dice.pow(3) / 200_000).min(u64::from(TYPE_COUNT.saturating_sub(1)));
    let size = u64::from(random.below(5)).saturating_mul(8).saturating_add(24);
    ToldObject { address: address_of(object), size, type_id: RuntimeTypeId::new(FIRST_TYPE.saturating_add(type_number)), reference_count }
}

/// Returns the type with the number `number`.
fn told_type(number: u32) -> ToldType {
    ToldType {
        id: RuntimeTypeId::new(FIRST_TYPE.saturating_add(u64::from(number))),
        module_id: RuntimeModuleId::new(0x90),
        name: format!("Made.Group{}.Type{number}", number / 50),
        is_array: false,
        is_delegate: false,
        has_finalizer: false,
    }
}
