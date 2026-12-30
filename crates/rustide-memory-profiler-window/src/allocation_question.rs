//! The [`AllocationQuestion`] and [`AllocationView`] types, and the names by which commands and state know what allocations are about.

use rustide_heap_snapshot::{AllocationPart, AllocationSubject};

/// What is asked about the allocations of a stretch of time (MEMPROF-092, MEMPROF-099).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AllocationView {
    /// Which types were allocated.
    Types,
    /// Which methods have allocated.
    Methods,
    /// The calls from the start of each thread downwards.
    Calls,
    /// The calls of all threads together.
    MergedCalls,
    /// The callers, beginning with the methods that allocated.
    Callers,
    /// The parts of the program whose methods have allocated.
    Parts,
    /// What was allocated and collected between two snapshots, by type (MEMPROF-095).
    Collected,
}

impl AllocationView {
    /// All views.
    const ALL: [Self; 7] = [Self::Types, Self::Methods, Self::Calls, Self::MergedCalls, Self::Callers, Self::Parts, Self::Collected];

    /// Returns the name by which commands and state know it.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Types => "types",
            Self::Methods => "methods",
            Self::Calls => "calls",
            Self::MergedCalls => "merged-calls",
            Self::Callers => "callers",
            Self::Parts => "parts",
            Self::Collected => "collected",
        }
    }

    /// Returns the view called `name`.
    pub(crate) fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|view| view.name() == name)
    }

    /// Returns whether it can be about a single type, method, part or call.
    pub(crate) const fn takes_subject(self) -> bool {
        match self {
            Self::Types | Self::Methods | Self::Calls | Self::MergedCalls | Self::Callers => true,
            Self::Parts | Self::Collected => false,
        }
    }
}

/// A question about the allocations of a stretch of time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AllocationQuestion {
    /// What is asked.
    pub(crate) view: AllocationView,
    /// What the answer is about, or everything without it.
    pub(crate) of: Option<AllocationSubject>,
    /// Which kind of parts is asked for, when it is about parts.
    pub(crate) kind: AllocationPart,
}

impl Default for AllocationQuestion {
    fn default() -> Self {
        Self { view: AllocationView::Types, of: None, kind: AllocationPart::Type }
    }
}

/// All kinds of parts.
const PARTS: [AllocationPart; 3] = [AllocationPart::Type, AllocationPart::Namespace, AllocationPart::Assembly];

/// Returns the name by which commands and state know `kind`.
pub(crate) const fn part_name(kind: AllocationPart) -> &'static str {
    match kind {
        AllocationPart::Type => "type",
        AllocationPart::Namespace => "namespace",
        AllocationPart::Assembly => "assembly",
    }
}

/// Returns the kind of part called `name`.
pub(crate) fn part_named(name: &str) -> Option<AllocationPart> {
    PARTS.into_iter().find(|kind| part_name(*kind) == name)
}

/// Returns the name of the row about `subject`. The names of methods are no use for that, because several methods can have the same.
pub(crate) fn subject_row(subject: AllocationSubject) -> String {
    match subject {
        AllocationSubject::Type(number) => format!("type-{number}"),
        AllocationSubject::Method(number) => format!("method-{number}"),
        AllocationSubject::Part(kind, number) => format!("part-{}-{number}", part_name(kind)),
        AllocationSubject::Place(number) => format!("call-{number}"),
    }
}

/// Returns what the row called `row` is about, if that is the name of one.
pub(crate) fn subject_of_row(row: &str) -> Option<AllocationSubject> {
    let (kind, number) = row.rsplit_once('-')?;
    // The digits alone, without the sign that a number may have.
    let number = number.bytes().all(|digit| digit.is_ascii_digit()).then(|| number.parse().ok())??;
    match kind {
        "type" => Some(AllocationSubject::Type(number)),
        "method" => Some(AllocationSubject::Method(number)),
        "call" => Some(AllocationSubject::Place(number)),
        _ => Some(AllocationSubject::Part(part_named(kind.strip_prefix("part-")?)?, number)),
    }
}

#[cfg(test)]
#[path = "../tests/unit/allocation_question.rs"]
mod tests;
