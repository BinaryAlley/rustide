//! The [`DominatorGroups`] type.

use std::{mem, sync::Arc};

use rustide_heap_snapshot::{AnalysisProgress, BranchWeights, DominatorBranch, DominatorBranches, HeapSnapshotError, ObjectNumber, TypeTotal};

use crate::{HeapSet, KeptHeap, MemoryQueryError, background_drop::drop_in_background};

/// What each object of a heap holds alone, with the objects of one type below the same parent put together, and counted by the objects of a set (MEMPROF-070
/// to MEMPROF-074). A clone is cheap.
#[derive(Debug, Clone)]
pub struct DominatorGroups {
    /// The heap.
    heap: KeptHeap,
    /// What was worked out for the set.
    figures: Arc<GroupFigures>,
}

/// What is worked out once for a set.
#[derive(Debug)]
struct GroupFigures {
    /// Which objects count.
    weights: BranchWeights,
    /// How many of them anything holds, and how large they are.
    total: TypeTotal,
    /// How much of that only several objects hold together.
    together: TypeTotal,
}

impl Drop for GroupFigures {
    fn drop(&mut self) {
        drop_in_background(mem::take(&mut self.weights));
    }
}

impl KeptHeap {
    /// Works out what holds the objects of `set` alone. This takes long, as all that the groups do with a progress.
    ///
    /// # Errors
    ///
    /// Returns [`MemoryQueryError::NotReady`] as long as the dominators are not known, and [`MemoryQueryError::Analysis`] when `progress` is canceled or there
    /// is too little memory.
    pub fn dominator_groups(&self, set: &HeapSet, progress: &AnalysisProgress) -> Result<DominatorGroups, MemoryQueryError> {
        let (tree, objects) = (self.tree()?.tree.as_tree(), self.objects.objects.as_objects());
        let weights = if set.is_all() { BranchWeights::default() } else { BranchWeights::of_set(&tree, &objects, &self.members(set)?, progress)? };
        let branches = DominatorBranches::new(tree, objects, &weights)?;
        let (total, together) = (branches.total(), branches.held_together(&self.known_links()?.roots, progress)?);
        Ok(DominatorGroups { heap: self.clone(), figures: Arc::new(GroupFigures { weights, total, together }) })
    }
}

impl DominatorGroups {
    /// Returns how many objects of the set anything holds, and how large they are.
    pub fn total(&self) -> TypeTotal {
        self.figures.total
    }

    /// Returns how much of [`Self::total`] only several objects hold together, so that no single one leads to it (MEMPROF-073).
    pub fn held_together(&self) -> TypeTotal {
        self.figures.together
    }

    /// Returns the groups that no single object holds, the largest first.
    ///
    /// # Errors
    ///
    /// Returns [`MemoryQueryError::Analysis`] when `progress` is canceled or there is too little memory.
    pub fn outermost(&self, progress: &AnalysisProgress) -> Result<Vec<DominatorBranch>, MemoryQueryError> {
        Ok(self.branches()?.outermost(progress)?)
    }

    /// Returns the groups directly below `branch`, the largest first.
    ///
    /// # Errors
    ///
    /// Returns [`MemoryQueryError::Analysis`] when `progress` is canceled or there is too little memory.
    pub fn below(&self, branch: &DominatorBranch, progress: &AnalysisProgress) -> Result<Vec<DominatorBranch>, MemoryQueryError> {
        Ok(self.branches()?.below(branch, progress)?)
    }

    /// Returns the object of `branch` when it puts no others together with it.
    pub fn only_member(&self, branch: &DominatorBranch) -> Option<ObjectNumber> {
        let branches = self.branches().ok().filter(|_| branch.member_count() == 1)?;
        branches.objects_of(branch).next()
    }

    /// Returns the objects that `branch` puts together.
    ///
    /// # Errors
    ///
    /// Returns [`MemoryQueryError::Analysis`] when there is too little memory.
    pub(crate) fn members_of(&self, branch: &DominatorBranch) -> Result<Vec<ObjectNumber>, MemoryQueryError> {
        let branches = self.branches()?;
        let mut members = rustide_heap_snapshot::room_for(branch.member_count())?;
        members.extend(branches.objects_of(branch));
        Ok(members)
    }

    /// Returns the groups with the arrays that they are read from.
    fn branches(&self) -> Result<DominatorBranches<'_>, MemoryQueryError> {
        let branches: Result<_, HeapSnapshotError> =
            DominatorBranches::new(self.heap.tree()?.tree.as_tree(), self.heap.objects.objects.as_objects(), &self.figures.weights);
        Ok(branches?)
    }
}
