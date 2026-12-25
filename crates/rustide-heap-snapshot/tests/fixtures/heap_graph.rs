//! The [`HeapGraphFixture`] type.

#[cfg(test)]
use proptest::prelude::*;
use rustide_testkit::{DeterministicRandom, Override};

use crate::{
    AnalysisProgress, DominatorTreeBuffer, HeapRoot, HeapRoots, HeapSnapshotError, HoldingPaths, NumberGroupsBuffer, ObjectNumber, ObjectSizesBuffer,
    RootDistances, RootKind, numbers::to_number,
};

/// The objects of a made-up program as lists that are easy to write down, from which the arrays of this crate are made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeapGraph {
    /// The own size of each object.
    pub sizes: Vec<u64>,
    /// The type of each object.
    pub types: Vec<u32>,
    /// How many types there are.
    pub type_count: usize,
    /// The objects that each object refers to.
    pub references: Vec<Vec<u32>>,
    /// The objects that roots hold.
    pub roots: Vec<u32>,
}

impl HeapGraph {
    /// Returns the address of each object.
    pub fn addresses(&self) -> Vec<u64> {
        (0..self.sizes.len()).map(|object| 0x1000 + 24 * u64::try_from(object).unwrap_or(0)).collect()
    }

    /// Returns the sizes as arrays.
    ///
    /// # Panics
    ///
    /// Panics when the sizes are too large together, which those of a fixture never are.
    #[expect(clippy::expect_used, reason = "A fixture creates valid values only.")]
    pub fn size_arrays(&self) -> ObjectSizesBuffer {
        ObjectSizesBuffer::new(&self.sizes, &AnalysisProgress::default()).expect("the sizes of a fixture are small")
    }

    /// Returns the references of all objects as arrays.
    pub fn reference_arrays(&self) -> NumberGroupsBuffer {
        let mut starts = vec![0];
        let mut members = Vec::new();
        for targets in &self.references {
            members.extend_from_slice(targets);
            starts.push(u32::try_from(members.len()).unwrap_or(u32::MAX));
        }
        NumberGroupsBuffer { starts, members }
    }

    /// Returns the roots, each a static field.
    ///
    /// # Panics
    ///
    /// Panics when a root holds an object that is not there, which those of a fixture never do.
    #[expect(clippy::expect_used, reason = "A fixture creates valid values only.")]
    pub fn heap_roots(&self) -> HeapRoots {
        let roots = self.roots.iter().zip(0..).map(|(object, number)| HeapRoot { object: ObjectNumber::new(*object), kind: RootKind::StaticField, number });
        HeapRoots::new(self.sizes.len(), roots.collect()).expect("the roots of a fixture hold objects that are there")
    }

    /// Returns which objects the roots would still hold without the objects `removed`, worked out in the simplest way: again and again over all references
    /// until nothing changes.
    pub fn held_without(&self, removed: &[u32]) -> Vec<bool> {
        let mut is_held = vec![false; self.sizes.len()];
        let mut waiting = self.roots.clone();
        while let Some(object) = waiting.pop() {
            let index = usize::try_from(object).unwrap_or(usize::MAX);
            if removed.contains(&object) {
                continue;
            }
            if let Some(held) = is_held.get_mut(index).filter(|held| !**held) {
                *held = true;
                waiting.extend(self.references.get(index).into_iter().flatten());
            }
        }
        is_held
    }

    /// Returns all that is worked out about this graph.
    ///
    /// # Panics
    ///
    /// Panics when the arrays of the graph do not fit together, which those of a fixture always do.
    #[expect(clippy::expect_used, reason = "A fixture creates valid values only.")]
    pub fn analyzed(&self) -> AnalyzedHeap {
        let progress = AnalysisProgress::default();
        let (references, sizes, roots) = (self.reference_arrays(), self.size_arrays(), self.heap_roots());
        let holders = references.as_groups().reversed(self.sizes.len(), &progress).expect("nobody cancels");
        let tree = DominatorTreeBuffer::work_out(&references.as_groups(), &holders.as_groups(), &roots, &sizes.as_sizes(), &progress);
        let distances = RootDistances::work_out(&references.as_groups(), &roots, &progress);
        let (tree, distances) = (tree.expect("the arrays fit together"), distances.expect("the arrays fit together"));
        AnalyzedHeap { references, holders, roots, tree, distances }
    }

    /// Returns the objects other than `object` that every path to it goes through.
    pub fn dominators_of(&self, object: u32) -> Vec<u32> {
        let is_lost_without = |other: u32| !contains(&self.held_without(&[other]), object);
        (0..to_number(self.sizes.len())).filter(|other| *other != object && is_lost_without(*other)).collect()
    }

    /// Returns how many references each object is away from the nearest object that a root holds, over paths without the objects `removed`.
    pub fn distances_without(&self, removed: &[u32]) -> Vec<Option<u32>> {
        let mut distances = vec![None; self.sizes.len()];
        let mut level: Vec<u32> = self.roots.clone();
        let mut distance = 0;
        while !level.is_empty() {
            let mut next = Vec::new();
            for object in level.into_iter().filter(|object| !removed.contains(object)) {
                let index = usize::try_from(object).unwrap_or(usize::MAX);
                if let Some(entry) = distances.get_mut(index).filter(|entry| entry.is_none()) {
                    *entry = Some(distance);
                    next.extend(self.references.get(index).into_iter().flatten());
                }
            }
            level = next;
            distance += 1;
        }
        distances
    }

    /// Returns what holds `object` as MEMPROF-057 says it, worked out in a slow and simple way.
    pub fn holding_paths(&self, object: u32) -> HoldingPaths {
        let mut paths = HoldingPaths { shared: vec![ObjectNumber::new(object)], ways: Vec::new(), has_more: false };
        if !contains(&self.held_without(&[]), object) {
            return paths;
        }
        let mut last = object;
        while !self.roots.contains(&last) {
            let held = self.held_without(&[last]);
            let holders: Vec<u32> = self.holders_of(last).into_iter().filter(|holder| contains(&held, *holder)).collect();
            let [only] = holders[..] else { break };
            paths.shared.push(ObjectNumber::new(only));
            last = only;
        }
        if self.roots.contains(&last) {
            paths.ways.push(Vec::new());
        }
        let shared_by_all = self.dominators_of(last);
        let (mut removed, mut first_objects) = (vec![last], Vec::new());
        while paths.ways.len() <= 5 {
            let Some(way) = self.shortest_way(last, &removed, &first_objects) else { break };
            removed.extend(way.iter().filter(|passed| !shared_by_all.contains(passed)));
            first_objects.extend(way.first());
            paths.ways.push(way.into_iter().map(ObjectNumber::new).collect());
        }
        paths.has_more = paths.ways.len() > 5;
        paths.ways.truncate(5);
        paths
    }

    /// Returns the objects that refer to `object`, in order, each once.
    fn holders_of(&self, object: u32) -> Vec<u32> {
        (0_u32..).zip(&self.references).filter(|(_, targets)| targets.contains(&object)).map(|(holder, _)| holder).collect()
    }

    /// Returns the objects behind `object` on the shortest path to a root that has none of `removed` and begins with none of `first_objects`: at each step the
    /// first of those that are equally near.
    fn shortest_way(&self, object: u32, removed: &[u32], first_objects: &[u32]) -> Option<Vec<u32>> {
        let distances = self.distances_without(removed);
        let distance_of = |holder: u32| usize::try_from(holder).ok().and_then(|index| distances.get(index).copied().flatten());
        let mut way = Vec::new();
        let mut present = object;
        loop {
            let holders = self.holders_of(present).into_iter().filter(|holder| !way.is_empty() || !first_objects.contains(holder));
            let nearest = holders.filter_map(|holder| Some((distance_of(holder)?, holder))).min();
            let (distance, holder) = nearest?;
            way.push(holder);
            if distance == 0 {
                return Some(way);
            }
            present = holder;
        }
    }
}

/// All that is worked out about a [`HeapGraph`].
#[derive(Debug, Clone)]
pub struct AnalyzedHeap {
    /// The references.
    pub references: NumberGroupsBuffer,
    /// The references backwards.
    pub holders: NumberGroupsBuffer,
    /// The roots.
    pub roots: HeapRoots,
    /// The dominators and retained sizes.
    pub tree: DominatorTreeBuffer,
    /// The distances from the roots.
    pub distances: Vec<u32>,
}

impl AnalyzedHeap {
    /// Returns what holds `object`.
    ///
    /// # Errors
    ///
    /// Returns [`HeapSnapshotError::Canceled`] when `progress` is canceled.
    pub fn holding_paths(&self, object: u32, progress: &AnalysisProgress) -> Result<HoldingPaths, HeapSnapshotError> {
        let distances = RootDistances::new(&self.distances, self.distances.len(), &AnalysisProgress::default())?;
        HoldingPaths::find(ObjectNumber::new(object), &self.holders.as_groups(), &self.roots, &self.tree.as_tree(), &distances, progress)
    }
}

/// Creates [`HeapGraph`] values for tests.
#[derive(Debug, Default)]
pub struct HeapGraphFixture {
    /// The random source for generated values.
    random: DeterministicRandom,
}

impl HeapGraphFixture {
    /// Creates a graph with random objects, references and roots.
    pub fn create(&mut self) -> HeapGraph {
        self.create_with(HeapGraphOverrides::default())
    }

    /// Creates a graph from the values pinned in `overrides`, and random values for the rest. The number of objects is that of the pinned references, or else
    /// that of the pinned sizes or types.
    pub fn create_with(&mut self, overrides: HeapGraphOverrides) -> HeapGraph {
        let random_count = self.random.usize_in(1..=40);
        let count = match (&overrides.references, &overrides.sizes, &overrides.types) {
            (Override::Fixed(references), _, _) => references.len(),
            (Override::Random, Override::Fixed(sizes), _) => sizes.len(),
            (Override::Random, Override::Random, Override::Fixed(types)) => types.len(),
            (Override::Random, Override::Random, Override::Random) => random_count,
        };
        let type_count = overrides.type_count.resolve(|| self.random.usize_in(1..=5));
        let last_type = u64::try_from(type_count.saturating_sub(1)).unwrap_or(0);
        let sizes = overrides.sizes.resolve(|| (0..count).map(|_| self.random.u64_in(12..=5_000)).collect());
        let types = overrides.types.resolve(|| (0..count).map(|_| self.number_up_to(last_type)).collect());
        let last_object = u64::try_from(count.saturating_sub(1)).unwrap_or(0);
        let references = overrides.references.resolve(|| {
            let targets_of_one = |fixture: &mut Self| (0..fixture.random.usize_in(0..=4)).map(|_| fixture.number_up_to(last_object)).collect();
            (0..count).map(|_| targets_of_one(self)).collect()
        });
        let roots = overrides.roots.resolve(|| if count == 0 { Vec::new() } else { (0..3).map(|_| self.number_up_to(last_object)).collect() });
        HeapGraph { sizes, types, type_count, references, roots }
    }

    /// Creates `count` graphs with random values.
    pub fn create_many(&mut self, count: usize) -> Vec<HeapGraph> {
        (0..count).map(|_| self.create()).collect()
    }

    /// Returns a random number that is at most `last`.
    fn number_up_to(&mut self, last: u64) -> u32 {
        u32::try_from(self.random.u64_in(0..=last)).unwrap_or(0)
    }
}

/// The values to pin when [`HeapGraphFixture::create_with`] creates a [`HeapGraph`]. Every field left at [`Override::Random`] gets a random valid value.
#[derive(Debug, Default)]
pub struct HeapGraphOverrides {
    /// The own size of each object.
    pub sizes: Override<Vec<u64>>,
    /// The type of each object.
    pub types: Override<Vec<u32>>,
    /// How many types there are.
    pub type_count: Override<usize>,
    /// The objects that each object refers to.
    pub references: Override<Vec<Vec<u32>>>,
    /// The objects that roots hold.
    pub roots: Override<Vec<u32>>,
}

/// Returns a strategy for small graphs: with circles, objects that refer to themselves or twice to the same one, several roots, and objects that nothing holds.
#[cfg(test)]
pub(crate) fn small_heap_graphs() -> impl Strategy<Value = HeapGraph> {
    (1_u32..=14).prop_flat_map(|count| {
        let length = usize::try_from(count).unwrap_or(1);
        let sizes = proptest::collection::vec(0_u64..=1_000, length);
        let types = proptest::collection::vec(0_u32..3, length);
        let references = proptest::collection::vec(proptest::collection::vec(0..count, 0..=3), length);
        let roots = proptest::collection::vec(0..count, 0..=4);
        (sizes, types, references, roots).prop_map(|(sizes, types, references, roots)| HeapGraph { sizes, types, type_count: 3, references, roots })
    })
}

/// Returns whether `object` is marked in `marks`.
fn contains(marks: &[bool], object: u32) -> bool {
    usize::try_from(object).ok().and_then(|index| marks.get(index)).copied().unwrap_or(false)
}
