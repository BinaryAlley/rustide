//! The [`RootText`] type.

use rustide_heap_snapshot::{HeapRoot, RootKind};
use rustide_workspace::KeptHeap;
use serde_json::{Value, json};

use crate::type_text::TypeText;

/// How the end of a path is written: what kind of root it is, and the name of a static field (MEMPROF-058).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RootText {
    /// What the state calls the kind.
    id: &'static str,
    /// What a person reads for it.
    kind: &'static str,
    /// The name of the static field, when it is one.
    field: Option<String>,
    /// The type that the runtime tells with the static field, which is the one that declares it.
    told_type: Option<String>,
    /// How many other roots hold the same object.
    others: usize,
}

impl RootText {
    /// Returns how `root` of `heap` is written, beside which `others` more hold the same object.
    pub(crate) fn of(heap: &KeptHeap, root: &HeapRoot, others: usize) -> Self {
        let (id, kind) = names(root.kind);
        let field = heap.static_field_of(root);
        let told_type = field.and_then(|known| known.type_number).map(|number| TypeText::of(heap, number).full_name);
        Self { id, kind, field: field.map(|known| known.name.clone()), told_type, others }
    }

    /// Returns what a person reads.
    pub(crate) fn shown(&self) -> String {
        let root = match (&self.field, &self.told_type) {
            // The name comes first, because a box can be too narrow for both.
            (Some(field), Some(type_name)) => format!("{} {field} of {type_name}", self.kind),
            (Some(field), None) => format!("{} {field}", self.kind),
            (None, _) => self.kind.to_owned(),
        };
        match self.others {
            0 => root,
            1 => format!("{root} and 1 other root"),
            count => format!("{root} and {count} other roots"),
        }
    }

    /// Returns it as the state of the row that commands call `row`.
    pub(crate) fn state(&self, row: &str) -> Value {
        json!({ "row": row, "root": self.id, "name": self.kind, "field": self.field, "toldType": self.told_type, "otherRoots": self.others })
    }
}

/// Returns what the state calls a root of the kind `kind`, and what a person reads for it.
const fn names(kind: RootKind) -> (&'static str, &'static str) {
    match kind {
        RootKind::LocalVariable => ("local-variable", "Local variable"),
        RootKind::StaticField => ("static-field", "Static field"),
        RootKind::ThreadStaticField => ("thread-static-field", "Static field of a thread"),
        RootKind::Handle => ("handle", "Handle"),
        RootKind::PinningHandle => ("pinning-handle", "Pinning handle"),
        RootKind::CountedHandle => ("counted-handle", "Counted handle"),
        RootKind::Finalizer => ("finalizer", "Waiting for its finalizer"),
        RootKind::Other => ("other", "Other root"),
        RootKind::WeakHandle => ("weak-handle", "Weak handle"),
    }
}

#[cfg(test)]
#[path = "../tests/unit/root_text.rs"]
mod tests;
