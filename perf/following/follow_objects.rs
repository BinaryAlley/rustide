//! Measures how long it takes to follow a million objects through a thousand garbage collections and to compare them one by one (MEMPROF-132), without any
//! program. How to run it and what is timed is described in `perf/README.md`.

use std::{
    error::Error,
    io::{self, Write as _},
    sync::Arc,
    time::{Duration, Instant},
};

use rustide_heap_snapshot::{
    AnalysisProgress, CollectionOutcome, FollowedMemory, HeapGeneration, HeapObjectsBuffer, HeapSnapshotError, HeapStretch, HeapStretches, MovedStretch,
    ObjectAddresses, ObjectComparison, ObjectSizesBuffer, TypeComparison, TypeTotal,
};

/// How many objects the older snapshot has.
const OBJECT_COUNT: u64 = 1_000_000;
/// How many collections follow.
const COLLECTION_COUNT: u64 = 1_000;
/// How many bytes each object has.
const OBJECT_SIZE: u64 = 64;
/// How many parts the heap has, of which each collection looks at one.
const PART_COUNT: u64 = 16;
/// Where the heap begins.
const HEAP_START: u64 = 0x1_0000_0000;
/// Each collection frees one of this many objects that it looks at.
const DEATH_RATE: u64 = 200;
/// How many bytes each part has.
const PART_LENGTH: u64 = OBJECT_COUNT / PART_COUNT * OBJECT_SIZE;

/// Numbers that look random and are the same in each run.
struct Numbers(u64);

impl Numbers {
    /// Returns the next number.
    const fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

/// Lets some of the objects at `addresses` die, and moves the others to `start` when `is_moving` holds. Returns the stretches that survive.
fn collect(addresses: &mut Vec<u64>, start: u64, is_moving: bool, numbers: &mut Numbers) -> Vec<MovedStretch> {
    addresses.retain(|_| !numbers.next().is_multiple_of(DEATH_RATE));
    let mut survivors: Vec<MovedStretch> = Vec::new();
    let mut free = start;
    for address in addresses {
        let to = if is_moving { free } else { *address };
        free += OBJECT_SIZE;
        match survivors.last_mut() {
            Some(last) if last.from + last.length == *address && last.to + last.length == to => last.length += OBJECT_SIZE,
            _ => survivors.push(MovedStretch { from: *address, to, length: OBJECT_SIZE }),
        }
        *address = to;
    }
    survivors
}

/// Returns objects of one type at `addresses`.
fn objects_at(addresses: Vec<u64>, progress: &AnalysisProgress) -> Result<HeapObjectsBuffer, HeapSnapshotError> {
    let sizes = ObjectSizesBuffer::new(&vec![OBJECT_SIZE; addresses.len()], progress)?;
    let types = vec![0; addresses.len()];
    HeapObjectsBuffer::new(Arc::new(ObjectAddresses::new(addresses)), types, sizes, 1, progress)
}

/// Follows the objects and prints how long that took.
fn main() -> Result<(), Box<dyn Error>> {
    let (progress, mut numbers) = (AnalysisProgress::default(), Numbers(0x9E37_79B9_7F4A_7C15));
    let start_of = |part: u64| HEAP_START + part * PART_LENGTH;
    let mut parts: Vec<Vec<u64>> = (0..PART_COUNT).map(|part| (start_of(part)..start_of(part + 1)).step_by(64).collect()).collect();
    let before = objects_at(parts.concat(), &progress)?;
    let heap = HeapStretch { start: HEAP_START, length: PART_COUNT * PART_LENGTH, generation: HeapGeneration::Generation2 };
    let mut memory = FollowedMemory::new(&HeapStretches::new(vec![heap]), FollowedMemory::MAXIMUM_PIECES)?;
    let (mut following, mut longest, mut most_pieces, mut stretch_count) = (Duration::ZERO, Duration::ZERO, 0, 0);
    for (number, part) in (0..COLLECTION_COUNT).zip((0..PART_COUNT).cycle()) {
        let Some(addresses) = parts.iter_mut().zip(0..).find(|(_, place)| *place == part).map(|(addresses, _)| addresses) else { continue };
        // Every fourth round over all parts moves the objects together.
        let is_moving = (number / PART_COUNT) % 4 == 3;
        let survivors = collect(addresses, start_of(part), is_moving, &mut numbers);
        stretch_count += survivors.len();
        let begin = Instant::now();
        memory.follow(&CollectionOutcome::new(&[(start_of(part), PART_LENGTH)], survivors, &progress)?, &progress)?;
        let duration = begin.elapsed();
        following += duration;
        longest = longest.max(duration);
        most_pieces = most_pieces.max(memory.piece_count());
    }
    let after = objects_at(parts.concat(), &progress)?;
    let totals = [TypeTotal::of_all(&before.as_objects(), &progress)?, TypeTotal::of_all(&after.as_objects(), &progress)?];
    let [total_before, total_after] = &totals;
    let rows = TypeComparison::compare((&[0], total_before), (&[0], total_after), &progress)?;
    let begin = Instant::now();
    let trail = Arc::new(memory.into_trail(&progress)?);
    let compared = ObjectComparison::find(&rows, &before.as_objects(), &after.as_objects(), &[trail], &progress)?;
    let comparing = begin.elapsed();
    let mut output = io::stdout();
    writeln!(output, "{OBJECT_COUNT} objects, {COLLECTION_COUNT} collections with {stretch_count} stretches, at most {most_pieces} pieces")?;
    writeln!(output, "following: {following:.1?} in all, {longest:.1?} for the longest collection")?;
    writeln!(output, "comparing: {comparing:.1?}, {} survived and {} died", compared.total().surviving.object_count, compared.total().dead.object_count)?;
    Ok(())
}
