//! The [`AllocationRecord`], [`AllocationLimit`], [`SampledAllocation`] and [`CompiledMethod`] types.

use std::{
    collections::{HashMap, HashSet, hash_map::Entry},
    fmt,
    sync::Arc,
    time::Duration,
};

use crate::{
    AllocationSelection, AnalysisProgress, HeapSnapshotError,
    code_methods::CodeMethods,
    memory_room::push_into,
    numbers::{to_number, to_place},
};

/// Stands in the place of the parent of a place that has none.
pub(crate) const NO_PARENT: u32 = u32::MAX;

/// Of what a record can have no more, so that it takes in nothing after it (MEMPROF-097).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AllocationLimit {
    /// Samples.
    Samples,
    /// Different places in the calls.
    Places,
    /// Types.
    Types,
    /// Compiled methods.
    Methods,
    /// Memory, which the operating system did not give.
    Memory,
}

impl fmt::Display for AllocationLimit {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let limits = AllocationRecordLimits::default();
        let (count, what) = match self {
            Self::Samples => (limits.samples, "samples"),
            Self::Places => (limits.places, "different places in the calls"),
            Self::Types => (limits.types, "types"),
            Self::Methods => (limits.methods, "compiled methods"),
            Self::Memory => return formatter.write_str("there is no memory for more"),
        };
        write!(formatter, "there can be at most {count} {what}")
    }
}

/// How much a record can have.
#[derive(Debug, Clone, Copy)]
pub(crate) struct AllocationRecordLimits {
    /// How many samples.
    pub(crate) samples: usize,
    /// How many different places in the calls.
    pub(crate) places: usize,
    /// How many types.
    pub(crate) types: usize,
    /// How many compiled methods.
    pub(crate) methods: usize,
}

impl Default for AllocationRecordLimits {
    fn default() -> Self {
        Self { samples: 4_000_000, places: 4_000_000, types: 1_000_000, methods: 1_000_000 }
    }
}

/// An allocation that stands for the bytes of many.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SampledAllocation<'calls> {
    /// The session time at which it happened.
    pub time: Duration,
    /// The number by which the runtime names the type of the object.
    pub type_key: u64,
    /// The number of the thread.
    pub thread_id: u64,
    /// An address in the code of each method that was running, the one that allocated first. It is empty when nobody knows them.
    pub calls: &'calls [u64],
    /// How many bytes it stands for.
    pub bytes: u64,
}

/// The names of a method and where one of its compiled forms is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompiledMethod<'names> {
    /// The number by which the runtime names the method.
    pub key: u64,
    /// The number by which it names the module of the method.
    pub module_key: u64,
    /// The address at which the code begins.
    pub start: u64,
    /// How many bytes the code has.
    pub length: u32,
    /// The name of its type, with the namespace.
    pub type_name: &'names str,
    /// The namespace of its type.
    pub namespace: &'names str,
    /// Its own name.
    pub name: &'names str,
}

/// A sample as it is kept.
#[derive(Debug, Clone, Copy)]
pub(crate) struct KeptSample {
    /// The session time in nanoseconds.
    pub(crate) time: u64,
    /// The bytes that it stands for.
    pub(crate) bytes: u64,
    /// The place in the calls at which it happened.
    pub(crate) place: u32,
    /// The number of the type.
    pub(crate) type_number: u32,
}

/// A place in the calls. The one above it has a lower number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct CallPlace {
    /// The place of the call that led here, or [`NO_PARENT`] for the start of a thread.
    pub(crate) parent: u32,
    /// The number of the address in the code, or that of the thread at its start.
    pub(crate) code: u32,
}

/// A type of which there are samples.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct KeptType {
    /// The number by which the runtime names it.
    pub(crate) key: u64,
    /// Its name.
    pub(crate) name: Arc<str>,
}

/// A method that was named.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct KeptMethod {
    /// The number of its module.
    pub(crate) module_key: u64,
    /// The name of its type.
    pub(crate) type_name: Arc<str>,
    /// The namespace of that.
    pub(crate) namespace: Arc<str>,
    /// Its own name.
    pub(crate) name: Arc<str>,
}

/// Everything that was recorded about the allocations of one program, in bounded memory (MEMPROF-097).
///
/// Calls that lead to several allocations are kept once. When a limit is reached, nothing more is taken in and [`Self::limit`] says so.
#[derive(Debug, Default)]
pub struct AllocationRecord {
    /// How much there can be.
    limits: AllocationRecordLimits,
    /// The limit that was reached.
    reached: Option<AllocationLimit>,
    /// The samples, in the order in which they came.
    samples: Vec<KeptSample>,
    /// How many of them are from recordings before the present one.
    earlier_count: usize,
    /// The places in the calls.
    places: Vec<CallPlace>,
    /// The number of each place.
    place_numbers: HashMap<CallPlace, u32>,
    /// The numbers of the threads as the program has them.
    threads: Vec<u64>,
    /// The place of each of them in that list.
    thread_numbers: HashMap<u64, u32>,
    /// The types.
    types: Vec<KeptType>,
    /// The number of the present type with each key of the runtime.
    type_numbers: HashMap<u64, u32>,
    /// The methods.
    methods: Vec<KeptMethod>,
    /// The number of the present method with each key of the runtime.
    method_numbers: HashMap<u64, u32>,
    /// The names of the assemblies, by the keys of their modules.
    assemblies: HashMap<u64, Arc<str>>,
    /// The methods of the addresses.
    code: CodeMethods,
    /// The names, each once.
    names: HashSet<Arc<str>>,
}

impl AllocationRecord {
    /// Creates an empty record that takes in no more than `limits` say.
    #[cfg(test)]
    pub(crate) fn with_limits(limits: AllocationRecordLimits) -> Self {
        Self { limits, ..Self::default() }
    }

    /// Takes note that another recording begins, which [`Self::take_back`] can empty without those before.
    pub const fn begin_recording(&mut self) {
        self.earlier_count = self.samples.len();
    }

    /// Forgets the samples of the present recording.
    pub fn take_back(&mut self) {
        self.samples.truncate(self.earlier_count);
    }

    /// Returns how many samples there are.
    pub const fn sample_count(&self) -> usize {
        self.samples.len()
    }

    /// Returns the limit that was reached, after which nothing was taken in.
    pub const fn limit(&self) -> Option<AllocationLimit> {
        self.reached
    }

    /// Returns whether samples have calls whose methods are not known, and could still be named.
    pub fn has_unknown_methods(&self) -> bool {
        self.reached.is_none() && self.code.is_waiting()
    }

    /// Takes in that the runtime names the type with the number `key` `name`.
    pub fn take_type(&mut self, key: u64, name: &str) {
        let is_known = self.type_numbers.get(&key).and_then(|number| self.types.get(to_place(*number))).is_some_and(|known| &*known.name == name);
        if self.reached.is_none() && !is_known {
            self.add_type(key, name);
        }
    }

    /// Takes in `sample`.
    pub fn take_sample(&mut self, sample: &SampledAllocation<'_>) {
        if self.reached.is_some() {
            return;
        }
        if self.samples.len() >= self.limits.samples {
            return self.end_at(AllocationLimit::Samples);
        }
        let type_number = match self.type_numbers.get(&sample.type_key) {
            Some(number) => Some(*number),
            None => self.add_type(sample.type_key, ""),
        };
        let (Some(type_number), Some(place)) = (type_number, self.place(sample.thread_id, sample.calls)) else { return };
        let kept = KeptSample { time: nanoseconds(sample.time), bytes: sample.bytes, place, type_number };
        if push_into(&mut self.samples, kept).is_err() {
            self.end_at(AllocationLimit::Memory);
        }
    }

    /// Takes in the names of `method` and where its code is.
    pub fn take_method(&mut self, method: &CompiledMethod<'_>) {
        if self.reached.is_some() {
            return;
        }
        if self.methods.len() >= self.limits.methods || self.code.form_count() >= self.limits.methods {
            return self.end_at(AllocationLimit::Methods);
        }
        let known = self.method_numbers.get(&method.key).copied().filter(|number| {
            self.methods
                .get(to_place(*number))
                .is_some_and(|known| (&*known.type_name, &*known.name, known.module_key) == (method.type_name, method.name, method.module_key))
        });
        let number = known.unwrap_or_else(|| {
            let kept = KeptMethod {
                module_key: method.module_key,
                type_name: self.name(method.type_name),
                namespace: self.name(method.namespace),
                name: self.name(method.name),
            };
            let number = to_number(self.methods.len());
            self.methods.push(kept);
            self.method_numbers.insert(method.key, number);
            number
        });
        self.code.take_form(number, method.start, method.length);
    }

    /// Takes in that the module with the number `key` belongs to `assembly`.
    pub fn take_module(&mut self, key: u64, assembly: &str) {
        // A program cannot have more modules than methods, except to use up memory.
        if self.reached.is_none() && self.assemblies.len() < self.limits.methods {
            let assembly = self.name(assembly);
            self.assemblies.insert(key, assembly);
        }
    }

    /// Takes in that the runtime has told all methods that it has.
    pub fn finish_methods(&mut self) {
        self.code.finish_round();
    }

    /// Returns what was allocated from the session time `start` on and before `end`.
    ///
    /// # Errors
    ///
    /// Returns a [`HeapSnapshotError`] when there is too little memory or `progress` is canceled.
    pub fn select(&self, start: Duration, end: Duration, progress: &AnalysisProgress) -> Result<AllocationSelection, HeapSnapshotError> {
        AllocationSelection::from_record(self, nanoseconds(start)..nanoseconds(end), progress)
    }

    /// Returns the samples.
    pub(crate) fn samples(&self) -> &[KeptSample] {
        &self.samples
    }

    /// Returns the places in the calls.
    pub(crate) fn places(&self) -> &[CallPlace] {
        &self.places
    }

    /// Returns the number that the program has for the thread at `place` in the list.
    pub(crate) fn thread(&self, place: u32) -> u64 {
        self.threads.get(to_place(place)).copied().unwrap_or(0)
    }

    /// Returns the type with the number `number`.
    pub(crate) fn kept_type(&self, number: u32) -> Option<&KeptType> {
        self.types.get(to_place(number))
    }

    /// Returns the number of the method of the address with the number `code`.
    pub(crate) fn method_of_code(&self, code: u32) -> Option<u32> {
        self.code.method(code)
    }

    /// Returns the method with the number `number`.
    pub(crate) fn kept_method(&self, number: u32) -> Option<&KeptMethod> {
        self.methods.get(to_place(number))
    }

    /// Returns the name of the assembly of the module with the number `module_key`, if it is known.
    pub(crate) fn assembly(&self, module_key: u64) -> Option<&Arc<str>> {
        self.assemblies.get(&module_key).filter(|name| !name.is_empty())
    }

    /// Adds a type and returns its number, or `None` when there are too many.
    fn add_type(&mut self, key: u64, name: &str) -> Option<u32> {
        if self.types.len() >= self.limits.types {
            self.end_at(AllocationLimit::Types);
            return None;
        }
        let number = to_number(self.types.len());
        let name = self.name(name);
        self.types.push(KeptType { key, name });
        self.type_numbers.insert(key, number);
        Some(number)
    }

    /// Returns the place to which `calls` have led in the thread `thread_id`, or `None` when there are too many places.
    fn place(&mut self, thread_id: u64, calls: &[u64]) -> Option<u32> {
        let next_thread = to_number(self.threads.len());
        let thread = *self.thread_numbers.entry(thread_id).or_insert(next_thread);
        if thread == next_thread {
            self.threads.push(thread_id);
        }
        let mut place = self.child(NO_PARENT, thread)?;
        for address in calls.iter().rev() {
            let code = self.code.number(*address);
            place = self.child(place, code)?;
        }
        Some(place)
    }

    /// Returns the place of `code` below `parent`, or `None` when there are too many places.
    fn child(&mut self, parent: u32, code: u32) -> Option<u32> {
        let place = CallPlace { parent, code };
        let number = to_number(self.places.len());
        let has_room = self.place_numbers.try_reserve(1).is_ok();
        let limit = match self.place_numbers.entry(place) {
            Entry::Occupied(entry) => return Some(*entry.get()),
            Entry::Vacant(_) if self.places.len() >= self.limits.places => AllocationLimit::Places,
            Entry::Vacant(entry) if has_room && push_into(&mut self.places, place).is_ok() => {
                entry.insert(number);
                return Some(number);
            }
            Entry::Vacant(_) => AllocationLimit::Memory,
        };
        self.end_at(limit);
        None
    }

    /// Returns `name` as it is shared by everything that has it.
    fn name(&mut self, name: &str) -> Arc<str> {
        if let Some(known) = self.names.get(name) {
            return Arc::clone(known);
        }
        let shared: Arc<str> = Arc::from(name);
        self.names.insert(Arc::clone(&shared));
        shared
    }

    /// Takes note that nothing more is taken in, because of `limit`.
    const fn end_at(&mut self, limit: AllocationLimit) {
        self.reached = Some(limit);
    }
}

/// Returns `time` in nanoseconds, of which a session of 500 years has room.
fn nanoseconds(time: Duration) -> u64 {
    u64::try_from(time.as_nanos()).unwrap_or(u64::MAX)
}

#[cfg(test)]
#[path = "../tests/unit/allocation_record.rs"]
mod tests;
