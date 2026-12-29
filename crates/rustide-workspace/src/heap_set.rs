//! The [`HeapSet`], [`WantedSet`], [`ChangedObjects`], [`ChosenSet`] and [`SetFigures`] types, and what a [`KeptHeap`] knows of its sets, references and paths.

use std::{mem, sync::Arc};

use rustide_heap_snapshot::{
    AnalysisProgress, DirectDominator, DominatorBranch, GenerationFill, HeapGeneration, HeapSnapshotError, NumberGroupsBuffer, ObjectBits, ObjectChange,
    ObjectColumn, ObjectComparison, ObjectNumber, ObjectSet, RootKind, RootPaths, SortDirection, TypeNumber, TypeTotal,
};

use crate::{
    DominatorGroups, EqualStrings, KeptHeap, MemoryQueryError, ObjectListColumn, SimilarRetention,
    background_drop::drop_in_background,
    kept_heap::{KeptLinks, KeptTree},
};

/// Objects of a heap that belong together (MEMPROF-064). A clone is the same set and costs nothing. It means something only for the [`KeptHeap`] it is from,
/// and for that heap as it is later.
#[derive(Debug, Clone)]
pub struct HeapSet(Members);

/// Which objects are in a set. Only those that are no range of an array of the snapshot are kept (MEMPROF-121).
#[derive(Debug, Clone)]
enum Members {
    /// All.
    All,
    /// All of this type.
    OfType(TypeNumber),
    /// Everything that would be freed with this object, itself included.
    RetainedBy(ObjectNumber),
    /// Those of a list that was worked out.
    Listed(Arc<ListedObjects>),
}

/// The objects of a set that was worked out. They can be millions, so they are freed on another thread.
#[derive(Debug)]
struct ListedObjects(ObjectSet<'static>);

/// A set that somebody wants to see.
#[derive(Debug, Clone)]
pub enum WantedSet {
    /// The objects of a type in a set (MEMPROF-052).
    OfType(HeapSet, TypeNumber),
    /// The objects of a part of the heap in a set (MEMPROF-077).
    OfGeneration(HeapSet, HeapGeneration),
    /// Everything that would be freed with an object (MEMPROF-063).
    RetainedByObject(ObjectNumber),
    /// Everything that would be freed with all objects of a set together (MEMPROF-063).
    RetainedBySet(HeapSet),
    /// What only the queue of finalizers still holds (MEMPROF-067).
    WaitingForFinalizer,
    /// What a pinning handle or a pinned local variable keeps at its address (MEMPROF-068).
    Pinned,
    /// The objects that a row of the dominators puts together (MEMPROF-070).
    InBranch(DominatorGroups, Arc<DominatorBranch>),
    /// The objects of the group at this place of the similar ones (MEMPROF-075).
    HeldAlike(SimilarRetention, usize),
    /// The objects that have survived, are new or are dead between this snapshot and another one (MEMPROF-043).
    Changed(ChangedObjects),
    /// The objects that nothing holds (MEMPROF-105). No other set has them.
    NotHeld,
    /// The strings of the group at this place of the equal ones, or of all groups (MEMPROF-067).
    WithEqualText(EqualStrings, Option<usize>),
}

/// Some of the objects of a snapshot by what has become of them until a later one, or since an earlier one (MEMPROF-043).
#[derive(Debug, Clone)]
pub struct ChangedObjects {
    /// Which objects are in both snapshots.
    pub comparison: Arc<ObjectComparison>,
    /// What has become of them.
    pub change: ObjectChange,
    /// Whether this snapshot is the newer one of the two. New objects are only in the newer one, and dead ones only in the older one.
    pub is_newer: bool,
    /// The type of the objects in this snapshot, or `None` for all.
    pub kind: Option<TypeNumber>,
}

/// A set that was worked out, with how large it is.
#[derive(Debug, Clone)]
pub struct ChosenSet {
    /// The set.
    pub set: HeapSet,
    /// How many objects it has, and how many bytes they take themselves.
    pub total: TypeTotal,
    /// Its object, when it has just one.
    pub only: Option<ObjectNumber>,
}

/// How many objects of each type a set has, and what they retain. A clone is cheap.
#[derive(Debug, Clone)]
pub struct SetFigures {
    /// The heap, which has the figures of the set of all its objects.
    heap: KeptHeap,
    /// The figures of any other set.
    own: Option<Arc<OwnFigures>>,
}

/// The figures of a set that has not all objects.
#[derive(Debug)]
struct OwnFigures {
    /// How many objects of each type it has.
    totals: Vec<TypeTotal>,
    /// How many of all types together.
    total: TypeTotal,
    /// What those of each type retain, and at the end all together, once it is known.
    retained: Option<Vec<u64>>,
}

impl HeapSet {
    /// Returns the set of all objects.
    pub const fn all() -> Self {
        Self(Members::All)
    }

    /// Returns the set of all objects of the type `number`.
    pub const fn of_type(number: TypeNumber) -> Self {
        Self(Members::OfType(number))
    }

    /// Returns whether it is the set of all objects.
    pub const fn is_all(&self) -> bool {
        matches!(self.0, Members::All)
    }
}

impl ChangedObjects {
    /// Returns whether `object` of this snapshot has changed as wanted.
    fn has(&self, object: ObjectNumber) -> bool {
        let survivors = if self.is_newer { self.comparison.surviving_after() } else { self.comparison.surviving_before() };
        let has_survived = survivors.contains(object.get());
        match self.change {
            ObjectChange::Surviving => has_survived,
            ObjectChange::New => self.is_newer && !has_survived,
            ObjectChange::Dead => !self.is_newer && !has_survived,
        }
    }
}

impl Drop for ListedObjects {
    fn drop(&mut self) {
        drop_in_background(mem::take(&mut self.0));
    }
}

impl SetFigures {
    /// Returns how many objects of each type the set has, by the numbers of the types.
    pub fn totals(&self) -> &[TypeTotal] {
        self.own.as_ref().map_or_else(|| self.heap.type_totals(), |own| &own.totals)
    }

    /// Returns how many objects the set has.
    pub fn total(&self) -> TypeTotal {
        self.own.as_ref().map_or_else(|| self.heap.total(), |own| own.total)
    }

    /// Returns what the objects of each type retain, by the numbers of the types, once it is known.
    pub fn retained_sizes(&self) -> Option<&[u64]> {
        match &self.own {
            Some(own) => own.retained.as_ref().and_then(|sizes| sizes.get(..own.totals.len())),
            None => self.heap.type_retained_sizes(),
        }
    }

    /// Returns what all objects of the set retain, once it is known. It is a lower limit: what several hold only together is not in it (MEMPROF-051).
    pub fn retained_total(&self) -> Option<u64> {
        match &self.own {
            Some(own) => own.retained.as_ref().and_then(|sizes| sizes.last().copied()),
            None => self.heap.held_bytes(),
        }
    }
}

/// The sets of a heap. All of this goes through many objects, so that it belongs on a background thread.
impl KeptHeap {
    /// Returns the objects of `set`. In a snapshot from a dump, those that nothing holds are in no set but their own (MEMPROF-105).
    pub(crate) fn members<'heap>(&'heap self, set: &'heap HeapSet) -> Result<ObjectSet<'heap>, MemoryQueryError> {
        let count = self.objects.objects.types().len();
        Ok(match (&set.0, &self.objects.contents) {
            (Members::All, None) => ObjectSet::every(count),
            (Members::All, Some(kept)) => kept.held.clone(),
            (Members::OfType(number), None) => ObjectSet::from_range(self.objects.by_type.as_groups().members_of(number.get())),
            (Members::OfType(number), Some(kept)) => {
                let of_type = self.objects.by_type.as_groups().members_of(number.get()).iter().copied();
                ObjectSet::of_chosen(count, of_type.filter(|object| kept.held_bits.contains(*object)).map(|object| Ok(ObjectNumber::new(object))))?
            }
            (Members::RetainedBy(object), _) => ObjectSet::from_range(self.tree()?.tree.as_tree().retained_objects(*object)),
            (Members::Listed(listed), _) => listed.0.clone(),
        })
    }

    /// Returns which objects are in `set`, or `None` for all.
    fn marks(&self, set: &HeapSet) -> Result<Option<ObjectBits>, MemoryQueryError> {
        if set.is_all() && self.objects.contents.is_none() {
            return Ok(None);
        }
        Ok(Some(self.members(set)?.as_bits(self.objects.objects.types().len())?))
    }

    /// Returns what refers to the objects.
    pub(crate) fn known_links(&self) -> Result<&KeptLinks, MemoryQueryError> {
        self.links.as_deref().ok_or(MemoryQueryError::NotReady)
    }

    /// Returns whether it is known what refers to each object, and what that refers to.
    pub const fn has_links(&self) -> bool {
        self.links.is_some()
    }

    /// Works out the set `wanted`.
    ///
    /// # Errors
    ///
    /// Returns [`MemoryQueryError::NotReady`] as long as what it needs is not known, and [`MemoryQueryError::Analysis`] when `progress` is canceled or there is
    /// too little memory.
    pub fn choose(&self, wanted: &WantedSet, progress: &AnalysisProgress) -> Result<ChosenSet, MemoryQueryError> {
        let told = self.objects.objects.as_objects();
        let set = match wanted {
            WantedSet::OfType(set, number) if set.is_all() => HeapSet::of_type(*number),
            WantedSet::OfType(set, number) => self.filtered(set, |object| told.type_of(object) == Some(*number), progress)?,
            WantedSet::OfGeneration(set, generation) => {
                let is_in_it = |object| told.address_of(object).is_some_and(|address| self.objects.stretches.generation_of(address) == *generation);
                self.filtered(set, is_in_it, progress)?
            }
            WantedSet::RetainedByObject(object) => HeapSet(Members::RetainedBy(*object)),
            WantedSet::RetainedBySet(set) => {
                let (links, tree) = (self.known_links()?, self.tree()?.tree.as_tree());
                HeapSet::listed(tree.retained_by_set(&self.members(set)?, &links.references.as_groups(), &links.roots, progress)?)
            }
            WantedSet::WaitingForFinalizer => {
                let (links, tree) = (self.known_links()?, self.tree()?.tree.as_tree());
                HeapSet::listed(tree.held_only_by(RootKind::Finalizer, &links.references.as_groups(), &links.roots, progress)?)
            }
            WantedSet::Pinned => HeapSet::listed(self.known_links()?.pinned.clone()),
            WantedSet::InBranch(groups, branch) => {
                let members = groups.members_of(branch)?;
                HeapSet::listed(ObjectSet::of_chosen(self.objects.objects.types().len(), members.into_iter().map(Ok))?)
            }
            WantedSet::HeldAlike(similar, place) => {
                let members = similar.members_of(*place).iter().map(|object| Ok(ObjectNumber::new(*object)));
                HeapSet::listed(ObjectSet::of_chosen(self.objects.objects.types().len(), members)?)
            }
            WantedSet::Changed(changed) => {
                let set = changed.kind.map_or_else(HeapSet::all, HeapSet::of_type);
                self.filtered(&set, |object| changed.has(object), progress)?
            }
            WantedSet::NotHeld => HeapSet::listed(self.objects.not_held(self.known_links()?, progress)?),
            WantedSet::WithEqualText(strings, place) => {
                let members = strings.members_of(*place).iter().map(|object| Ok(ObjectNumber::new(*object)));
                HeapSet::listed(ObjectSet::of_chosen(self.objects.objects.types().len(), members)?)
            }
        };
        self.chosen(set, progress)
    }

    /// Returns `set` with how large it is.
    ///
    /// # Errors
    ///
    /// Returns a [`MemoryQueryError`] when what the set needs is not known, or `progress` is canceled.
    pub(crate) fn chosen(&self, set: HeapSet, progress: &AnalysisProgress) -> Result<ChosenSet, MemoryQueryError> {
        let told = self.objects.objects.as_objects();
        let members = self.members(&set)?;
        let mut bytes = 0_u64;
        for (place, object) in members.objects().enumerate() {
            check(place, progress)?;
            bytes = bytes.saturating_add(told.size_of(object));
        }
        let object_count = u64::try_from(members.object_count()).unwrap_or(u64::MAX);
        let only = (object_count == 1).then(|| members.objects().next()).flatten();
        drop(members);
        Ok(ChosenSet { set, total: TypeTotal { object_count, bytes }, only })
    }

    /// Returns those objects of `set` for which `is_wanted` holds.
    fn filtered(&self, set: &HeapSet, is_wanted: impl Fn(ObjectNumber) -> bool, progress: &AnalysisProgress) -> Result<HeapSet, MemoryQueryError> {
        let members = self.members(set)?;
        let looked_at = members.objects().enumerate().filter_map(|(place, object)| match checked(place, progress) {
            Ok(()) => is_wanted(object).then_some(Ok(object)),
            Err(error) => Some(Err(error)),
        });
        Ok(HeapSet::listed(ObjectSet::of_chosen(self.objects.objects.types().len(), looked_at)?))
    }

    /// Returns the objects of `set`, sorted by `column` in `direction` (MEMPROF-055). Equal ones are in the order of their addresses.
    ///
    /// # Errors
    ///
    /// Returns [`MemoryQueryError::NotReady`] when they are to be sorted by retained sizes that are not known, and [`MemoryQueryError::Analysis`] when
    /// `progress` is canceled.
    pub fn objects_of_set(
        &self,
        set: &HeapSet,
        column: ObjectListColumn,
        direction: SortDirection,
        progress: &AnalysisProgress,
    ) -> Result<Vec<ObjectNumber>, MemoryQueryError> {
        let sorted_by = match column {
            ObjectListColumn::Address => ObjectColumn::Address,
            ObjectListColumn::Size => ObjectColumn::Size,
            ObjectListColumn::RetainedSize => ObjectColumn::RetainedSize(self.tree()?.tree.as_tree()),
        };
        Ok(sorted_by.sort(&self.members(set)?, &self.objects.objects.as_objects(), direction, progress)?)
    }

    /// Returns how many objects of each type `set` has, and what they retain if that is known (MEMPROF-064).
    ///
    /// # Errors
    ///
    /// Returns [`MemoryQueryError::Analysis`] when `progress` is canceled or there is too little memory.
    pub fn figures_of(&self, set: &HeapSet, progress: &AnalysisProgress) -> Result<SetFigures, MemoryQueryError> {
        if set.is_all() {
            return Ok(SetFigures { heap: self.clone(), own: None });
        }
        let told = self.objects.objects.as_objects();
        let totals = TypeTotal::of_set(&told, &self.members(set)?, progress)?;
        let total = TypeTotal::sum(&totals);
        let retained = match &self.tree {
            Some(tree) => {
                let marks = self.marks(set)?;
                // All objects of the set are in one group more, which stands behind those of the types.
                let all = u32::try_from(totals.len()).unwrap_or(u32::MAX);
                let groups_of = |object: ObjectNumber| {
                    let is_in_set = marks.as_ref().is_none_or(|bits| bits.contains(object.get()));
                    let groups = told.type_of(object).filter(|_| is_in_set).map(|number| [number.get(), all]);
                    groups.into_iter().flatten()
                };
                Some(tree.tree.as_tree().retained_by_group(&told, groups_of, totals.len().saturating_add(1), progress)?)
            }
            None => None,
        };
        Ok(SetFigures { heap: self.clone(), own: Some(Arc::new(OwnFigures { totals, total, retained })) })
    }

    /// Returns what the objects of `set` retain in each of `group_count` groups of types (MEMPROF-061), or `None` as long as that is not known.
    /// `groups` has the groups of each type by its number.
    ///
    /// # Errors
    ///
    /// Returns [`MemoryQueryError::Analysis`] when `progress` is canceled or there is too little memory.
    pub fn retained_by_type_groups(
        &self,
        set: &HeapSet,
        groups: &NumberGroupsBuffer,
        group_count: usize,
        progress: &AnalysisProgress,
    ) -> Result<Option<Vec<u64>>, MemoryQueryError> {
        let Some(tree) = &self.tree else { return Ok(None) };
        let (told, marks, known) = (self.objects.objects.as_objects(), self.marks(set)?, groups.as_groups());
        let groups_of = |object: ObjectNumber| {
            let is_in_set = marks.as_ref().is_none_or(|bits| bits.contains(object.get()));
            let own = told.type_of(object).filter(|_| is_in_set).map_or(&[][..], |number| known.members_of(number.get()));
            own.iter().copied()
        };
        Ok(Some(tree.tree.as_tree().retained_by_group(&told, groups_of, group_count, progress)?))
    }

    /// Returns how many objects of `set` each part of the heap has, by [`HeapGeneration::place`] (MEMPROF-077).
    ///
    /// # Errors
    ///
    /// Returns [`MemoryQueryError::Analysis`] when `progress` is canceled.
    pub fn generation_totals(&self, set: &HeapSet, progress: &AnalysisProgress) -> Result<[TypeTotal; HeapGeneration::ALL.len()], MemoryQueryError> {
        let told = self.objects.objects.as_objects();
        let mut totals = [TypeTotal::default(); HeapGeneration::ALL.len()];
        for (place, object) in self.members(set)?.objects().enumerate() {
            check(place, progress)?;
            let generation = told.address_of(object).map_or(HeapGeneration::Other, |address| self.objects.stretches.generation_of(address));
            if let Some(total) = totals.get_mut(generation.place()) {
                total.object_count = total.object_count.saturating_add(1);
                total.bytes = total.bytes.saturating_add(told.size_of(object));
            }
        }
        Ok(totals)
    }

    /// Returns how full each part of the heap is (MEMPROF-068). Nothing counts as pinned as long as the roots are not known.
    ///
    /// # Errors
    ///
    /// Returns [`MemoryQueryError::Analysis`] when `progress` is canceled or there is too little memory.
    pub fn fill(&self, progress: &AnalysisProgress) -> Result<Vec<GenerationFill>, MemoryQueryError> {
        let none = ObjectSet::default();
        let pinned = self.links.as_ref().map_or(&none, |links| &links.pinned);
        Ok(GenerationFill::work_out(&self.objects.objects.as_objects(), &self.objects.stretches, pinned, progress)?)
    }

    /// Returns for each type how many of its objects no other object holds alone, and what these retain (MEMPROF-066).
    ///
    /// # Errors
    ///
    /// Returns [`MemoryQueryError::NotReady`] as long as the dominators are not known, and [`MemoryQueryError::Analysis`] when `progress` is canceled.
    pub fn outermost_by_type(&self, progress: &AnalysisProgress) -> Result<Vec<TypeTotal>, MemoryQueryError> {
        Ok(self.tree()?.tree.as_tree().outermost_by_type(&self.objects.objects.as_objects(), progress)?)
    }

    /// Returns the at most `count` objects of `set` that retain the most, the largest first (MEMPROF-067).
    ///
    /// # Errors
    ///
    /// Returns [`MemoryQueryError::NotReady`] as long as the dominators are not known, and [`MemoryQueryError::Analysis`] when `progress` is canceled.
    pub fn largest_of(&self, set: &HeapSet, count: usize, progress: &AnalysisProgress) -> Result<Vec<ObjectNumber>, MemoryQueryError> {
        let tree = self.tree()?.tree.as_tree();
        let mut largest: Vec<(u64, ObjectNumber)> = Vec::new();
        for (place, object) in self.members(set)?.objects().enumerate() {
            check(place, progress)?;
            let size = tree.retained_size(object);
            let behind = largest.iter().position(|(other, _)| size > *other).unwrap_or(largest.len());
            if behind < count {
                largest.insert(behind, (size, object));
                largest.truncate(count);
            }
        }
        Ok(largest.into_iter().map(|(_, object)| object).collect())
    }

    /// Finds the shortest path to `object` from each object with a root that leads to it (MEMPROF-083).
    ///
    /// # Errors
    ///
    /// Returns [`MemoryQueryError::NotReady`] as long as the references are not known, and [`MemoryQueryError::Analysis`] when `progress` is canceled or there
    /// is too little memory.
    pub fn paths_to_roots(&self, object: ObjectNumber, progress: &AnalysisProgress) -> Result<RootPaths, MemoryQueryError> {
        let links = self.known_links()?;
        Ok(RootPaths::find(object, &links.holders.as_groups(), &links.roots, progress)?)
    }
}

/// The references of a heap. These answer at once.
impl KeptHeap {
    /// Returns the numbers of the objects that `object` refers to, one several times when it has several references to it, once they are known (MEMPROF-081).
    pub fn references_of(&self, object: ObjectNumber) -> Option<&[u32]> {
        self.links.as_ref().map(|links| links.references.as_groups().members_of(object.get()))
    }

    /// Returns the numbers of the objects that refer to `object`, in order and one as often as it does, once they are known (MEMPROF-082).
    pub fn holders_of(&self, object: ObjectNumber) -> Option<&[u32]> {
        self.links.as_ref().map(|links| links.holders.as_groups().members_of(object.get()))
    }

    /// Returns the objects that refer to `object` and whose path of `paths` goes through it.
    pub fn branches_of(&self, object: ObjectNumber, paths: &RootPaths) -> Vec<ObjectNumber> {
        self.links.as_ref().map_or_default(|links| paths.branches(object, &links.holders.as_groups()).collect())
    }

    /// Returns whether a root holds `object`, directly or not, once that is known.
    pub fn is_held(&self, object: ObjectNumber) -> Option<bool> {
        self.tree.as_ref().map(|tree: &Arc<KeptTree>| tree.tree.as_tree().direct_dominator(object) != DirectDominator::Unheld)
    }
}

impl HeapSet {
    /// Creates the set of the objects in `set`.
    pub(crate) fn listed(set: ObjectSet<'static>) -> Self {
        Self(Members::Listed(Arc::new(ListedObjects(set))))
    }
}

/// Checks now and then, by the `place` of the object that is looked at, that nobody has canceled `progress`.
fn checked(place: usize, progress: &AnalysisProgress) -> Result<(), HeapSnapshotError> {
    if place.is_multiple_of(4096) && progress.is_canceled() { Err(HeapSnapshotError::Canceled) } else { Ok(()) }
}

/// Does what [`checked`] does for a caller with the error of a heap.
fn check(place: usize, progress: &AnalysisProgress) -> Result<(), MemoryQueryError> {
    checked(place, progress).map_err(MemoryQueryError::from)
}
