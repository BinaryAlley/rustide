//! The [`FakeHeapTrace`] and [`FakeHeapStep`] types.

use std::{collections::BTreeMap, mem};

use crate::{
    HeapPart, ObjectAddress, RuntimeMethodId, RuntimeModuleId, RuntimeTypeId, ToldGeneration, ToldObject, ToldRoot, ToldRootKind, ToldStaticField, ToldType,
    ToldWeakPair,
    fixtures::{FakeTrace, FakeTraceEvent, NumberedTraceEvent, fake_trace::text},
};

/// The name of the runtime's own provider of events.
const RUNTIME_PROVIDER: &str = "Microsoft-Windows-DotNETRuntime";
/// Another provider, of which every stream of a runtime has an event.
const OTHER_PROVIDER: &str = "Microsoft-DotNETCore-EventPipe";
/// What is added to the number of an event for the number of its kind when it is of [`OTHER_PROVIDER`].
const OTHER_KINDS: u32 = 1_000;
/// The events that a stream describes, each with its version.
const DESCRIBED_EVENTS: [(u32, u32); 15] = [
    (1, 2),
    (2, 1),
    (3, 1),
    (9, 1),
    (15, 0),
    (16, 0),
    (17, 0),
    (18, 0),
    (19, 0),
    (21, 0),
    (22, 0),
    (23, 0),
    (38, 0),
    (205, 4),
    (FakeHeapStep::UNKNOWN_EVENT, 0),
];
/// How many bytes of events a block has before the next one begins, as a runtime makes them.
const FULL_BLOCK: usize = 60_000;
/// The instance of the runtime, which most events name.
const INSTANCE: [u8; 2] = [9, 0];

/// Something that happens in a [`FakeHeapTrace`]: an event with the fields that a runtime sends, or something about the thread that writes the events.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FakeHeapStep {
    /// The runtime begins to stop the threads of the program.
    Suspending,
    /// The threads of the program go on.
    Resumed,
    /// A garbage collection starts.
    CollectionStarted {
        /// Its number.
        number: u32,
        /// The oldest generation that it collects.
        generation: u32,
        /// Why: 1 when it was asked for.
        reason: u32,
        /// How: 0 when the program stands still for it, 1 when it runs in the background.
        manner: u32,
    },
    /// The garbage collection with this number ends.
    CollectionEnded(u32),
    /// Some types.
    Types(Vec<ToldType>),
    /// The block of objects with this number.
    Objects(u32, Vec<ToldObject>),
    /// The block of references with this number.
    References(u32, Vec<ObjectAddress>),
    /// The block of roots with this number.
    Roots(u32, Vec<ToldRoot>),
    /// Some static fields.
    StaticFields(Vec<ToldStaticField>),
    /// The block of pairs of weak tables with this number.
    WeakPairs(u32, Vec<ToldWeakPair>),
    /// A stretch of the heap.
    Generation(ToldGeneration),
    /// The event of the runtime with this number and these fields.
    Event(u32, Vec<u8>),
    /// The event of another provider with this number and these fields.
    EventOfAnotherProvider(u32, Vec<u8>),
    /// The thread writes this many events that never arrive.
    Lost(u32),
    /// All that follows is written by the thread with this number.
    OnThread(u64),
    /// The next event of the thread has this number.
    NumberFrom(u32),
    /// The clock of the runtime shows this many milliseconds since the start of the stream.
    At(i64),
    /// A sequence point that is right for all threads.
    SequencePoint,
    /// A sequence point with these threads and numbers.
    SequencePointWith(Vec<(u64, u32)>),
    /// A sequence point that is right for all threads and says that nothing follows that has happened before now.
    Settled,
    /// An object of the stream with this name that says that it has this many bytes, and has none.
    EmptyPart(&'static str, i32),
}

impl FakeHeapStep {
    /// The number of the collection in [`Self::small_heap`].
    pub const COLLECTION: u32 = 7;
    /// The number of an event that every stream describes and no reader knows.
    pub const UNKNOWN_EVENT: u32 = 555;

    /// Returns all that a runtime tells of a small heap, in the order in which a runtime of .NET 11 was seen to tell it: three objects in two blocks, whose
    /// three references are in two blocks that are divided elsewhere.
    pub fn small_heap() -> Vec<Self> {
        let [first, second, third] = Self::small_heap_objects();
        let [types, roots, static_fields, weak_pairs] = [Self::types(), Self::roots(), Self::static_fields(), Self::WeakPairs(0, Self::small_heap_pairs())];
        let targets = [second.address, third.address, third.address];
        vec![
            Self::At(100),
            Self::Suspending,
            Self::At(200),
            Self::full_collection(Self::COLLECTION),
            types,
            static_fields,
            Self::Objects(0, vec![first, second]),
            Self::References(0, targets[..1].to_vec()),
            roots,
            weak_pairs,
            Self::Objects(1, vec![third]),
            Self::References(1, targets[1..].to_vec()),
            Self::At(700),
            Self::CollectionEnded(Self::COLLECTION),
            Self::At(900),
            Self::Resumed,
            Self::SequencePoint,
        ]
    }

    /// Returns [`Self::small_heap`] up to the end of its collection, which is not told.
    pub fn unfinished_small_heap() -> Vec<Self> {
        Self::small_heap().into_iter().take_while(|step| !step.is_collection_end()).collect()
    }

    /// Returns [`Self::small_heap`] without the steps for which `is_missing` holds.
    pub fn small_heap_without(is_missing: impl Fn(&Self) -> bool) -> Vec<Self> {
        Self::small_heap().into_iter().filter(|step| !is_missing(step)).collect()
    }

    /// Returns [`Self::small_heap`] with `added` before the first step for which `is_place` holds.
    ///
    /// # Panics
    ///
    /// When it holds for none, so that no test passes without what it adds.
    pub fn small_heap_with(added: &[Self], is_place: impl Fn(&Self) -> bool) -> Vec<Self> {
        let mut steps = Self::small_heap();
        let place = steps.iter().position(is_place).unwrap_or(steps.len());
        assert!(place < steps.len(), "the small heap has no such step");
        steps.splice(place..place, added.iter().cloned());
        steps
    }

    /// Returns the file into which the reader of a dump writes `steps`, of a program of 64 bits: the number, the length and the fields of each.
    pub fn file_of(steps: &[Self]) -> Vec<u8> {
        let events = steps.iter().filter_map(|step| step.event(8));
        let records = events.map(|(number, fields)| {
            let (kind, length) = (u8::try_from(number).unwrap_or(u8::MAX), u32::try_from(fields.len()).unwrap_or(u32::MAX));
            [&[kind][..], &length.to_le_bytes(), &fields].concat()
        });
        records.collect::<Vec<_>>().concat()
    }

    /// Returns whether this is the end of a collection.
    pub const fn is_collection_end(&self) -> bool {
        matches!(self, Self::CollectionEnded(_))
    }

    /// Returns whether this is the first block of objects.
    pub const fn is_first_objects(&self) -> bool {
        matches!(self, Self::Objects(0, _))
    }

    /// Returns the objects of [`Self::small_heap`]. The first refers to the second and the third, the second to the third.
    pub fn small_heap_objects() -> [ToldObject; 3] {
        let object = |address, size, type_id, reference_count| ToldObject {
            address: ObjectAddress::new(address),
            size,
            type_id: RuntimeTypeId::new(type_id),
            reference_count,
        };
        [object(0x2000, 32, 0x10, 2), object(0x2020, 24, 0x11, 1), object(0x3000, 200_000, 0x12, 0)]
    }

    /// Returns the pairs of weak tables of [`Self::small_heap`].
    pub fn small_heap_pairs() -> Vec<ToldWeakPair> {
        vec![ToldWeakPair { key: ObjectAddress::new(0x2000), value: ObjectAddress::new(0x2020) }]
    }

    /// Returns the start of the collection `number` that is like the one of a snapshot: of all generations, asked for and not in the background.
    pub const fn full_collection(number: u32) -> Self {
        Self::CollectionStarted { number, generation: 2, reason: 1, manner: 0 }
    }

    /// Returns the start of the collection `number` of the generations up to `generation`, for which the program stands still.
    pub const fn blocking_collection(number: u32, generation: u32) -> Self {
        Self::CollectionStarted { number, generation, reason: 0, manner: 0 }
    }

    /// Returns the start of the collection `number` in the background.
    pub const fn background_collection(number: u32) -> Self {
        Self::CollectionStarted { number, generation: 2, reason: 0, manner: 1 }
    }

    /// Returns the end of the collection `number` of the generations up to `generation`.
    pub fn end_of_collection(number: u32, generation: u32) -> Self {
        Self::Event(2, [&number.to_le_bytes()[..], &generation.to_le_bytes(), &INSTANCE].concat())
    }

    /// Returns the block `index` of stretches that stayed where they were, each with its start and length, in a program of 64 bits.
    pub fn staying(index: u32, stretches: &[(u64, u64)]) -> Self {
        Self::Event(21, numbered(index, stretches, |(start, length)| [*start, *length].into_iter().flat_map(u64::to_le_bytes).collect()))
    }

    /// Returns the block `index` of stretches that were moved, each with its old start, new start and length, in a program of 64 bits.
    pub fn moved(index: u32, stretches: &[(u64, u64, u64)]) -> Self {
        Self::Event(22, numbered(index, stretches, |(from, to, length)| [*from, *to, *length].into_iter().flat_map(u64::to_le_bytes).collect()))
    }

    /// Returns the summary of a collection that has moved objects or not.
    pub fn summary(has_moved: bool) -> Self {
        Self::Event(205, [vec![0; 24], (u32::from(has_moved) << 1).to_le_bytes().to_vec(), INSTANCE.to_vec()].concat())
    }

    /// Returns the `length` bytes from `start` on as a stretch of `part`.
    pub const fn stretch(part: HeapPart, start: u64, length: u64) -> Self {
        Self::Generation(ToldGeneration { part, start: ObjectAddress::new(start), length })
    }

    /// Returns the types of [`Self::small_heap`].
    fn types() -> Self {
        let told = |id, name: &str| ToldType {
            id: RuntimeTypeId::new(id),
            module_id: RuntimeModuleId::new(0x90),
            name: name.to_owned(),
            is_array: false,
            is_delegate: false,
            has_finalizer: false,
        };
        Self::Types(vec![
            told(0x10, "System.Collections.Generic.List`1[Shop.Größe]"),
            ToldType { is_delegate: true, ..told(0x11, "System.Action") },
            ToldType { is_array: true, ..told(0x12, "Shop.Order[]") },
            ToldType { has_finalizer: true, ..told(0x13, "Shop.OpenFile") },
        ])
    }

    /// Returns the roots of [`Self::small_heap`], one of each kind and with each flag.
    fn roots() -> Self {
        let root = |kind| ToldRoot {
            object: ObjectAddress::new(0x2000),
            kind,
            is_pinning: false,
            is_weak: false,
            is_interior: false,
            is_counted: false,
            method: None,
        };
        let method = Some(RuntimeMethodId::new(0x7001));
        Self::Roots(
            0,
            vec![
                ToldRoot { method, ..root(ToldRootKind::LocalVariable) },
                ToldRoot { method, is_interior: true, ..root(ToldRootKind::LocalVariable) },
                root(ToldRootKind::LocalVariable),
                root(ToldRootKind::Finalizer),
                root(ToldRootKind::Handle),
                ToldRoot { is_pinning: true, ..root(ToldRootKind::Handle) },
                ToldRoot { is_weak: true, ..root(ToldRootKind::Handle) },
                ToldRoot { is_counted: true, ..root(ToldRootKind::Handle) },
                root(ToldRootKind::Other),
            ],
        )
    }

    /// Returns the static fields of [`Self::small_heap`].
    fn static_fields() -> Self {
        let field = |name: &str, is_of_thread| ToldStaticField {
            object: ObjectAddress::new(0x2000),
            type_id: RuntimeTypeId::new(0x10),
            name: name.to_owned(),
            is_of_thread,
        };
        Self::StaticFields(vec![field("s_orders", false), field("t_größe", true)])
    }

    /// Returns the number of the event and its fields, in a program whose addresses have `address_length` bytes, or `None` when this is no event.
    fn event(&self, address_length: usize) -> Option<(u32, Vec<u8>)> {
        let address = |value: u64| value.to_le_bytes().into_iter().take(address_length).collect::<Vec<u8>>();
        let two_addresses = |pair: &ToldWeakPair| [address(pair.key.get()), address(pair.value.get()), address(0x6000)].concat();
        let event = match self {
            Self::Suspending => (9, [&1_u32.to_le_bytes()[..], &0_u32.to_le_bytes(), &INSTANCE].concat()),
            Self::Resumed => (3, INSTANCE.to_vec()),
            Self::CollectionStarted { number, generation, reason, manner } => {
                let fields = [number, generation, reason, manner].into_iter().flat_map(|field| field.to_le_bytes());
                (1, fields.chain(INSTANCE).chain([0; 8]).collect())
            }
            Self::CollectionEnded(number) => (2, [&number.to_le_bytes()[..], &2_u32.to_le_bytes(), &INSTANCE].concat()),
            Self::Types(types) => (15, [counted(types.len()), INSTANCE.to_vec(), types.iter().flat_map(type_fields).collect()].concat()),
            Self::Objects(index, objects) => {
                let fields = |object: &ToldObject| {
                    let numbers = [object.size, object.type_id.get(), object.reference_count];
                    [address(object.address.get()), numbers.into_iter().flat_map(u64::to_le_bytes).collect()].concat()
                };
                (18, numbered(*index, objects, fields))
            }
            // The four bytes behind each stand for the field, which a runtime does not tell (MEMPROF-112).
            Self::References(index, targets) => (19, numbered(*index, targets, |target| [address(target.get()), vec![0; 4]].concat())),
            Self::Roots(index, roots) => {
                let fields = |root: &ToldRoot| {
                    let (kind, flags, origin) = root_fields(root);
                    [address(root.object.get()), vec![kind], flags.to_le_bytes().to_vec(), address(origin)].concat()
                };
                (16, numbered(*index, roots, fields))
            }
            Self::StaticFields(fields) => {
                (38, [counted(fields.len()), vec![0; 8], INSTANCE.to_vec(), fields.iter().flat_map(static_field_fields).collect()].concat())
            }
            Self::WeakPairs(index, pairs) => (17, numbered(*index, pairs, two_addresses)),
            Self::Generation(told) => {
                let reserved = told.length.saturating_mul(2);
                let lengths = [told.length, reserved].into_iter().flat_map(u64::to_le_bytes).collect();
                (23, [vec![part_number(told.part)], address(told.start.get()), lengths, INSTANCE.to_vec()].concat())
            }
            Self::Event(number, fields) => (*number, fields.clone()),
            Self::EventOfAnotherProvider(number, fields) => (OTHER_KINDS + number, fields.clone()),
            Self::Lost(_)
            | Self::OnThread(_)
            | Self::NumberFrom(_)
            | Self::At(_)
            | Self::SequencePoint
            | Self::SequencePointWith(_)
            | Self::Settled
            | Self::EmptyPart(..) => {
                return None;
            }
        };
        Some(event)
    }
}

/// Writes [`FakeHeapStep`]s as a .NET runtime does, from the public description of its events. Numbers the events of each thread.
#[derive(Debug)]
pub struct FakeHeapTrace {
    /// The stream so far.
    trace: FakeTrace,
    /// How many bytes an address has.
    address_length: usize,
    /// The events that are not in the stream yet.
    waiting: Vec<NumberedTraceEvent>,
    /// How many bytes they have.
    waiting_length: usize,
    /// The thread that writes.
    thread_id: u64,
    /// The time in milliseconds, which are the ticks of this clock.
    now: i64,
    /// The number of the last event of each thread, whether it arrives or not.
    last_numbers: BTreeMap<u64, u32>,
}

impl FakeHeapTrace {
    /// The thread that writes the events when no step says otherwise.
    pub const THREAD_ID: u64 = 43_544;

    /// Creates a stream of a program whose addresses have `address_length` bytes, with a description of every event.
    pub fn new(address_length: u8) -> Self {
        let mut trace = FakeTrace::with_address_length(0, 1_000, i32::from(address_length));
        for (event, version) in DESCRIBED_EVENTS {
            trace = trace.with_kind(event, RUNTIME_PROVIDER, event, version).with_kind(OTHER_KINDS + event, OTHER_PROVIDER, event, version);
        }
        Self {
            trace,
            address_length: usize::from(address_length),
            waiting: Vec::new(),
            waiting_length: 0,
            thread_id: Self::THREAD_ID,
            now: 0,
            last_numbers: BTreeMap::new(),
        }
    }

    /// Adds `steps`, one after the other.
    #[must_use]
    pub fn with_steps(mut self, steps: &[FakeHeapStep]) -> Self {
        for step in steps {
            if let Some((kind, payload)) = step.event(self.address_length) {
                self.write(kind, payload);
            } else {
                self.take(step);
            }
        }
        self
    }

    /// Returns the stream, which goes on.
    pub fn into_bytes(self) -> Vec<u8> {
        self.flushed().trace.into_bytes()
    }

    /// Writes an event of the kind `kind`.
    fn write(&mut self, kind: u32, payload: Vec<u8>) {
        if self.waiting_length + payload.len() > FULL_BLOCK {
            self.flush();
        }
        self.waiting_length += payload.len();
        let number = self.count(1);
        self.waiting.push(NumberedTraceEvent { thread_id: self.thread_id, number, event: FakeTraceEvent { kind, ticks: self.now, payload } });
    }

    /// Does what a step says that is no event.
    fn take(&mut self, step: &FakeHeapStep) {
        match step {
            FakeHeapStep::Lost(count) => {
                self.count(*count);
            }
            FakeHeapStep::OnThread(thread_id) => self.thread_id = *thread_id,
            FakeHeapStep::NumberFrom(number) => {
                self.last_numbers.insert(self.thread_id, number.wrapping_sub(1));
            }
            FakeHeapStep::At(now) => self.now = *now,
            FakeHeapStep::SequencePoint => {
                let last_numbers = self.last_numbers.iter().map(|(thread_id, number)| (*thread_id, *number)).collect::<Vec<_>>();
                self.change(|trace| trace.with_sequence_point(&last_numbers));
            }
            FakeHeapStep::Settled => {
                let last_numbers = self.last_numbers.iter().map(|(thread_id, number)| (*thread_id, *number)).collect::<Vec<_>>();
                let now = self.now;
                self.change(|trace| trace.with_sequence_point_at(now, &last_numbers));
            }
            FakeHeapStep::SequencePointWith(last_numbers) => self.change(|trace| trace.with_sequence_point(last_numbers)),
            FakeHeapStep::EmptyPart(name, size) => self.change(|trace| trace.with_object_of_size(name, *size, &[])),
            FakeHeapStep::Suspending
            | FakeHeapStep::Resumed
            | FakeHeapStep::CollectionStarted { .. }
            | FakeHeapStep::CollectionEnded(_)
            | FakeHeapStep::Types(_)
            | FakeHeapStep::Objects(..)
            | FakeHeapStep::References(..)
            | FakeHeapStep::Roots(..)
            | FakeHeapStep::StaticFields(_)
            | FakeHeapStep::WeakPairs(..)
            | FakeHeapStep::Generation(_)
            | FakeHeapStep::Event(..)
            | FakeHeapStep::EventOfAnotherProvider(..) => {}
        }
    }

    /// Lets the thread that writes count `count` events, and returns the number of the last one.
    fn count(&mut self, count: u32) -> u32 {
        let last = self.last_numbers.entry(self.thread_id).or_default();
        *last = last.wrapping_add(count);
        *last
    }

    /// Returns this with every event in the stream.
    fn flushed(mut self) -> Self {
        self.flush();
        self
    }

    /// Writes the events that wait as one block.
    fn flush(&mut self) {
        self.waiting_length = 0;
        let events = mem::take(&mut self.waiting);
        if !events.is_empty() {
            self.change_trace(|trace| trace.with_numbered_events(&events));
        }
    }

    /// Writes the events that wait, and then changes the stream by `change`.
    fn change(&mut self, change: impl FnOnce(FakeTrace) -> FakeTrace) {
        self.flush();
        self.change_trace(change);
    }

    /// Changes the stream by `change`.
    fn change_trace(&mut self, change: impl FnOnce(FakeTrace) -> FakeTrace) {
        let trace = mem::replace(&mut self.trace, FakeTrace::new(0, 1));
        self.trace = change(trace);
    }
}

/// Returns `count` in the form in which events have it.
fn counted(count: usize) -> Vec<u8> {
    u32::try_from(count).unwrap_or(u32::MAX).to_le_bytes().to_vec()
}

/// Returns the fields of an event with the number `index` that has the fields of `entries` one after the other.
fn numbered<Entry>(index: u32, entries: &[Entry], fields: impl Fn(&Entry) -> Vec<u8>) -> Vec<u8> {
    [index.to_le_bytes().to_vec(), counted(entries.len()), INSTANCE.to_vec(), entries.iter().flat_map(fields).collect()].concat()
}

/// Returns the fields of a type. An array names the type of its elements behind its own name.
fn type_fields(told: &ToldType) -> Vec<u8> {
    let flags = u32::from(told.is_delegate) | (u32::from(told.has_finalizer) << 1) | (u32::from(told.is_array) << 3) | (u32::from(told.is_array) << 8);
    let mut bytes = [told.id.get(), told.module_id.get()].into_iter().flat_map(u64::to_le_bytes).collect::<Vec<u8>>();
    bytes.extend(0x0200_0005_u32.to_le_bytes());
    bytes.extend(flags.to_le_bytes());
    bytes.push(18);
    bytes.extend(text(&told.name));
    bytes.extend(u32::from(told.is_array).to_le_bytes());
    if told.is_array {
        bytes.extend(0x10_u64.to_le_bytes());
    }
    bytes
}

/// Returns the number of the kind of `root`, its flags, and where the runtime found it: the method of a local variable, or the place of a handle.
fn root_fields(root: &ToldRoot) -> (u8, u32, u64) {
    let flags = u32::from(root.is_pinning) | (u32::from(root.is_weak) << 1) | (u32::from(root.is_interior) << 2) | (u32::from(root.is_counted) << 3);
    match root.kind {
        ToldRootKind::LocalVariable => (0, flags, root.method.map_or(0, RuntimeMethodId::get)),
        ToldRootKind::Finalizer => (1, flags, 0),
        ToldRootKind::Handle => (2, flags, 0x5008),
        ToldRootKind::Other => (3, flags, 0),
    }
}

/// Returns the fields of a static field.
fn static_field_fields(field: &ToldStaticField) -> Vec<u8> {
    let mut bytes = [0x5000, field.object.get(), field.type_id.get()].into_iter().flat_map(u64::to_le_bytes).collect::<Vec<u8>>();
    bytes.extend(u32::from(field.is_of_thread).to_le_bytes());
    bytes.extend(text(&field.name));
    bytes
}

/// Returns the number by which a runtime names `part`.
const fn part_number(part: HeapPart) -> u8 {
    match part {
        HeapPart::Generation0 => 0,
        HeapPart::Generation1 => 1,
        HeapPart::Generation2 => 2,
        HeapPart::Large => 3,
        HeapPart::Pinned => 4,
        HeapPart::Unknown(number) => number,
    }
}
