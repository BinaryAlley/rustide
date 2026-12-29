//! The [`ProfilerView`] type.

use crate::table_kind::TableKind;

/// What a document shows of the present subject (MEMPROF-003).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProfilerView {
    /// The first view of a snapshot (MEMPROF-065).
    Overview,
    /// A table.
    Table(TableKind),
    /// What holds one object (MEMPROF-056).
    WhatHoldsIt,
}

impl ProfilerView {
    /// Returns what the state calls it.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Overview => "overview",
            Self::Table(kind) => kind.name(),
            Self::WhatHoldsIt => "what-holds-it",
        }
    }
}
