//! The [`KeptContents`] type.

use rustide_heap_snapshot::{AnalysisProgress, HeapSnapshotError, ObjectBits, ObjectContents, ObjectNumber, ObjectSet, RootDistances, TypeTotal};

use crate::{
    kept_heap::{KeptLinks, KeptObjects},
    snapshot_folder::SnapshotFolder,
};

/// What only a snapshot from a dump has: the bytes of its objects, and which of them anything holds (MEMPROF-084, MEMPROF-105).
///
/// The bytes can be every secret of the program. Nothing here is for a log, and an agent needs the permission of MEMPROF-144.
#[derive(Debug)]
pub(crate) struct KeptContents {
    /// The bytes and what they mean.
    pub(crate) contents: ObjectContents,
    /// How many of the bytes the dump did not have. They are zeros.
    pub(crate) missing_bytes: u64,
    /// The objects that something holds. Nothing was collected before the dump, so there are others.
    pub(crate) held: ObjectSet<'static>,
    /// The same objects as bits, for whoever asks for one after the other.
    pub(crate) held_bits: ObjectBits,
    /// The folder with the file that has the bytes, as long as they are in no file that is kept. It is deleted after they are closed.
    #[expect(dead_code, reason = "it is only held, and deleted when it is dropped")]
    folder: Option<SnapshotFolder>,
}

impl KeptObjects {
    /// Adds `contents`, of which the dump did not have `missing_bytes`, and leaves the objects out of all numbers that nothing holds by `links` (MEMPROF-105).
    /// The bytes are in a file in `folder`, unless that stays anyway. After an error they are closed before the folder is deleted.
    ///
    /// # Errors
    ///
    /// Returns a [`HeapSnapshotError`] when there is too little memory or `progress` is canceled.
    pub(crate) fn with_contents(
        mut self,
        folder: Option<SnapshotFolder>,
        (contents, missing_bytes): (ObjectContents, u64),
        links: &KeptLinks,
        progress: &AnalysisProgress,
    ) -> Result<Self, HeapSnapshotError> {
        let told = self.objects.as_objects();
        let count = told.object_count();
        let distances = RootDistances::new(&links.distances, count, progress)?;
        let held = ObjectSet::of_chosen(count, objects_up_to(count).filter(|object| distances.distance_of(*object).is_some()).map(Ok))?;
        let held_bits = held.as_bits(count)?;
        let totals = TypeTotal::of_set(&told, &held, progress)?;
        self.total = TypeTotal::sum(&totals);
        self.totals = totals;
        self.contents = Some(KeptContents { contents, missing_bytes, held, held_bits, folder });
        Ok(self)
    }

    /// Returns the objects that nothing holds, by `links`.
    ///
    /// # Errors
    ///
    /// Returns a [`HeapSnapshotError`] when there is too little memory or `progress` is canceled.
    pub(crate) fn not_held(&self, links: &KeptLinks, progress: &AnalysisProgress) -> Result<ObjectSet<'static>, HeapSnapshotError> {
        let count = self.objects.types().len();
        let distances = RootDistances::new(&links.distances, count, progress)?;
        ObjectSet::of_chosen(count, objects_up_to(count).filter(|object| distances.distance_of(*object).is_none()).map(Ok))
    }
}

/// Returns the first `count` objects.
fn objects_up_to(count: usize) -> impl Iterator<Item = ObjectNumber> {
    (0..u32::try_from(count).unwrap_or(u32::MAX)).map(ObjectNumber::new)
}

#[cfg(test)]
#[path = "../tests/unit/kept_contents.rs"]
mod tests;
