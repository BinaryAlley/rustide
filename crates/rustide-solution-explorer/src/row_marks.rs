//! The [`RowMarks`] type.

use rustide_user_interface::TreeStatus;

/// What a row of the tree shows besides its node, and what others say of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct RowMarks {
    /// The status glyph, if it has one (GITLINK-020).
    pub status: Option<TreeStatus>,
    /// Whether its text is bold, because Start starts it (REFS-030, REFS-045).
    pub is_bold: bool,
}
