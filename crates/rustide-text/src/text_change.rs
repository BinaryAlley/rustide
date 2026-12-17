//! The [`TextChange`] type.

use crate::ByteOffset;

/// How a text differs from an earlier version of itself, as one replaced range: the bytes from `start` to `old_end` of
/// the earlier text became the bytes from `start` to `new_end` of the later one. Everything before `start`, and
/// everything after `old_end` (after `new_end` in the later text), is the same in both.
///
/// The range covers every change between the two versions, so it can be wider than what was actually edited.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TextChange {
    /// Where the changed range starts, the same in both texts.
    pub start: ByteOffset,
    /// Where the changed range ends in the earlier text.
    pub old_end: ByteOffset,
    /// Where the changed range ends in the later text.
    pub new_end: ByteOffset,
}
