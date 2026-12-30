//! The [`FakeTrace`], [`FakeTraceEvent`] and [`NumberedTraceEvent`] types.

/// The name of the runtime's own provider of events.
const RUNTIME_PROVIDER: &str = "Microsoft-Windows-DotNETRuntime";

/// An event of a [`FakeTrace`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FakeTraceEvent {
    /// The number of its kind, as [`FakeTrace::with_kind`] gave it.
    pub kind: u32,
    /// When it happened, in ticks of the runtime's clock.
    pub ticks: i64,
    /// Its fields.
    pub payload: Vec<u8>,
}

impl FakeTraceEvent {
    /// Creates the start of the garbage collection `number` of `generation` at `ticks`, with the fields that a runtime sends.
    pub fn collection(ticks: i64, number: u32, generation: u32) -> Self {
        let mut payload = [number, generation, 1, 0].into_iter().flat_map(u32::to_le_bytes).collect::<Vec<u8>>();
        payload.extend(9_u16.to_le_bytes());
        payload.extend(0_u64.to_le_bytes());
        Self { kind: FakeTrace::COLLECTION_KIND, ticks, payload }
    }

    /// Creates the end of the garbage collection `number` at `ticks`.
    pub fn collection_end(ticks: i64, number: u32) -> Self {
        let mut payload = [number, 2].into_iter().flat_map(u32::to_le_bytes).collect::<Vec<u8>>();
        payload.extend(9_u16.to_le_bytes());
        Self { kind: FakeTrace::COLLECTION_END_KIND, ticks, payload }
    }

    /// Creates the sizes of the heap at `ticks`: those of the generations 0, 1 and 2, of the large and of the pinned objects.
    pub fn heap_sizes(ticks: i64, sizes: [u64; 5]) -> Self {
        let [zero, one, two, large, pinned] = sizes;
        let mut payload = [zero, 1, one, 2, two, 3, large, 4, 5, 6].into_iter().flat_map(u64::to_le_bytes).collect::<Vec<u8>>();
        payload.extend([7_u32, 8, 9].into_iter().flat_map(u32::to_le_bytes));
        payload.extend(9_u16.to_le_bytes());
        payload.extend([pinned, 10].into_iter().flat_map(u64::to_le_bytes));
        Self { kind: FakeTrace::HEAP_SIZES_KIND, ticks, payload }
    }

    /// Creates the counter `name` at `ticks`, which has `value` as its mean, or as its growth when it counts what is allocated.
    pub fn counter(ticks: i64, name: &str, value: f64) -> Self {
        let mut payload = [text(name), text("A counter")].concat();
        if name == "alloc-rate" {
            payload.extend(text("00:00:01"));
        }
        payload.extend(value.to_le_bytes());
        payload.extend(0_f64.to_le_bytes());
        Self { kind: FakeTrace::COUNTER_KIND, ticks, payload }
    }

    /// Creates an exception of the type `type_name` with `message` that is thrown at `ticks`, with the fields that a runtime of 64 bits sends.
    pub fn exception(ticks: i64, type_name: &str, message: &str) -> Self {
        let mut payload = [text(type_name), text(message)].concat();
        payload.extend(0x7FFF_0000_1234_u64.to_le_bytes());
        payload.extend(0x8013_1509_u32.to_le_bytes());
        payload.extend([0x10_u16, 9].into_iter().flat_map(u16::to_le_bytes));
        Self { kind: FakeTrace::EXCEPTION_KIND, ticks, payload }
    }
}

/// An event of a [`FakeTrace`] with the thread that wrote it and its number among the events of that thread, by which a reader finds out that events were lost.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NumberedTraceEvent {
    /// The number of the thread.
    pub thread_id: u64,
    /// The number of the event. A thread counts from 1.
    pub number: u32,
    /// The event.
    pub event: FakeTraceEvent,
}

/// A stream of events as a .NET runtime writes it, built piece by piece from the documentation of its format.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FakeTrace {
    /// The stream so far.
    bytes: Vec<u8>,
}

impl FakeTrace {
    /// The number of the kind of event that says that a collection has ended, as [`Self::with_heap_kinds`] describes it.
    pub const COLLECTION_END_KIND: u32 = 12;
    /// The number of the kind of event that [`Self::with_collection_kind`] describes.
    pub const COLLECTION_KIND: u32 = 7;
    /// The number of the kind of event with a counter.
    pub const COUNTER_KIND: u32 = 14;
    /// The number of the kind of event that [`Self::with_exception_kind`] describes.
    pub const EXCEPTION_KIND: u32 = 11;
    /// The number of the kind of event with the sizes of the heap.
    pub const HEAP_SIZES_KIND: u32 = 13;
    /// The number of the stack of calls that the first event of each block of [`Self::with_events`] names, and with it all events of the block.
    pub const STACK_ID: u32 = 5;
    /// The number of the thread that the first event of each block names, and with it all events of the block.
    pub const THREAD_ID: u64 = 1_234;

    /// Creates a stream of a program of 64 bits that began at `sync_ticks` of a clock with `frequency` ticks a second.
    pub fn new(sync_ticks: i64, frequency: i64) -> Self {
        Self::with_address_length(sync_ticks, frequency, 8)
    }

    /// Creates a stream as [`Self::new`] does, of a program whose addresses have `address_length` bytes.
    pub fn with_address_length(sync_ticks: i64, frequency: i64, address_length: i32) -> Self {
        let mut content = vec![0; 16];
        content.extend(sync_ticks.to_le_bytes());
        content.extend(frequency.to_le_bytes());
        content.extend([address_length, 4_242, 16, 0].into_iter().flat_map(i32::to_le_bytes));
        let mut trace = Self { bytes: b"Nettrace\x14\0\0\0!FastSerialization.1".to_vec() };
        trace.begin_object("Trace", 4);
        trace.bytes.extend(content);
        trace.bytes.push(6);
        trace
    }

    /// Adds an object called `name` whose size is that of `content`.
    #[must_use]
    pub fn with_object(self, name: &str, content: &[u8]) -> Self {
        let size = i32::try_from(content.len()).unwrap_or(i32::MAX);
        self.with_object_of_size(name, size, content)
    }

    /// Adds an object called `name` that says it has `size` bytes, whatever `content` has.
    #[must_use]
    pub fn with_object_of_size(mut self, name: &str, size: i32, content: &[u8]) -> Self {
        self.begin_object(name, 2);
        self.bytes.extend(size.to_le_bytes());
        while !self.bytes.len().is_multiple_of(4) {
            self.bytes.push(0);
        }
        self.bytes.extend(content);
        self.bytes.push(6);
        self
    }

    /// Describes the events of the kind `kind`: the event `event_id` in `version` of `provider`.
    #[must_use]
    pub fn with_kind(self, kind: u32, provider: &str, event_id: u32, version: u32) -> Self {
        self.with_named_kind(kind, (provider, "Name"), event_id, version)
    }

    /// Describes the kinds of event that tell of the heap: collections with their ends, the sizes after them, and counters.
    #[must_use]
    pub fn with_heap_kinds(self) -> Self {
        let runtime = self.with_collection_kind().with_kind(Self::COLLECTION_END_KIND, RUNTIME_PROVIDER, 2, 1);
        let sizes = runtime.with_kind(Self::HEAP_SIZES_KIND, RUNTIME_PROVIDER, 4, 2);
        sizes.with_named_kind(Self::COUNTER_KIND, ("System.Runtime", "EventCounters"), 0, 0)
    }

    /// Describes the events of the kind `kind`: the event `event_id` in `version` with the provider and the name `names`.
    fn with_named_kind(self, kind: u32, names: (&str, &str), event_id: u32, version: u32) -> Self {
        let (provider, name) = names;
        let mut payload = kind.to_le_bytes().to_vec();
        payload.extend(text(provider));
        payload.extend(event_id.to_le_bytes());
        payload.extend(text(name));
        payload.extend(1_u64.to_le_bytes());
        payload.extend(version.to_le_bytes());
        payload.extend(4_u32.to_le_bytes());
        payload.extend(0_u32.to_le_bytes());
        self.with_object("MetadataBlock", &block(&[FakeTraceEvent { kind: 0, ticks: 0, payload }]))
    }

    /// Describes the events that [`FakeTraceEvent::collection`] creates.
    #[must_use]
    pub fn with_collection_kind(self) -> Self {
        self.with_kind(Self::COLLECTION_KIND, RUNTIME_PROVIDER, 1, 2)
    }

    /// Describes the events that [`FakeTraceEvent::exception`] creates.
    #[must_use]
    pub fn with_exception_kind(self) -> Self {
        self.with_kind(Self::EXCEPTION_KIND, RUNTIME_PROVIDER, 80, 1)
    }

    /// Adds `events` together. They have to be in the order of their times.
    #[must_use]
    pub fn with_events(self, events: &[FakeTraceEvent]) -> Self {
        self.with_object("EventBlock", &block(events))
    }

    /// Adds `events` together, each with its thread and number.
    #[must_use]
    pub fn with_numbered_events(self, events: &[NumberedTraceEvent]) -> Self {
        self.with_object("EventBlock", &numbered_block(events))
    }

    /// Adds a sequence point: for each thread the number of the last event that it has tried to write.
    #[must_use]
    pub fn with_sequence_point(self, last_numbers: &[(u64, u32)]) -> Self {
        self.with_sequence_point_at(0, last_numbers)
    }

    /// Adds a sequence point as [`Self::with_sequence_point`] does, which says that nothing follows that has happened before `ticks`.
    #[must_use]
    pub fn with_sequence_point_at(self, ticks: i64, last_numbers: &[(u64, u32)]) -> Self {
        let mut content = ticks.to_le_bytes().to_vec();
        content.extend(u32::try_from(last_numbers.len()).unwrap_or(u32::MAX).to_le_bytes());
        for (thread_id, number) in last_numbers {
            content.extend(thread_id.to_le_bytes());
            content.extend(number.to_le_bytes());
        }
        self.with_object("SPBlock", &content)
    }

    /// Adds `bytes` as they are.
    #[must_use]
    pub fn with_bytes(mut self, bytes: &[u8]) -> Self {
        self.bytes.extend(bytes);
        self
    }

    /// Ends the stream as a runtime does that stops telling.
    #[must_use]
    pub fn ended(self) -> Self {
        self.with_bytes(&[1])
    }

    /// Returns the stream.
    pub fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }

    /// Returns the runtime's answer to the request for events, followed by the stream.
    pub fn into_answer(self) -> Vec<u8> {
        let mut answer = b"DOTNET_IPC_V1\0\x1C\0\xFF\0\0\0".to_vec();
        answer.extend(99_u64.to_le_bytes());
        answer.extend(self.bytes);
        answer
    }

    /// Returns the answer as [`Self::into_answer`] does, with `events` behind it, and the bytes that tell of the same events again each time that they are
    /// sent after it.
    pub fn into_endless_answer(self, events: &[FakeTraceEvent]) -> (Vec<u8>, Vec<u8>) {
        let once = self.with_events(events);
        let length = once.bytes.len();
        // Where a block begins decides how many bytes fill it up, so what is repeated is the second one: each one after it begins at a like place.
        let mut twice = once.with_events(events);
        let again = twice.bytes.split_off(length);
        (twice.into_answer(), again)
    }

    /// Writes what stands before the content of an object of the type `name`.
    fn begin_object(&mut self, name: &str, version: i32) {
        self.bytes.extend([5, 5, 1]);
        self.bytes.extend(version.to_le_bytes());
        self.bytes.extend(version.to_le_bytes());
        self.bytes.extend(i32::try_from(name.len()).unwrap_or(i32::MAX).to_le_bytes());
        self.bytes.extend(name.as_bytes());
        self.bytes.push(6);
    }
}

/// Returns the content of a block with `events`, in which each leaves out what it shares with the one before it.
fn block(events: &[FakeTraceEvent]) -> Vec<u8> {
    let mut bytes = [20_u16, 1].into_iter().flat_map(u16::to_le_bytes).collect::<Vec<u8>>();
    bytes.extend([0; 16]);
    let (mut kind, mut ticks, mut length) = (0, 0_i64, 0);
    for event in events {
        let is_first = bytes.len() == 20;
        let is_other_kind = event.kind != kind;
        let is_other_length = event.payload.len() != length;
        // The first event also brings every optional field, so that a reader has to step over them.
        let flags = u8::from(is_other_kind) | if is_first && event.kind != 0 { 0b0011_1110 } else { 0 } | (u8::from(is_other_length) << 7);
        bytes.push(flags);
        if is_other_kind {
            bytes.extend(variable_length(u64::from(event.kind)));
        }
        if flags & 2 != 0 {
            bytes.extend([0, 0xD2, 0x09, 3, 0xD2, 0x09, 5]);
        }
        bytes.extend(variable_length(event.ticks.wrapping_sub(ticks).cast_unsigned()));
        if flags & 16 != 0 {
            bytes.extend([0xAB; 32]);
        }
        if is_other_length {
            bytes.extend(variable_length(u64::try_from(event.payload.len()).unwrap_or(u64::MAX)));
        }
        bytes.extend(&event.payload);
        (kind, ticks, length) = (event.kind, event.ticks, event.payload.len());
    }
    bytes
}

/// Returns the content of a block with `events`, in which each names its thread and number only when they do not follow from the event before it.
fn numbered_block(events: &[NumberedTraceEvent]) -> Vec<u8> {
    let mut bytes = [20_u16, 1].into_iter().flat_map(u16::to_le_bytes).collect::<Vec<u8>>();
    bytes.extend([0; 16]);
    let (mut kind, mut ticks, mut length, mut thread_id, mut number) = (0, 0_i64, 0, 0, 0_u32);
    for NumberedTraceEvent { thread_id: next_thread_id, number: next_number, event } in events {
        let is_other_kind = event.kind != kind;
        let is_other_thread = *next_thread_id != thread_id;
        let has_writer = is_other_thread || *next_number != number.wrapping_add(1);
        let is_other_length = event.payload.len() != length;
        bytes.push(u8::from(is_other_kind) | (u8::from(has_writer) << 1) | (u8::from(is_other_thread) << 2) | (u8::from(is_other_length) << 7));
        if is_other_kind {
            bytes.extend(variable_length(u64::from(event.kind)));
        }
        if has_writer {
            bytes.extend(variable_length(u64::from(next_number.wrapping_sub(number).wrapping_sub(1))));
            bytes.extend(variable_length(*next_thread_id));
            // The processor.
            bytes.push(3);
        }
        if is_other_thread {
            bytes.extend(variable_length(*next_thread_id));
        }
        bytes.extend(variable_length(event.ticks.wrapping_sub(ticks).cast_unsigned()));
        if is_other_length {
            bytes.extend(variable_length(u64::try_from(event.payload.len()).unwrap_or(u64::MAX)));
        }
        bytes.extend(&event.payload);
        (kind, ticks, length, thread_id, number) = (event.kind, event.ticks, event.payload.len(), *next_thread_id, *next_number);
    }
    bytes
}

/// Returns `number` with seven bits in each byte, the lowest first, as the format writes numbers of which most are small.
fn variable_length(number: u64) -> Vec<u8> {
    let mut rest = number;
    let mut bytes = Vec::new();
    loop {
        let low = u8::try_from(rest & 0x7F).unwrap_or(0);
        rest >>= 7;
        if rest == 0 {
            bytes.push(low);
            return bytes;
        }
        bytes.push(low | 0x80);
    }
}

/// Returns `value` in UTF-16 with a zero at its end.
pub(crate) fn text(value: &str) -> Vec<u8> {
    value.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()
}
