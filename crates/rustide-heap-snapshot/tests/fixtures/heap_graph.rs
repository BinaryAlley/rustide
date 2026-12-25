//! The [`HeapGraphFixture`] type.

#[cfg(test)]
use proptest::prelude::*;
use rustide_testkit::{DeterministicRandom, Override};

use crate::{AnalysisProgress, HeapRoot, HeapRoots, NumberGroupsBuffer, ObjectNumber, ObjectSizesBuffer, RootKind};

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
