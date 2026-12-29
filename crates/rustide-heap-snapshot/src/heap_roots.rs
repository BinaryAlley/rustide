//! The [`HeapRoots`] type.

use crate::{
    AnalysisProgress, HeapSnapshotError, ObjectNumber, RootKind, SnapshotPart, memory_room::collected, merge_sort::merge_sort, numbers::to_place,
    object_bits::ObjectBits,
};

/// The roots of a snapshot: what holds objects from outside of the heap. Weak handles hold nothing and are not among them (MEMPROF-058). The default has none.
#[derive(Debug, Clone, Default)]
pub struct HeapRoots {
    /// The roots in the order of the objects that they hold, and then of their kinds.
    roots: Vec<HeapRoot>,
    /// The objects that roots hold, in order, each once.
    held_objects: Vec<u32>,
    /// The same objects, to look one up.
    held_bits: ObjectBits,
}

impl HeapRoots {
    /// Creates the roots of a snapshot with `object_count` objects from `roots`, which can be in any order.
    ///
    /// # Errors
    ///
    /// Returns a [`HeapSnapshotError`] when a root holds an object that is not there, there is too little memory, or `progress` is canceled.
    pub fn new(object_count: usize, mut roots: Vec<HeapRoot>, progress: &AnalysisProgress) -> Result<Self, HeapSnapshotError> {
        if let Some((place, root)) = roots.iter().enumerate().find(|(_, root)| to_place(root.object.get()) >= object_count) {
            return Err(HeapSnapshotError::OutOfRange { part: SnapshotPart::Roots, place, number: root.object.get(), count: object_count });
        }
        roots.retain(|root| root.kind.holds());
        let roots = merge_sort(roots, progress)?;
        let mut held_bits = ObjectBits::new(object_count)?;
        let held_objects = collected(roots.iter().map(|root| root.object.get()).filter(|object| held_bits.insert(*object)), roots.len())?;
        Ok(Self { roots, held_objects, held_bits })
    }

    /// Returns the roots in the order of the objects that they hold, and then of their kinds.
    pub fn as_slice(&self) -> &[HeapRoot] {
        &self.roots
    }

    /// Returns the objects that roots hold, in order, each once.
    pub fn held_objects(&self) -> &[u32] {
        &self.held_objects
    }

    /// Returns whether a root holds `object`.
    #[inline]
    pub fn holds(&self, object: ObjectNumber) -> bool {
        self.held_bits.contains(object.get())
    }

    /// Returns the objects that a root of another kind than `kind` holds, in order. One that several hold can come several times.
    pub(crate) fn held_by_others_than(&self, kind: RootKind) -> impl Iterator<Item = u32> {
        self.roots.iter().filter(move |root| root.kind != kind).map(|root| root.object.get())
    }

    /// Returns whether there is a root of the kind `kind`.
    pub(crate) fn has_kind(&self, kind: RootKind) -> bool {
        self.roots.iter().any(|root| root.kind == kind)
    }

    /// Returns how many objects the snapshot has.
    pub(crate) const fn object_count(&self) -> usize {
        self.held_bits.object_count()
    }

    /// Returns the roots that hold `object`, in the order of their kinds.
    pub fn roots_of(&self, object: ObjectNumber) -> &[HeapRoot] {
        let start = self.roots.partition_point(|root| root.object < object);
        let end = self.roots.partition_point(|root| root.object <= object);
        self.roots.get(start..end).unwrap_or_default()
    }
}

/// One thing outside of the heap that refers to an object.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HeapRoot {
    /// The object.
    pub object: ObjectNumber,
    /// What kind of thing it is.
    pub kind: RootKind,
    /// A number by which whoever made the root finds its name again, such as that of the static field.
    pub number: u32,
}

#[cfg(test)]
#[path = "../tests/unit/heap_roots.rs"]
mod tests;
