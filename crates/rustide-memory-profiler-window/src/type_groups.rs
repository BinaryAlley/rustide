//! The [`TypeGroups`], [`TypeGroup`] and [`TypeGrouping`] types.

use std::collections::BTreeMap;

use rustide_heap_snapshot::{AnalysisProgress, NumberGroupsBuffer, TypeNumber, TypeTotal};
use rustide_workspace::{HeapSet, KeptHeap, MemoryQueryError, SetFigures};

use crate::{
    numbers::{to_number, to_place},
    type_text::TypeText,
};

/// What the group of the types without a namespace is called.
const WITHOUT_NAMESPACE: &str = "(No namespace)";

/// How a list of types is grouped (MEMPROF-061).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum TypeGrouping {
    /// Not at all.
    #[default]
    PlainList,
    /// By their namespaces, which are inside each other.
    Namespace,
}

/// The namespaces of the types of a set, with the sums of what is below each.
#[derive(Debug, Default)]
pub(crate) struct TypeGroups {
    /// The groups. One that is inside of another stands behind it.
    groups: Vec<TypeGroup>,
    /// What the objects below each retain, once it is known.
    retained: Option<Vec<u64>>,
}

/// A namespace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TypeGroup {
    /// The namespace around it.
    pub(crate) parent: Option<u32>,
    /// Its own part of the name.
    pub(crate) name: String,
    /// Its name with those of all around it.
    pub(crate) full_name: String,
    /// The objects of all types below it.
    pub(crate) total: TypeTotal,
    /// The namespaces directly inside of it.
    pub(crate) groups: Vec<u32>,
    /// The types directly inside of it.
    pub(crate) types: Vec<u32>,
}

impl TypeGrouping {
    /// Returns what commands and states call it.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::PlainList => "plain-list",
            Self::Namespace => "namespace",
        }
    }

    /// Returns the grouping called `name`.
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        [Self::PlainList, Self::Namespace].into_iter().find(|grouping| grouping.name() == name)
    }
}

impl TypeGroups {
    /// Groups the types of `set` in `heap`, which has as many objects of each as `figures` say.
    ///
    /// # Errors
    ///
    /// Returns a [`MemoryQueryError`] when `progress` was canceled or there is too little memory.
    pub(crate) fn work_out(heap: &KeptHeap, set: &HeapSet, figures: &SetFigures, progress: &AnalysisProgress) -> Result<Self, MemoryQueryError> {
        let mut known = Self::default();
        let mut numbers: BTreeMap<String, u32> = BTreeMap::new();
        let (mut starts, mut members) = (vec![0], Vec::new());
        for (total, number) in figures.totals().iter().zip(0_u32..) {
            if total.object_count > 0 {
                let namespace = TypeText::of(heap, TypeNumber::new(number)).namespace;
                let group = known.find_or_add(&namespace, &mut numbers);
                if let Some(own) = known.groups.get_mut(to_place(group)) {
                    own.types.push(number);
                }
                let mut present = Some(group);
                while let Some(found) = present.and_then(|place| known.groups.get_mut(to_place(place)).zip(present)) {
                    let (own, place) = found;
                    own.total = TypeTotal {
                        object_count: own.total.object_count.saturating_add(total.object_count),
                        bytes: own.total.bytes.saturating_add(total.bytes),
                    };
                    members.push(place);
                    present = own.parent;
                }
            }
            starts.push(to_number(members.len()));
        }
        let around = NumberGroupsBuffer { starts: starts.into(), members: members.into() };
        known.retained = heap.retained_by_type_groups(set, &around, known.groups.len(), progress)?;
        Ok(known)
    }

    /// Returns the number of the group `namespace`, which is added with all around it when it is not in `numbers` yet.
    fn find_or_add(&mut self, namespace: &str, numbers: &mut BTreeMap<String, u32>) -> u32 {
        if let Some(number) = numbers.get(namespace) {
            return *number;
        }
        let mut parent = None;
        let ends = namespace.match_indices('.').map(|(place, _)| place).chain([namespace.len()]);
        for end in ends {
            let full_name = namespace.get(..end).unwrap_or(namespace);
            if let Some(number) = numbers.get(full_name) {
                parent = Some(*number);
                continue;
            }
            let number = to_number(self.groups.len());
            let name = full_name.rsplit('.').next().filter(|part| !part.is_empty()).unwrap_or(WITHOUT_NAMESPACE).to_owned();
            self.groups.push(TypeGroup { parent, name, full_name: full_name.to_owned(), total: TypeTotal::default(), groups: Vec::new(), types: Vec::new() });
            if let Some(outer) = parent.and_then(|place| self.groups.get_mut(to_place(place))) {
                outer.groups.push(number);
            }
            numbers.insert(full_name.to_owned(), number);
            parent = Some(number);
        }
        parent.unwrap_or_default()
    }

    /// Returns the group `number`.
    pub(crate) fn group(&self, number: u32) -> Option<&TypeGroup> {
        self.groups.get(to_place(number))
    }

    /// Returns the groups that are in no other, by their numbers.
    pub(crate) fn outermost(&self) -> impl Iterator<Item = u32> {
        self.groups.iter().zip(0_u32..).filter(|(group, _)| group.parent.is_none()).map(|(_, number)| number)
    }

    /// Returns what the objects below the group `number` retain, once it is known.
    pub(crate) fn retained(&self, number: u32) -> Option<u64> {
        self.retained.as_ref()?.get(to_place(number)).copied()
    }

    /// Returns for each group whether a type below it is among those for which `is_listed` holds.
    pub(crate) fn with_listed(&self, is_listed: impl Fn(u32) -> bool) -> Vec<bool> {
        let mut listed: Vec<bool> = self.groups.iter().map(|group| group.types.iter().any(|number| is_listed(*number))).collect();
        // A group stands behind the one around it, so that one way from the end is enough.
        for (place, group) in self.groups.iter().enumerate().rev() {
            let is_shown = listed.get(place).copied().unwrap_or_default();
            if let Some(outer) = group.parent.and_then(|number| listed.get_mut(to_place(number))) {
                *outer |= is_shown;
            }
        }
        listed
    }
}
