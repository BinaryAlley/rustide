//! The [`EmptyArrayFinding`] and [`HandlerFinding`] types, and how a [`KeptHeap`] with contents finds them (MEMPROF-067).

use rustide_heap_snapshot::{AnalysisProgress, EmptyArray, EmptyArrays, FieldValue, HeldObjects, ObjectNumber, ObjectSet};

use crate::{ChosenSet, HeapSet, KeptHeap, MemoryQueryError};

/// The field of a delegate with the object whose method it calls, as the public source code of the runtime names it.
const TARGET_FIELD: &str = "_target";

/// The arrays of a snapshot that are nearly empty (MEMPROF-067).
#[derive(Debug, Clone)]
pub struct EmptyArrayFinding {
    /// All of them.
    pub arrays: ChosenSet,
    /// How many bytes their empty parts take together.
    pub wasted_bytes: u64,
    /// Those that waste the most.
    pub largest: Vec<EmptyArray>,
}

/// The objects of a snapshot that would be free if the delegates that point to them did not (MEMPROF-067).
#[derive(Debug, Clone)]
pub struct HandlerFinding {
    /// All of them.
    pub objects: ChosenSet,
    /// How many bytes they retain together, each object counted once.
    pub retained_bytes: u64,
    /// Those that retain the most.
    pub largest: Vec<ObjectNumber>,
}

/// What stands out in the values of the objects. All of this goes through the whole snapshot, so it belongs on a background thread.
impl KeptHeap {
    /// Finds the nearly empty arrays, and the `count` of them that waste the most.
    ///
    /// # Errors
    ///
    /// Returns [`MemoryQueryError::WithoutContents`] when the snapshot has no values, and [`MemoryQueryError::Analysis`] when `progress` is canceled or there
    /// is too little memory.
    pub fn nearly_empty_arrays(&self, count: usize, progress: &AnalysisProgress) -> Result<EmptyArrayFinding, MemoryQueryError> {
        let kept = self.objects.contents.as_ref().ok_or(MemoryQueryError::WithoutContents)?;
        let told = self.objects.objects.as_objects();
        let found = EmptyArrays::find(&told, &kept.contents, &self.members(&HeapSet::all())?, progress)?;
        let members = ObjectSet::of_chosen(told.object_count(), found.arrays().iter().map(|array| Ok(array.object)))?;
        let largest = found.arrays().iter().take(count).copied().collect();
        Ok(EmptyArrayFinding { arrays: self.chosen(HeapSet::listed(members), progress)?, wasted_bytes: found.wasted_bytes(), largest })
    }

    /// Finds the objects that only delegates hold, such as those of events that nobody has left, and the `count` of them that retain the most.
    ///
    /// # Errors
    ///
    /// Returns [`MemoryQueryError::WithoutContents`] when the snapshot has no names of fields, [`MemoryQueryError::NotReady`] as long as the dominators are
    /// not known, and [`MemoryQueryError::Analysis`] when `progress` is canceled or there is too little memory.
    pub fn held_by_handlers(&self, count: usize, progress: &AnalysisProgress) -> Result<HandlerFinding, MemoryQueryError> {
        if !self.has_contents() {
            return Err(MemoryQueryError::WithoutContents);
        }
        let (links, tree) = (self.known_links()?, self.tree()?);
        let held = HeldObjects { tree: tree.tree.as_tree(), holders: links.holders.as_groups(), roots: &links.roots };
        let is_delegate = |object| self.type_of(object).and_then(|number| self.type_at(number)).is_some_and(|kind| kind.is_delegate);
        let set = held.held_by_delegates(|object| is_delegate(object).then(|| self.target_of(object)), progress)?;
        let objects = self.chosen(HeapSet::listed(set), progress)?;
        let retained_bytes = self.figures_of(&objects.set, progress)?.retained_total().ok_or(MemoryQueryError::NotReady)?;
        let largest = self.largest_of(&objects.set, count, progress)?;
        Ok(HandlerFinding { objects, retained_bytes, largest })
    }

    /// Returns the object whose method the delegate `object` calls, if it has one.
    fn target_of(&self, object: ObjectNumber) -> Option<ObjectNumber> {
        let (_, value) = self.values_of(object)?.fields().find(|(field, _)| field.name == TARGET_FIELD)?;
        if let FieldValue::Reference(address) = value { self.object_at(address) } else { None }
    }
}
