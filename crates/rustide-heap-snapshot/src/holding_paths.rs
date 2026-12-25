//! The [`HoldingPaths`] type.

use crate::{
    AnalysisProgress, DirectDominator, DominatorTree, HeapRoots, HeapSnapshotError, NumberGroups, ObjectNumber, RootDistances,
    analysis_progress::WorkMeter,
    way_search::{BlockedObjects, WaySearch},
};

/// The most ways that are returned (MEMPROF-057).
const MAXIMUM_WAY_COUNT: usize = 5;

/// What keeps one object from being freed: the paths from it up to the roots that tell the most (MEMPROF-056, MEMPROF-057).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HoldingPaths {
    /// The stretch that all paths share: the object itself, then what alone refers to it, and so on, up to where the paths part.
    pub shared: Vec<ObjectNumber>,
    /// The ways that are left from the end of that stretch, the shortest first. Each ends with an object that a root holds; one without objects means that a
    /// root holds the end of the stretch itself. There is none when nothing holds the object.
    ///
    /// Every way begins with another object. Two of them have only objects in common that every path goes through, which can be far up.
    pub ways: Vec<Vec<ObjectNumber>>,
    /// Whether there are more ways than these.
    pub has_more: bool,
}

impl HoldingPaths {
    /// Finds what holds `object`. References from what only the object itself holds lead to no root and are left out. Of equally short ways the one is taken
    /// that has the lower address where they first differ, so that the answer is always the same.
    ///
    /// # Errors
    ///
    /// Returns [`HeapSnapshotError::Canceled`] when `progress` is canceled, and [`HeapSnapshotError::OutOfMemory`] when there is too little memory.
    pub fn find(
        object: ObjectNumber,
        holders: &NumberGroups<'_>,
        roots: &HeapRoots,
        tree: &DominatorTree<'_>,
        distances: &RootDistances<'_>,
        progress: &AnalysisProgress,
    ) -> Result<Self, HeapSnapshotError> {
        let mut meter = progress.begin(holders.total_member_count())?;
        let mut paths = Self { shared: vec![object], ways: Vec::new(), has_more: false };
        if tree.direct_dominator(object) == DirectDominator::Unheld {
            return Ok(paths);
        }
        let last = paths.follow_shared_stretch(object, holders, tree, &mut meter)?;
        if roots.holds(last) {
            paths.ways.push(Vec::new());
        }
        let mut search = WaySearch::new(last, holders, tree, distances)?;
        while paths.ways.len() <= MAXIMUM_WAY_COUNT {
            let Some(way) = search.next_way(&mut meter)? else { break };
            paths.ways.push(way);
        }
        paths.has_more = paths.ways.len() > MAXIMUM_WAY_COUNT;
        paths.ways.truncate(MAXIMUM_WAY_COUNT);
        meter.finish();
        Ok(paths)
    }

    /// Goes from `object` upwards as long as a single object holds the present one, apart from what that holds itself, and returns the last.
    fn follow_shared_stretch(
        &mut self,
        object: ObjectNumber,
        holders: &NumberGroups<'_>,
        tree: &DominatorTree<'_>,
        meter: &mut WorkMeter<'_>,
    ) -> Result<ObjectNumber, HeapSnapshotError> {
        let mut last = object;
        // What the stretch dominates. It only grows on the way up, so that no object is looked at twice.
        let mut below = BlockedObjects::new(holders.group_count())?;
        while let DirectDominator::Object(dominator) = tree.direct_dominator(last) {
            below.block(last);
            for holder in holders.members_of(last.get()) {
                let holder = ObjectNumber::new(*holder);
                meter.advance(1)?;
                if holder != dominator && !below.is_cut_off(holder, tree) {
                    return Ok(last);
                }
            }
            self.shared.push(dominator);
            last = dominator;
        }
        Ok(last)
    }
}

#[cfg(test)]
#[path = "../tests/unit/holding_paths.rs"]
mod tests;
