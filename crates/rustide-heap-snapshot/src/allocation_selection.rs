//! The [`AllocationSelection`], [`AllocationRow`], [`CollectedRow`] and [`AllocationCaller`] types.

use std::{cmp::Reverse, collections::HashMap, ops::Range, sync::Arc};

use crate::{
    AllocationEstimate, AllocationFilter, AllocationGrouping, AllocationPart, AllocationRecord, AllocationSubject, AllocationTree, AnalysisProgress,
    HeapSnapshotError,
    allocation_record::{KeptMethod, NO_PARENT},
    allocation_tree::{TreeBuilder, TreeKind},
    memory_room::{filled, push_into, refused},
    numbers::{to_number, to_place},
};

/// The number of the method that stands for all that nobody has named.
const UNKNOWN_METHOD: u32 = 0;
/// The name of that method (MEMPROF-098).
const UNKNOWN_METHOD_NAME: &str = "unknown method";
/// The name of the part of a method that nobody has named, or whose assembly is not known.
const UNKNOWN_PART_NAME: &str = "unknown";
/// The name of the part with the types that have no namespace.
const NO_NAMESPACE_NAME: &str = "no namespace";

/// Who has called at a place, or where the calls have begun.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AllocationCaller {
    /// The thread with this number in the program.
    Thread(u64),
    /// The method with this number in the selection.
    Method(u32),
}

/// A row of a table of allocations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AllocationRow {
    /// What the row is about.
    pub subject: AllocationSubject,
    /// How much was allocated of it or by it.
    pub estimate: AllocationEstimate,
}

/// A type with what was allocated of it between two snapshots and what of that was collected (MEMPROF-095).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CollectedRow {
    /// The type.
    pub subject: AllocationSubject,
    /// How much was allocated.
    pub allocated: AllocationEstimate,
    /// How many bytes of that are not there any more. It is an estimate too.
    pub collected_bytes: u64,
}

/// A place in the calls.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SelectedPlace {
    /// The number of the place above it, which is lower, or [`NO_PARENT`].
    pub(crate) parent: u32,
    /// Who has called there.
    pub(crate) caller: AllocationCaller,
}

/// All allocations of one type at one place.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SelectedAllocation {
    /// The number of the place.
    pub(crate) place: u32,
    /// The number of the method that allocated.
    pub(crate) method: u32,
    /// The number of the type.
    type_number: u32,
    /// How much it was.
    pub(crate) estimate: AllocationEstimate,
}

/// A type in a selection.
#[derive(Debug, Clone)]
struct SelectedType {
    /// The number by which the runtime names it.
    key: u64,
    /// Its name.
    name: Arc<str>,
}

/// A method in a selection.
#[derive(Debug, Clone)]
struct SelectedMethod {
    /// Its name with that of its type.
    name: String,
    /// The numbers of the parts that it belongs to: its type, its namespace and its assembly.
    parts: [u32; 3],
}

/// The parts of one kind.
#[derive(Debug, Default)]
struct Parts {
    /// Their names.
    names: Vec<Arc<str>>,
    /// Their numbers by their names.
    numbers: HashMap<Arc<str>, u32>,
}

/// What was allocated in a stretch of time, put together so that every question about it is answered quickly (MEMPROF-092, MEMPROF-099).
///
/// It does not change when more is recorded. The questions take their time on a background thread and tell how far they are.
#[derive(Debug, Default)]
pub struct AllocationSelection {
    /// The places in the calls, each behind the one above it.
    places: Vec<SelectedPlace>,
    /// The allocations, of which no two have the same place and type.
    allocations: Vec<SelectedAllocation>,
    /// The types.
    types: Vec<SelectedType>,
    /// The methods.
    methods: Vec<SelectedMethod>,
    /// The types, namespaces and assemblies of the methods.
    parts: [Parts; 3],
    /// Everything together.
    total: AllocationEstimate,
}

/// The numbers that something of a record has in a selection, for what was needed so far.
type Renumbering = HashMap<u32, u32>;

impl AllocationSelection {
    /// Puts together the samples of `record` whose times are in `times`.
    pub(crate) fn from_record(record: &AllocationRecord, times: Range<u64>, progress: &AnalysisProgress) -> Result<Self, HeapSnapshotError> {
        let mut selection = Self::default();
        let unknown = [UNKNOWN_PART_NAME; 3].map(Arc::from);
        selection.add_method(UNKNOWN_METHOD_NAME.to_owned(), unknown);
        // The samples are looked at twice and the places once.
        let mut meter = progress.begin(record.samples().len().saturating_mul(2).saturating_add(record.places().len()))?;
        let mut chosen: Vec<(u64, u64)> = Vec::new();
        for sample in record.samples() {
            if times.contains(&sample.time) {
                push_into(&mut chosen, ((u64::from(sample.place) << 32) | u64::from(sample.type_number), sample.bytes))?;
            }
            meter.advance(1)?;
        }
        chosen.sort_unstable();
        let mut is_needed = filled(false, record.places().len())?;
        for (key, _) in &chosen {
            if let Some(needed) = is_needed.get_mut(to_place(high_half(*key))) {
                *needed = true;
            }
        }
        // Each place has a higher number than the one above it.
        for (place, call) in record.places().iter().enumerate().rev() {
            if is_needed.get(place).copied().unwrap_or(false)
                && let Some(above) = is_needed.get_mut(to_place(call.parent))
            {
                *above = true;
            }
        }
        let mut places = filled(NO_PARENT, record.places().len())?;
        let (mut methods, mut merged) = (Renumbering::new(), HashMap::new());
        for (place, call) in record.places().iter().enumerate() {
            meter.advance(1)?;
            if !is_needed.get(place).copied().unwrap_or(false) {
                continue;
            }
            let parent = places.get(to_place(call.parent)).copied().unwrap_or(NO_PARENT);
            let caller = if call.parent == NO_PARENT {
                AllocationCaller::Thread(record.thread(call.code))
            } else {
                AllocationCaller::Method(selection.method_of_code(record, call.code, &mut methods))
            };
            let next = to_number(selection.places.len());
            merged.try_reserve(1).map_err(|_| refused::<(u32, AllocationCaller, u32)>(selection.places.len()))?;
            let number = *merged.entry((parent, caller)).or_insert(next);
            if number == next {
                push_into(&mut selection.places, SelectedPlace { parent, caller })?;
            }
            if let Some(entry) = places.get_mut(place) {
                *entry = number;
            }
        }
        selection.take_samples(record, &chosen, &places)?;
        meter.finish();
        Ok(selection)
    }

    /// Returns how much was allocated by everything that `filter` lets through.
    ///
    /// # Errors
    ///
    /// Returns [`HeapSnapshotError::Canceled`] when `progress` is canceled.
    pub fn total(&self, filter: &AllocationFilter, progress: &AnalysisProgress) -> Result<AllocationEstimate, HeapSnapshotError> {
        if *filter == AllocationFilter::default() {
            return Ok(self.total);
        }
        let mut total = AllocationEstimate::default();
        self.for_each(filter, progress, |allocation| {
            total += allocation.estimate;
            Ok(())
        })?;
        Ok(total)
    }

    /// Returns a row for each type, method or part, as `grouping` says, that has allocations which `filter` lets through, the largest first.
    ///
    /// # Errors
    ///
    /// Returns a [`HeapSnapshotError`] when there is too little memory or `progress` is canceled.
    pub fn rows(&self, grouping: AllocationGrouping, filter: &AllocationFilter, progress: &AnalysisProgress) -> Result<Vec<AllocationRow>, HeapSnapshotError> {
        let count = match grouping {
            AllocationGrouping::Type => self.types.len(),
            AllocationGrouping::Method => self.methods.len(),
            AllocationGrouping::Part(kind) => self.parts_of(kind).names.len(),
        };
        let mut estimates = filled(AllocationEstimate::default(), count)?;
        self.for_each(filter, progress, |allocation| {
            let number = match grouping {
                AllocationGrouping::Type => allocation.type_number,
                AllocationGrouping::Method => allocation.method,
                AllocationGrouping::Part(kind) => self.part_of_method(allocation.method, kind),
            };
            if let Some(estimate) = estimates.get_mut(to_place(number)) {
                *estimate += allocation.estimate;
            }
            Ok(())
        })?;
        let mut rows = Vec::new();
        for (estimate, number) in estimates.into_iter().zip(0_u32..).filter(|(estimate, _)| estimate.sample_count > 0) {
            let subject = match grouping {
                AllocationGrouping::Type => AllocationSubject::Type(number),
                AllocationGrouping::Method => AllocationSubject::Method(number),
                AllocationGrouping::Part(kind) => AllocationSubject::Part(kind, number),
            };
            push_into(&mut rows, AllocationRow { subject, estimate })?;
        }
        rows.sort_unstable_by_key(|row| (Reverse(row.estimate.bytes), row.subject));
        Ok(rows)
    }

    /// Returns the calls from the start of each thread down to what `filter` lets through.
    ///
    /// # Errors
    ///
    /// Returns a [`HeapSnapshotError`] when there is too little memory or `progress` is canceled.
    pub fn calls(&self, filter: &AllocationFilter, progress: &AnalysisProgress) -> Result<AllocationTree, HeapSnapshotError> {
        self.downwards(TreeKind::Threads, filter, progress)
    }

    /// Returns the calls down to what `filter` lets through, those of all threads together.
    ///
    /// # Errors
    ///
    /// Returns a [`HeapSnapshotError`] when there is too little memory or `progress` is canceled.
    pub fn merged_calls(&self, filter: &AllocationFilter, progress: &AnalysisProgress) -> Result<AllocationTree, HeapSnapshotError> {
        self.downwards(TreeKind::Merged, filter, progress)
    }

    /// Returns the callers of what `filter` lets through, beginning with the methods that allocated.
    ///
    /// # Errors
    ///
    /// Returns a [`HeapSnapshotError`] when there is too little memory or `progress` is canceled.
    pub fn callers(&self, filter: &AllocationFilter, progress: &AnalysisProgress) -> Result<AllocationTree, HeapSnapshotError> {
        let own = self.own_by_place(filter, progress)?;
        let mut meter = progress.begin(own.len())?;
        let mut builder = TreeBuilder::default();
        for (estimate, place) in own.iter().zip(0_u32..) {
            meter.advance(1)?;
            if estimate.sample_count == 0 {
                continue;
            }
            let mut above = place;
            let mut row = NO_PARENT;
            while let Some(call) = self.places.get(to_place(above)) {
                let caller = match call.caller {
                    AllocationCaller::Method(_) => call.caller,
                    // An allocation without calls belongs to a method that nobody knows.
                    AllocationCaller::Thread(_) if row == NO_PARENT => AllocationCaller::Method(UNKNOWN_METHOD),
                    AllocationCaller::Thread(_) => break,
                };
                let Some(next) = builder.row(row, caller, None)? else { break };
                builder.add(next, *estimate, row == NO_PARENT);
                (row, above) = (next, call.parent);
                meter.advance(1)?;
            }
        }
        meter.finish();
        builder.finish()
    }

    /// Returns a row for each type with what was allocated of it and how much of that was collected, the largest first (MEMPROF-095). `new_bytes` returns how
    /// many bytes the new objects of the type have at the end, by the number with which the runtime names the type.
    ///
    /// # Errors
    ///
    /// Returns a [`HeapSnapshotError`] when there is too little memory or `progress` is canceled.
    pub fn collected(&self, new_bytes: impl Fn(u64) -> u64, progress: &AnalysisProgress) -> Result<Vec<CollectedRow>, HeapSnapshotError> {
        let rows = self.rows(AllocationGrouping::Type, &AllocationFilter::default(), progress)?;
        Ok(rows
            .into_iter()
            .map(|AllocationRow { subject, estimate }| {
                let new_bytes = self.type_key(subject).map_or(0, &new_bytes);
                CollectedRow { subject, allocated: estimate, collected_bytes: estimate.bytes.saturating_sub(new_bytes) }
            })
            .collect())
    }

    /// Returns the name of `subject`. That of a place is the one of its method, and empty at the start of a thread.
    pub fn name(&self, subject: AllocationSubject) -> &str {
        match subject {
            AllocationSubject::Type(number) => self.types.get(to_place(number)).map_or("", |selected| &selected.name),
            AllocationSubject::Method(number) => self.methods.get(to_place(number)).map_or("", |method| &method.name),
            AllocationSubject::Part(kind, number) => self.parts_of(kind).names.get(to_place(number)).map_or("", |name| name),
            AllocationSubject::Place(number) => match self.places.get(to_place(number)).map(|place| place.caller) {
                Some(AllocationCaller::Method(method)) => self.name(AllocationSubject::Method(method)),
                Some(AllocationCaller::Thread(_)) | None => "",
            },
        }
    }

    /// Returns whether `subject` is one of this selection.
    pub fn contains(&self, subject: AllocationSubject) -> bool {
        let (number, count) = match subject {
            AllocationSubject::Type(number) => (number, self.types.len()),
            AllocationSubject::Method(number) => (number, self.methods.len()),
            AllocationSubject::Part(kind, number) => (number, self.parts_of(kind).names.len()),
            AllocationSubject::Place(number) => (number, self.places.len()),
        };
        to_place(number) < count
    }

    /// Returns the number by which the runtime names the type `subject`, or `None` when that is no type.
    fn type_key(&self, subject: AllocationSubject) -> Option<u64> {
        let AllocationSubject::Type(number) = subject else { return None };
        self.types.get(to_place(number)).map(|selected| selected.key)
    }

    /// Returns the calls from above as `kind` says.
    fn downwards(&self, kind: TreeKind, filter: &AllocationFilter, progress: &AnalysisProgress) -> Result<AllocationTree, HeapSnapshotError> {
        let own = self.own_by_place(filter, progress)?;
        let mut below = own.clone();
        for (place, call) in self.places.iter().enumerate().rev() {
            let estimate = below.get(place).copied().unwrap_or_default();
            if let Some(above) = below.get_mut(to_place(call.parent)) {
                *above += estimate;
            }
        }
        let mut meter = progress.begin(self.places.len())?;
        let mut builder = TreeBuilder::default();
        let mut rows = filled(NO_PARENT, self.places.len())?;
        for (number, call) in (0_u32..).zip(&self.places) {
            meter.advance(1)?;
            let place = to_place(number);
            let (own, below) = (own.get(place).copied().unwrap_or_default(), below.get(place).copied().unwrap_or_default());
            if below.sample_count == 0 {
                continue;
            }
            let (caller, is_start) = match (call.caller, kind) {
                (AllocationCaller::Thread(_), TreeKind::Merged) => (AllocationCaller::Method(UNKNOWN_METHOD), true),
                (AllocationCaller::Thread(_) | AllocationCaller::Method(_), TreeKind::Threads | TreeKind::Merged) => (call.caller, false),
            };
            // Without the threads their starts have a row only for what has no calls, and nothing stands below it.
            if is_start && own.sample_count == 0 {
                continue;
            }
            let above = rows.get(to_place(call.parent)).copied().unwrap_or(NO_PARENT);
            let named_place = (kind == TreeKind::Threads).then_some(number);
            let Some(row) = builder.row(above, caller, named_place)? else { continue };
            builder.add(row, if is_start { own } else { below }, false);
            builder.add_own(row, own);
            if let Some(entry) = rows.get_mut(place).filter(|_| !is_start) {
                *entry = row;
            }
        }
        meter.finish();
        builder.finish()
    }

    /// Returns for each place how much `filter` lets through of what was allocated there.
    fn own_by_place(&self, filter: &AllocationFilter, progress: &AnalysisProgress) -> Result<Vec<AllocationEstimate>, HeapSnapshotError> {
        let mut own = filled(AllocationEstimate::default(), self.places.len())?;
        self.for_each(filter, progress, |allocation| {
            if let Some(estimate) = own.get_mut(to_place(allocation.place)) {
                *estimate += allocation.estimate;
            }
            Ok(())
        })?;
        Ok(own)
    }

    /// Calls `take` with each allocation that `filter` lets through.
    fn for_each(
        &self,
        filter: &AllocationFilter,
        progress: &AnalysisProgress,
        mut take: impl FnMut(&SelectedAllocation) -> Result<(), HeapSnapshotError>,
    ) -> Result<(), HeapSnapshotError> {
        let mut meter = progress.begin(self.allocations.len())?;
        for allocation in &self.allocations {
            meter.advance(1)?;
            let is_chosen = filter.of.is_none_or(|subject| self.is_about(allocation, subject));
            if is_chosen && !filter.without.iter().any(|subject| self.is_about(allocation, *subject)) {
                take(allocation)?;
            }
        }
        meter.finish();
        Ok(())
    }

    /// Returns whether `allocation` belongs to `subject`.
    fn is_about(&self, allocation: &SelectedAllocation, subject: AllocationSubject) -> bool {
        match subject {
            AllocationSubject::Type(number) => allocation.type_number == number,
            AllocationSubject::Method(number) => allocation.method == number,
            AllocationSubject::Part(kind, number) => self.part_of_method(allocation.method, kind) == number,
            AllocationSubject::Place(number) => allocation.place == number,
        }
    }

    /// Puts `chosen` together, which are samples in the order of their places and types, each as both in one number and its bytes. `places` has the number of
    /// each place of `record` here.
    fn take_samples(&mut self, record: &AllocationRecord, chosen: &[(u64, u64)], places: &[u32]) -> Result<(), HeapSnapshotError> {
        let mut types = Renumbering::new();
        let mut together: HashMap<(u32, u32), AllocationEstimate> = HashMap::new();
        for same in chosen.chunk_by(|(key, _), (next, _)| key == next) {
            let Some((key, _)) = same.first() else { continue };
            let place = places.get(to_place(high_half(*key))).copied().unwrap_or(NO_PARENT);
            let type_number = self.type_of_record(record, low_half(*key), &mut types);
            let mut estimate = AllocationEstimate::default();
            for (_, bytes) in same {
                estimate += AllocationEstimate { bytes: *bytes, sample_count: 1 };
            }
            self.total += estimate;
            together.try_reserve(1).map_err(|_| refused::<SelectedAllocation>(together.len()))?;
            // Several addresses in the same method are one place here.
            *together.entry((place, type_number)).or_default() += estimate;
        }
        for ((place, type_number), estimate) in together {
            let method = match self.places.get(to_place(place)).map(|place| place.caller) {
                Some(AllocationCaller::Method(method)) => method,
                Some(AllocationCaller::Thread(_)) | None => UNKNOWN_METHOD,
            };
            push_into(&mut self.allocations, SelectedAllocation { place, method, type_number, estimate })?;
        }
        Ok(())
    }

    /// Returns the number here of the type with the number `number` in `record`.
    fn type_of_record(&mut self, record: &AllocationRecord, number: u32, types: &mut Renumbering) -> u32 {
        *types.entry(number).or_insert_with(|| {
            let (key, name) = record.kept_type(number).map_or_else(|| (0, Arc::from("")), |kept| (kept.key, Arc::clone(&kept.name)));
            self.types.push(SelectedType { key, name });
            to_number(self.types.len() - 1)
        })
    }

    /// Returns the number here of the method that has the address with the number `code` in `record`.
    fn method_of_code(&mut self, record: &AllocationRecord, code: u32, methods: &mut Renumbering) -> u32 {
        let Some(number) = record.method_of_code(code) else { return UNKNOWN_METHOD };
        if let Some(known) = methods.get(&number) {
            return *known;
        }
        let Some(KeptMethod { module_key, type_name, namespace, name }) = record.kept_method(number) else { return UNKNOWN_METHOD };
        let namespace = if namespace.is_empty() { Arc::from(NO_NAMESPACE_NAME) } else { Arc::clone(namespace) };
        let assembly = record.assembly(*module_key).map_or_else(|| Arc::from(UNKNOWN_PART_NAME), Arc::clone);
        let full_name = if type_name.is_empty() { name.as_ref().to_owned() } else { format!("{type_name}.{name}") };
        let added = self.add_method(full_name, [Arc::clone(type_name), namespace, assembly]);
        methods.insert(number, added);
        added
    }

    /// Adds the method `name`, which is in the parts with the names `parts`, and returns its number.
    fn add_method(&mut self, name: String, parts: [Arc<str>; 3]) -> u32 {
        let mut numbers = [0; 3];
        for ((number, name), parts) in numbers.iter_mut().zip(parts).zip(&mut self.parts) {
            *number = parts.number(name);
        }
        self.methods.push(SelectedMethod { name, parts: numbers });
        to_number(self.methods.len() - 1)
    }

    /// Returns the parts of the kind `kind`.
    const fn parts_of(&self, kind: AllocationPart) -> &Parts {
        let [types, namespaces, assemblies] = &self.parts;
        match kind {
            AllocationPart::Type => types,
            AllocationPart::Namespace => namespaces,
            AllocationPart::Assembly => assemblies,
        }
    }

    /// Returns the number of the part of the kind `kind` that `method` is in.
    fn part_of_method(&self, method: u32, kind: AllocationPart) -> u32 {
        let [of_type, of_namespace, of_assembly] = self.methods.get(to_place(method)).map_or([0; 3], |method| method.parts);
        match kind {
            AllocationPart::Type => of_type,
            AllocationPart::Namespace => of_namespace,
            AllocationPart::Assembly => of_assembly,
        }
    }
}

impl Parts {
    /// Returns the number of the part `name`, which is added when it is not there.
    fn number(&mut self, name: Arc<str>) -> u32 {
        let next = to_number(self.names.len());
        let number = *self.numbers.entry(Arc::clone(&name)).or_insert(next);
        if number == next {
            self.names.push(name);
        }
        number
    }
}

/// Returns the upper half of `number`.
fn high_half(number: u64) -> u32 {
    u32::try_from(number >> 32).unwrap_or(u32::MAX)
}

/// Returns the lower half of `number`.
fn low_half(number: u64) -> u32 {
    u32::try_from(number & u64::from(u32::MAX)).unwrap_or(u32::MAX)
}

#[cfg(test)]
#[path = "../tests/unit/allocation_selection.rs"]
mod tests;
