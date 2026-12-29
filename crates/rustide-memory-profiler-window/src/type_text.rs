//! The [`TypeText`] type.

use rustide_heap_snapshot::TypeNumber;
use rustide_user_interface::group_digits;
use rustide_workspace::{HeapTypeName, KeptHeap};

/// How the tables write a type (MEMPROF-053).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TypeText {
    /// The name without namespaces.
    pub(crate) name: String,
    /// The namespace, or nothing.
    pub(crate) namespace: String,
    /// The name with all namespaces.
    pub(crate) full_name: String,
}

impl TypeText {
    /// Returns how the type `number` of `heap` is written. One whose name the runtime did not tell is an unknown type with its number.
    pub(crate) fn of(heap: &KeptHeap, number: TypeNumber) -> Self {
        let kind = heap.type_at(number);
        if let Some(told) = kind.and_then(|known| known.name.as_deref()) {
            let name = HeapTypeName::from_told(told);
            return Self { name: name.name().to_owned(), namespace: name.namespace().to_owned(), full_name: name.full_name().to_owned() };
        }
        let unknown = kind.map_or_else(|| "Unknown type".to_owned(), |known| format!("Unknown type 0x{:X}", known.id.get()));
        Self { name: unknown.clone(), namespace: String::new(), full_name: unknown }
    }

    /// Returns the text of a row that puts `count` objects of the type together (MEMPROF-070).
    pub(crate) fn with_count(self, count: usize) -> Self {
        let ending = format!(" \u{D7} {}", group_digits(&count.to_string()));
        Self { name: format!("{}{ending}", self.name), namespace: self.namespace, full_name: format!("{}{ending}", self.full_name) }
    }

    /// Returns the name with the namespace behind it, as a cell shows it (MEMPROF-050).
    pub(crate) fn shown(&self) -> String {
        if self.namespace.is_empty() { self.name.clone() } else { format!("{}  {}", self.name, self.namespace) }
    }

    /// Returns the name with `text`, that of a string, between it and the namespace (MEMPROF-084).
    pub(crate) fn shown_with(&self, text: &str) -> String {
        if self.namespace.is_empty() { format!("{}  {text}", self.name) } else { format!("{}  {text}  {}", self.name, self.namespace) }
    }

    /// Returns where the namespace begins in what [`Self::shown`] returns, in bytes.
    pub(crate) const fn namespace_start(&self) -> usize {
        self.name.len().saturating_add(2)
    }
}
