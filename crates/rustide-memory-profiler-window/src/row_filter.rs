//! The [`RowFilter`], [`KindFilters`], [`TypeKind`] and [`KindMode`] types.

use std::ops::Range;

use rustide_heap_snapshot::TypeNumber;
use rustide_workspace::KeptHeap;
use serde_json::{Value, json};

use crate::{name_filter::NameFilter, text_search::TextSearch};

/// Which rows of a table are listed: those that match a text and whose types are of the wanted kinds (MEMPROF-062).
#[derive(Debug, Clone, Default)]
pub(crate) struct RowFilter {
    /// The text of the box.
    pub(crate) text: NameFilter,
    /// What the menu beside it leaves out.
    pub(crate) kinds: KindFilters,
    /// How the texts of strings are looked through, and whether the text of the box is a regular expression.
    pub(crate) texts: TextSearch,
}

/// A kind of types that the menu beside the filter knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TypeKind {
    /// Arrays.
    Arrays,
    /// Types with type arguments.
    Generic,
    /// Types whose objects have a finalizer.
    WithFinalizer,
}

/// What the menu does with a kind of types.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum KindMode {
    /// Only those are listed.
    Only,
    /// Those are left out.
    Without,
}

/// What the menu does with each kind, by [`TypeKind::ALL`]. By default all are listed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct KindFilters([Option<KindMode>; 3]);

impl RowFilter {
    /// Returns whether it lets everything through.
    pub(crate) fn is_empty(&self) -> bool {
        self.text.is_empty() && self.kinds == KindFilters::default()
    }

    /// Makes it ready for [`Self::find`] and for the texts of strings. This can take long, so it runs in the background.
    pub(crate) fn prepare(&mut self) {
        self.texts.prepare(&self.text);
    }

    /// Returns the parts of `name` that the text of the box finds, in bytes and in their order, or `None` when `name` does not match.
    pub(crate) fn find(&self, name: &str) -> Option<Vec<Range<usize>>> {
        if self.texts.is_expression && !self.text.is_empty() { self.texts.find(name) } else { self.text.find(name) }
    }

    /// Returns whether the rows that it lets through tell something of the texts of strings (MEMPROF-144).
    pub(crate) fn tells_texts(&self) -> bool {
        self.texts.looks_in_texts && !self.text.is_empty()
    }
}

impl TypeKind {
    /// Every kind, in the order of the menu.
    pub(crate) const ALL: [Self; 3] = [Self::Arrays, Self::Generic, Self::WithFinalizer];

    /// Returns what commands and states call it.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Arrays => "arrays",
            Self::Generic => "generic",
            Self::WithFinalizer => "with-finalizer",
        }
    }

    /// Returns the kind called `name`.
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }

    /// Returns the texts of the rows of the menu that list only this kind, and that leave it out.
    pub(crate) const fn labels(self) -> [(KindMode, &'static str); 2] {
        match self {
            Self::Arrays => [(KindMode::Only, "Only Arrays"), (KindMode::Without, "No Arrays")],
            Self::Generic => [(KindMode::Only, "Only Generic Types"), (KindMode::Without, "No Generic Types")],
            Self::WithFinalizer => [(KindMode::Only, "Only Types with a Finalizer"), (KindMode::Without, "No Types with a Finalizer")],
        }
    }

    /// Returns whether the type `number` of `heap` is of this kind.
    fn has(self, heap: &KeptHeap, number: TypeNumber) -> bool {
        heap.type_at(number).is_some_and(|known| match self {
            Self::Arrays => known.is_array,
            // The runtime writes the number of type arguments behind this sign.
            Self::Generic => known.name.as_deref().is_some_and(|name| name.contains('`')),
            Self::WithFinalizer => known.has_finalizer,
        })
    }
}

impl KindMode {
    /// Returns what commands and states call it.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Only => "only",
            Self::Without => "without",
        }
    }

    /// Returns the mode called `name`.
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        [Self::Only, Self::Without].into_iter().find(|mode| mode.name() == name)
    }
}

impl KindFilters {
    /// Returns what is done with `kind`.
    pub(crate) fn mode_of(self, kind: TypeKind) -> Option<KindMode> {
        TypeKind::ALL.iter().zip(self.0).find(|(other, _)| **other == kind).and_then(|(_, mode)| mode)
    }

    /// Returns the filters with `mode` for `kind`, or with none for it when that is its mode already.
    pub(crate) fn with_toggled(self, kind: TypeKind, mode: KindMode) -> Self {
        let mut modes = self.0;
        for (present, _) in modes.iter_mut().zip(TypeKind::ALL).filter(|(_, other)| *other == kind) {
            *present = if *present == Some(mode) { None } else { Some(mode) };
        }
        Self(modes)
    }

    /// Returns whether the type `number` of `heap` is listed.
    pub(crate) fn lets_through(self, heap: &KeptHeap, number: TypeNumber) -> bool {
        TypeKind::ALL.into_iter().zip(self.0).all(|(kind, mode)| match mode {
            None => true,
            Some(KindMode::Only) => kind.has(heap, number),
            Some(KindMode::Without) => !kind.has(heap, number),
        })
    }

    /// Returns the kinds with a mode as state.
    pub(crate) fn state(self) -> Value {
        TypeKind::ALL.into_iter().zip(self.0).filter_map(|(kind, mode)| Some(json!({ "kind": kind.name(), "mode": mode?.name() }))).collect()
    }
}

#[cfg(test)]
#[path = "../tests/unit/row_filter.rs"]
mod tests;
