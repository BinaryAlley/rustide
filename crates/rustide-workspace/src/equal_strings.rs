//! The [`EqualStrings`] type, and what a [`KeptHeap`] knows of the values of its objects.

use std::{collections::HashMap, mem, sync::Arc};

use rustide_heap_snapshot::{AnalysisProgress, EqualTextGroup, EqualTexts, FieldKind, FieldValue, HeapSnapshotError, ObjectNumber, ObjectValues};

use crate::{HeapSet, KeptHeap, MemoryQueryError, background_drop::drop_in_background, kept_contents::KeptContents};

/// The strings of a set that have the same text as another one (MEMPROF-067). A clone is cheap.
///
/// It has only the objects. The text of a group is that of [`EqualTextGroup::first`], from [`KeptHeap::values_of`]: it can be a secret, so an agent sees
/// neither the texts nor these groups without the permission of MEMPROF-144.
#[derive(Debug, Clone)]
pub struct EqualStrings(Arc<KeptTexts>);

/// The groups, which can have millions of objects, so they are freed on another thread.
#[derive(Debug)]
struct KeptTexts(EqualTexts);

impl Drop for KeptTexts {
    fn drop(&mut self) {
        drop_in_background(mem::take(&mut self.0));
    }
}

impl EqualStrings {
    /// Returns the groups, the one that wastes the most first.
    pub fn groups(&self) -> &[EqualTextGroup] {
        self.0.0.groups()
    }

    /// Returns how many bytes are wasted together: the sizes of all but one string of each group.
    pub fn wasted_bytes(&self) -> u64 {
        self.0.0.wasted_bytes()
    }

    /// Returns how many strings have an equal one.
    pub fn string_count(&self) -> usize {
        self.0.0.members().len()
    }

    /// Returns the numbers of the strings of the group at `place`, or of all groups for `None`.
    pub(crate) fn members_of(&self, place: Option<usize>) -> &[u32] {
        match place {
            Some(place) => self.groups().get(place).map(|group| self.0.0.members_of(group)).unwrap_or_default(),
            None => self.0.0.members(),
        }
    }
}

/// The values of the objects, which only a snapshot with contents has. All of them can be secrets of the program (MEMPROF-144).
impl KeptHeap {
    /// Returns whether the snapshot has the texts and values of its objects.
    pub fn has_contents(&self) -> bool {
        self.objects.contents.is_some()
    }

    /// Returns how many bytes of the objects were not in the dump, so that they are zeros here, or `None` for a snapshot without contents.
    pub fn missing_bytes(&self) -> Option<u64> {
        self.objects.contents.as_ref().map(|kept| kept.missing_bytes)
    }

    /// Returns the values of `object` at the moment of the snapshot (MEMPROF-084), or `None` when the snapshot has none. This returns at once.
    pub fn values_of(&self, object: ObjectNumber) -> Option<ObjectValues<'_>> {
        self.objects.contents.as_ref()?.contents.values_of(&self.objects.objects.as_objects(), object)
    }

    /// Returns the name of the first field through which `holder` refers to `object`, or the place in an array, such as `[3]`. A large array takes long, so
    /// this belongs on a background thread.
    pub fn reference_name(&self, holder: ObjectNumber, object: ObjectNumber) -> Option<String> {
        self.values_of(holder)?.name_of_reference(self.address_of(object)?)
    }

    /// Returns what [`Self::reference_name`] does for each of `objects`, to all of which `holder` can refer. It goes only once through a large array.
    ///
    /// # Errors
    ///
    /// Returns [`MemoryQueryError::Analysis`] when `progress` is canceled.
    pub fn reference_names(
        &self,
        holder: ObjectNumber,
        objects: &[ObjectNumber],
        progress: &AnalysisProgress,
    ) -> Result<Vec<Option<String>>, MemoryQueryError> {
        let mut names = vec![None; objects.len()];
        let Some(values) = self.values_of(holder) else { return Ok(names) };
        let mut places: HashMap<u64, usize> = objects.iter().zip(0..).filter_map(|(object, place)| Some((self.address_of(*object)?, place))).collect();
        let mut take = |value: FieldValue, name: &dyn Fn() -> String| {
            let FieldValue::Reference(address) = value else { return false };
            if let Some(entry) = places.remove(&address).and_then(|place| names.get_mut(place)) {
                *entry = Some(name());
            }
            places.is_empty()
        };
        for (field, value) in values.fields() {
            take(value, &|| field.name.clone());
        }
        let has_references = values.element(0).any(|(field, _)| field.kind == FieldKind::Reference);
        for index in 0..if has_references { values.element_count() } else { 0 } {
            if index.is_multiple_of(4096) && progress.is_canceled() {
                return Err(HeapSnapshotError::Canceled.into());
            }
            let mut is_done = false;
            for (field, value) in values.element(index) {
                is_done |= take(value, &|| if field.name.is_empty() { format!("[{index}]") } else { format!("[{index}].{}", field.name) });
            }
            if is_done {
                break;
            }
        }
        Ok(names)
    }

    /// Finds the strings of `set` that have the same text as another one (MEMPROF-067). This goes through all texts, so it belongs on a background thread.
    ///
    /// # Errors
    ///
    /// Returns [`MemoryQueryError::WithoutContents`] when the snapshot has no texts, [`MemoryQueryError::NotReady`] as long as what the set needs is not known,
    /// and [`MemoryQueryError::Analysis`] when `progress` is canceled or there is too little memory.
    pub fn equal_strings(&self, set: &HeapSet, progress: &AnalysisProgress) -> Result<EqualStrings, MemoryQueryError> {
        let kept: &KeptContents = self.objects.contents.as_ref().ok_or(MemoryQueryError::WithoutContents)?;
        let found = EqualTexts::find(&self.objects.objects.as_objects(), &kept.contents, &self.members(set)?, progress)?;
        Ok(EqualStrings(Arc::new(KeptTexts(found))))
    }
}
