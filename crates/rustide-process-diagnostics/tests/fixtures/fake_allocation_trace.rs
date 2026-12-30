//! The [`FakeAllocationTrace`] type.

use crate::fixtures::{FakeTrace, FakeTraceEvent, fake_trace::text};

/// The name of the runtime's own provider of events.
const RUNTIME_PROVIDER: &str = "Microsoft-Windows-DotNETRuntime";
/// The name of the provider with which a runtime tells what it has when a stream is stopped.
const RUNDOWN_PROVIDER: &str = "Microsoft-Windows-DotNETRuntimeRundown";

/// Makes the streams in which a .NET runtime tells of allocations and of its methods. The clock has 1,000 ticks a second.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FakeAllocationTrace;

impl FakeAllocationTrace {
    /// The number of the kind of event about a method that was compiled.
    pub const METHOD_KIND: u32 = 23;
    /// The number of the kind of event about a method that was there at the end.
    pub const METHOD_THERE_KIND: u32 = 24;
    /// The number of the kind of event about a module that was loaded.
    pub const MODULE_KIND: u32 = 25;
    /// The number of the kind of event about a module that was there at the end.
    pub const MODULE_THERE_KIND: u32 = 26;
    /// The number of the kind of event about an allocation that was chosen at random.
    pub const RANDOM_KIND: u32 = 22;
    /// The number of the kind of event about each allocation with which about 100 KB were reached.
    pub const REGULAR_KIND: u32 = 21;

    /// Creates the beginning of a stream of a program of 64 bits, with the descriptions of all these kinds.
    pub fn begin() -> FakeTrace {
        Self::begin_with(8)
    }

    /// Creates the beginning of a stream of a program whose addresses have `address_length` bytes.
    pub fn begin_with(address_length: i32) -> FakeTrace {
        FakeTrace::with_address_length(0, 1_000, address_length)
            .with_kind(Self::REGULAR_KIND, RUNTIME_PROVIDER, 10, 4)
            .with_kind(Self::RANDOM_KIND, RUNTIME_PROVIDER, 303, 0)
            .with_kind(Self::METHOD_KIND, RUNTIME_PROVIDER, 143, 2)
            .with_kind(Self::METHOD_THERE_KIND, RUNDOWN_PROVIDER, 144, 2)
            .with_kind(Self::MODULE_KIND, RUNTIME_PROVIDER, 152, 2)
            .with_kind(Self::MODULE_THERE_KIND, RUNDOWN_PROVIDER, 154, 2)
    }

    /// Creates the allocation at `ticks` of an object of the type `type_id` with `type_name`, by which `bytes` were reached since the last such event.
    pub fn regular(ticks: i64, (type_id, type_name): (u64, &str), bytes: u64) -> FakeTraceEvent {
        let mut payload = [u32::try_from(bytes).unwrap_or(u32::MAX), 0].into_iter().flat_map(u32::to_le_bytes).collect::<Vec<u8>>();
        payload.extend(9_u16.to_le_bytes());
        payload.extend([bytes, type_id].into_iter().flat_map(u64::to_le_bytes));
        payload.extend(text(type_name));
        payload.extend(0_u32.to_le_bytes());
        payload.extend([0x5000_u64, 24].into_iter().flat_map(u64::to_le_bytes));
        FakeTraceEvent { kind: Self::REGULAR_KIND, ticks, payload }
    }

    /// Creates the allocation at `ticks` of an object of the type `type_id` with `type_name` and of `size` bytes, which was chosen at random.
    pub fn random(ticks: i64, (type_id, type_name): (u64, &str), size: u64) -> FakeTraceEvent {
        let mut payload = 0_u32.to_le_bytes().to_vec();
        payload.extend(9_u16.to_le_bytes());
        payload.extend(type_id.to_le_bytes());
        payload.extend(text(type_name));
        payload.extend([0x5000, size, 8].into_iter().flat_map(u64::to_le_bytes));
        FakeTraceEvent { kind: Self::RANDOM_KIND, ticks, payload }
    }

    /// Creates the event of the kind `kind` about the method `id`, whose code has `length` bytes from `start` on, with the names of its type and its own.
    pub fn method(kind: u32, id: u64, (start, length): (u64, u32), (type_name, name): (&str, &str)) -> FakeTraceEvent {
        let mut payload = [id, 0x77, start].into_iter().flat_map(u64::to_le_bytes).collect::<Vec<u8>>();
        payload.extend([length, 0x0600_0001, 1].into_iter().flat_map(u32::to_le_bytes));
        payload.extend([text(type_name), text(name), text("instance void  ()")].concat());
        payload.extend(9_u16.to_le_bytes());
        payload.extend(0_u64.to_le_bytes());
        FakeTraceEvent { kind, ticks: 1, payload }
    }

    /// Creates the event of the kind `kind` about the module of all methods, whose file is at `path`.
    pub fn module(kind: u32, path: &str) -> FakeTraceEvent {
        let mut payload = [0x77_u64, 0x78].into_iter().flat_map(u64::to_le_bytes).collect::<Vec<u8>>();
        payload.extend([1_u32, 0].into_iter().flat_map(u32::to_le_bytes));
        payload.extend([text(path), text("")].concat());
        payload.extend(9_u16.to_le_bytes());
        FakeTraceEvent { kind, ticks: 1, payload }
    }

    /// Returns the content of a block with `stacks`, of which the first has the number `first`, with addresses of 64 bits.
    pub fn stacks(first: u32, stacks: &[&[u64]]) -> Vec<u8> {
        let count = u32::try_from(stacks.len()).unwrap_or(u32::MAX);
        let mut content = [first, count].into_iter().flat_map(u32::to_le_bytes).collect::<Vec<u8>>();
        for stack in stacks {
            content.extend(u32::try_from(stack.len() * 8).unwrap_or(u32::MAX).to_le_bytes());
            content.extend(stack.iter().flat_map(|address| address.to_le_bytes()));
        }
        content
    }
}
