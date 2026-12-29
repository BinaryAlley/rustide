//! The [`TraceEvent`] type and the function [`for_each_event`].

use crate::{byte_cursor::ByteCursor, trace_end::TraceEnd};

/// The length of a block's header with the fields that every version has.
const SHORTEST_HEADER: usize = 20;

/// Set in the flags of a block whose events leave out what they share with the one before.
const COMPRESSED: u16 = 1;

/// Set when an event names its kind.
const HAS_KIND: u8 = 1;
/// Set when an event names the thread that wrote it, with a count and a processor.
const HAS_WRITER: u8 = 1 << 1;
/// Set when an event names the thread it is about.
const HAS_THREAD: u8 = 1 << 2;
/// Set when an event names its call stack.
const HAS_STACK: u8 = 1 << 3;
/// Set when an event names the activity it belongs to.
const HAS_ACTIVITY: u8 = 1 << 4;
/// Set when an event names an activity that has to do with it.
const HAS_RELATED_ACTIVITY: u8 = 1 << 5;
/// Set when no event behind this one in the stream has happened before it.
const IS_SORTED: u8 = 1 << 6;
/// Set when an event names the length of its fields.
const HAS_LENGTH: u8 = 1 << 7;

/// How many bytes the identifier of an activity has.
const ACTIVITY_LENGTH: usize = 16;

/// An event in a block, as far as Rustide reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TraceEvent<'block> {
    /// The number of its kind, which a description before it has explained. Descriptions themselves have 0.
    pub(crate) kind: u32,
    /// The number of the thread that wrote it; 0 when no event of the block has named one yet.
    pub(crate) writer_id: u64,
    /// Which event of that thread it is. A runtime counts also those that it could not send.
    pub(crate) number: u32,
    /// The number of the thread that it is about; 0 when no event of the block has named one yet.
    pub(crate) thread_id: u64,
    /// The number of the stack of calls that led to it; 0 when no event of the block has named one yet.
    pub(crate) stack_id: u32,
    /// When it happened, in ticks of the runtime's clock.
    pub(crate) ticks: i64,
    /// Whether no event behind it in the stream has happened before it.
    pub(crate) is_sorted: bool,
    /// Its fields.
    pub(crate) payload: &'block [u8],
}

/// Calls `take` with each event in the content of a block, in their order. Descriptions of events are in blocks of the same form.
///
/// # Errors
///
/// Returns [`TraceEnd::Unreadable`] when the block is not as the format describes it, and what `take` returns.
pub(crate) fn for_each_event<End: From<TraceEnd>>(block: &[u8], mut take: impl FnMut(TraceEvent<'_>) -> Result<(), End>) -> Result<(), End> {
    let mut start = ByteCursor::new(block);
    let header_length = usize::from(start.short()?);
    let is_compressed = start.short()? & COMPRESSED != 0;
    if header_length < SHORTEST_HEADER {
        return Err(TraceEnd::Unreadable("a header is too short").into());
    }
    if !is_compressed {
        // The format allows this, but no runtime that has a diagnostics connection writes it.
        return Err(TraceEnd::Unreadable("its events have an unknown form").into());
    }
    let mut cursor = ByteCursor::new(block);
    cursor.bytes(header_length)?;
    let (mut kind, mut thread_id, mut ticks, mut length) = (0, 0, 0_i64, 0);
    let (mut writer_id, mut number, mut stack_id) = (0, 0_u32, 0);
    while !cursor.is_at_end() {
        let flags = cursor.byte()?;
        if flags & HAS_KIND != 0 {
            kind = cursor.variable_number()?;
        }
        if flags & HAS_WRITER != 0 {
            number = number.wrapping_add(cursor.variable_number()?);
            writer_id = cursor.variable_long()?;
            cursor.variable_number()?;
        }
        number = number.wrapping_add(1);
        if flags & HAS_THREAD != 0 {
            thread_id = cursor.variable_long()?;
        }
        if flags & HAS_STACK != 0 {
            stack_id = cursor.variable_number()?;
        }
        ticks = ticks.wrapping_add_unsigned(cursor.variable_long()?);
        for activity in [HAS_ACTIVITY, HAS_RELATED_ACTIVITY] {
            if flags & activity != 0 {
                cursor.bytes(ACTIVITY_LENGTH)?;
            }
        }
        if flags & HAS_LENGTH != 0 {
            length = usize::try_from(cursor.variable_number()?).map_err(|_| TraceEnd::Unreadable("an event is too large"))?;
        }
        take(TraceEvent { kind, writer_id, number, thread_id, stack_id, ticks, is_sorted: flags & IS_SORTED != 0, payload: cursor.bytes(length)? })?;
    }
    Ok(())
}
