//! The [`ContentFindings`] and [`ContentFinding`] types.

use rustide_heap_snapshot::{AnalysisProgress, EqualTextGroup, ObjectNumber};
use rustide_workspace::{ChosenSet, EmptyArrayFinding, EqualStrings, HandlerFinding, HeapSet, KeptHeap, MemoryQueryError, WantedSet, shown_program_name};
use serde_json::{Value, json};

use crate::{numbers::to_count, type_text::TypeText};

/// How many groups or objects each finding names (MEMPROF-067).
pub(crate) const NAMED_COUNT: usize = 5;

/// How many characters of a text the row of a group has.
const SHORT_TEXT_LENGTH: u64 = 100;

/// What stands out in the texts and values of a snapshot with contents (MEMPROF-067). All of it comes from what the program has in memory, so an agent needs
/// the permission of MEMPROF-144 for it.
#[derive(Debug, Clone)]
pub(crate) struct ContentFindings {
    /// The strings with equal texts.
    pub(crate) strings: EqualStrings,
    /// The nearly empty arrays.
    pub(crate) arrays: EmptyArrayFinding,
    /// What only delegates hold, once the retained sizes are known.
    pub(crate) handlers: Option<HandlerFinding>,
}

/// A finding that can be opened as a set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ContentFinding {
    /// The strings of the group at this place of the equal ones, or of all groups.
    EqualStrings(Option<usize>),
    /// The nearly empty arrays.
    EmptyArrays,
    /// What only delegates hold.
    EventHandlers,
}

/// The objects of a finding.
#[derive(Debug)]
pub(crate) enum FoundObjects {
    /// They are worked out already.
    Chosen(ChosenSet),
    /// Some of the equal strings, which are to be put together.
    Wanted(WantedSet),
}

impl ContentFinding {
    /// Returns its heading.
    pub(crate) const fn heading(self) -> &'static str {
        match self {
            Self::EqualStrings(_) => "Equal strings",
            Self::EmptyArrays => "Nearly empty arrays",
            Self::EventHandlers => "Event handlers that hold objects",
        }
    }
}

impl FoundObjects {
    /// Returns them as a set of `heap`.
    ///
    /// # Errors
    ///
    /// Returns a [`MemoryQueryError`] when `progress` was canceled or there is too little memory.
    pub(crate) fn choose(self, heap: &KeptHeap, progress: &AnalysisProgress) -> Result<ChosenSet, MemoryQueryError> {
        match self {
            Self::Chosen(chosen) => Ok(chosen),
            Self::Wanted(wanted) => heap.choose(&wanted, progress),
        }
    }
}

impl ContentFindings {
    /// Works out what stands out in `heap`, as far as it knows what that needs. What `known` has already is not worked out again. This takes long.
    ///
    /// # Errors
    ///
    /// Returns a [`MemoryQueryError`] when the snapshot has no contents, `progress` was canceled or there is too little memory.
    pub(crate) fn work_out(heap: &KeptHeap, known: Option<&Self>, progress: &AnalysisProgress) -> Result<Self, MemoryQueryError> {
        let (strings, arrays) = match known {
            Some(found) => (found.strings.clone(), found.arrays.clone()),
            None => (heap.equal_strings(&HeapSet::all(), progress)?, heap.nearly_empty_arrays(NAMED_COUNT, progress)?),
        };
        let handlers = if heap.type_retained_sizes().is_some() { Some(heap.held_by_handlers(NAMED_COUNT, progress)?) } else { None };
        Ok(Self { strings, arrays, handlers })
    }

    /// Returns the objects of `finding`.
    ///
    /// # Errors
    ///
    /// Returns that there are none, or that they are not known yet.
    pub(crate) fn objects_of(&self, finding: ContentFinding) -> Result<FoundObjects, String> {
        match finding {
            ContentFinding::EqualStrings(Some(place)) if place >= self.strings.groups().len() => Err("There is no such group of equal strings.".to_owned()),
            ContentFinding::EqualStrings(place) => Ok(FoundObjects::Wanted(WantedSet::WithEqualText(self.strings.clone(), place))),
            ContentFinding::EmptyArrays => Ok(FoundObjects::Chosen(self.arrays.arrays.clone())),
            ContentFinding::EventHandlers => {
                let missing = "This is known as soon as the retained sizes of the snapshot are worked out.";
                self.handlers.as_ref().map(|found| FoundObjects::Chosen(found.objects.clone())).ok_or_else(|| missing.to_owned())
            }
        }
    }

    /// Returns what a person sees of it, with the objects of `heap`.
    pub(crate) fn state(&self, heap: &KeptHeap) -> Value {
        let group = |(place, known): (usize, &EqualTextGroup)| {
            json!({
                "group": place.saturating_add(1),
                "text": quoted_text(heap, known.first),
                "wastedBytes": known.wasted_bytes,
                "objects": known.object_count,
            })
        };
        let object = |number: ObjectNumber| {
            json!({
                "row": format!("object-{}", number.get()),
                "type": heap.type_of(number).map(|kind| TypeText::of(heap, kind).full_name),
            })
        };
        let with = |mut row: Value, name: &str, bytes: Option<u64>| {
            if let Value::Object(fields) = &mut row {
                fields.insert(name.to_owned(), bytes.into());
            }
            row
        };
        let arrays = self.arrays.largest.iter().map(|array| with(object(array.object), "wastedBytes", Some(array.wasted_bytes)));
        json!({
            "equalStrings": {
                "wastedBytes": self.strings.wasted_bytes(),
                "objects": self.strings.string_count(),
                "groupCount": self.strings.groups().len(),
                "largest": self.strings.groups().iter().take(NAMED_COUNT).enumerate().map(group).collect::<Vec<_>>(),
            },
            "nearlyEmptyArrays": {
                "wastedBytes": self.arrays.wasted_bytes,
                "objects": self.arrays.arrays.total.object_count,
                "largest": arrays.collect::<Vec<_>>(),
            },
            "eventHandlers": self.handlers.as_ref().map(|found| json!({
                "retainedBytes": found.retained_bytes,
                "objects": found.objects.total.object_count,
                "largest": found.largest.iter().map(|held| with(object(*held), "retained-bytes", heap.retained_size_of(*held))).collect::<Vec<_>>(),
            })),
        })
    }
}

/// Returns the beginning of the text of the string `object` in one line and in quotation marks, with dots behind it when there is more.
pub(crate) fn quoted_text(heap: &KeptHeap, object: ObjectNumber) -> String {
    let Some(values) = heap.values_of(object) else { return String::new() };
    let text = shown_program_name(&values.text(0..SHORT_TEXT_LENGTH).unwrap_or_default());
    let ending = if values.element_count() > SHORT_TEXT_LENGTH { "..." } else { "" };
    format!("\"{text}\"{ending}")
}

/// Returns how many of `count` are not among the named ones.
pub(crate) fn unnamed(count: usize) -> u64 {
    to_count(count.saturating_sub(NAMED_COUNT))
}
