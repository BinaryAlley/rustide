//! The [`SimilarRetention`] type.

use std::{mem, sync::Arc};

use rustide_heap_snapshot::{AnalysisProgress, HeapSnapshotError, ObjectNumber, RetentionGroup, RetentionGroups, RootDistances, ShortestPaths};

use crate::{HeapSet, KeptHeap, MemoryQueryError, background_drop::drop_in_background};

/// The objects of a set, those together that are of one type and are held in the same way (MEMPROF-075, MEMPROF-076). A clone is cheap.
#[derive(Debug, Clone)]
pub struct SimilarRetention {
    /// The heap.
    heap: KeptHeap,
    /// The groups.
    groups: Arc<KeptGroups>,
}

/// The groups, which can have millions of objects, so they are freed on another thread.
#[derive(Debug)]
struct KeptGroups(RetentionGroups);

impl Drop for KeptGroups {
    fn drop(&mut self) {
        drop_in_background(mem::take(&mut self.0));
    }
}

impl KeptHeap {
    /// Groups the objects of `set` by their types and by the types along their shortest paths to a root. This takes long.
    ///
    /// # Errors
    ///
    /// Returns [`MemoryQueryError::NotReady`] as long as what the groups need is not known, and [`MemoryQueryError::Analysis`] when `progress` is canceled or
    /// there is too little memory.
    pub fn similar_retention(&self, set: &HeapSet, progress: &AnalysisProgress) -> Result<SimilarRetention, MemoryQueryError> {
        let groups = RetentionGroups::work_out(&self.members(set)?, &self.objects.objects.as_objects(), &self.shortest_paths(progress)?, progress)?;
        Ok(SimilarRetention { heap: self.clone(), groups: Arc::new(KeptGroups(groups)) })
    }

    /// Returns the shortest paths to the roots.
    fn shortest_paths(&self, progress: &AnalysisProgress) -> Result<ShortestPaths<'_>, MemoryQueryError> {
        let links = self.known_links()?;
        Ok(ShortestPaths::new(links.holders.as_groups(), RootDistances::new(&links.distances, links.distances.len(), progress)?))
    }
}

impl SimilarRetention {
    /// Returns the groups, the largest first.
    pub fn groups(&self) -> &[RetentionGroup] {
        self.groups.0.groups()
    }

    /// Returns the numbers of the objects of the group at `place`, rising.
    pub(crate) fn members_of(&self, place: usize) -> &[u32] {
        self.groups.0.members_of(place)
    }

    /// Returns the shortest paths to a root of the two objects of the group at `place` whose paths have the fewest objects in common, or that of its only
    /// object. Each begins with the object. This can take long.
    ///
    /// # Errors
    ///
    /// Returns [`MemoryQueryError::Analysis`] when `progress` is canceled or there is too little memory.
    pub fn example_paths(&self, place: usize, progress: &AnalysisProgress) -> Result<Vec<Vec<ObjectNumber>>, MemoryQueryError> {
        let paths = self.heap.shortest_paths(progress)?;
        let examples = paths.most_different(self.members_of(place), progress)?;
        let path_of = |object: ObjectNumber| {
            let mut path = Vec::new();
            for passed in paths.path_of(object) {
                rustide_heap_snapshot::push_into(&mut path, passed)?;
            }
            Ok::<_, HeapSnapshotError>(path)
        };
        Ok(examples.into_iter().map(path_of).collect::<Result<_, _>>()?)
    }
}
