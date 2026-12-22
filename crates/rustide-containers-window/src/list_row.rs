//! The [`ListRow`] and [`RowKind`] types.

/// What a row of one of the two lists stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RowKind {
    /// A group of containers or of images.
    Group,
    /// The container at this place of the listing that was read last.
    Container(usize),
    /// The image at this place of the listing that was read last.
    Image(usize),
}

/// A row of one of the two lists, as the tree shows it (CONTAINERS-020, CONTAINERS-030).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ListRow {
    /// What the row stands for.
    pub(crate) kind: RowKind,
    /// What the row says.
    pub(crate) text: String,
    /// The name of the icon before the text.
    pub(crate) icon: &'static str,
    /// Whether the row is a group whose rows are shown.
    pub(crate) is_expanded: bool,
}

impl ListRow {
    /// Returns how deep the row stands in the tree: 0 for a group, 1 for what is in one.
    pub(crate) const fn depth(&self) -> usize {
        match self.kind {
            RowKind::Group => 0,
            RowKind::Container(_) | RowKind::Image(_) => 1,
        }
    }
}
