//! The [`LiveEntries`] type.

use std::{
    collections::{HashMap, HashSet, VecDeque},
    path::Path,
    sync::Arc,
};

use rustide_platform::PathMap;

use crate::{
    ErrorListEntry, ErrorListEntryId, ListedEntry, LiveReport, Severity, SourcePosition,
    entry_order::{EntryOrder, file_order},
};

/// What the source of these entries is called (ERRORLIST-050).
pub(crate) const LIVE_ANALYSIS: &str = "Live Analysis";

/// The entries of the Error List about open documents, found while typing (DIAG-050). A document has at most as many as an answer of the language service
/// (DIAG-042).
#[derive(Debug, Default)]
pub(crate) struct LiveEntries {
    /// The entries of each document, however its path is spelled (DIAG-052).
    documents: PathMap<LiveDocument>,
}

/// The entries of an open document.
#[derive(Debug)]
struct LiveDocument {
    /// The entries.
    entries: Vec<LiveEntry>,
    /// Whether what the compiler said about the file in a build is out of date (DIAG-053).
    replaces_build: bool,
}

/// An entry about an open document.
#[derive(Debug)]
struct LiveEntry {
    /// Where it is in the order.
    order: EntryOrder,
    /// What is shown.
    entry: Arc<ErrorListEntry>,
}

/// What stays the same of an entry when its document is edited.
type Words = (Severity, Option<String>, String);

impl LiveEntries {
    /// Puts the entries of `report` in the place of all of the document at `path` (DIAG-051). An entry that is there again keeps its id, so that it stays
    /// selected (DIAG-056); `next_id` returns the id of any other. Returns whether that changed anything: a document reports after each edit, and mostly its
    /// entries have followed that already.
    pub(crate) fn replace(&mut self, path: &Path, report: &LiveReport, mut next_id: impl FnMut() -> ErrorListEntryId) -> bool {
        let reported: Vec<ErrorListEntry> = report.entries(path).collect();
        let is_known =
            |document: &LiveDocument| document.replaces_build == report.replaces_build() && document.entries.iter().map(|live| &*live.entry).eq(&reported);
        if self.documents.get(path).is_some_and(is_known) {
            return false;
        }
        let mut known = KnownIds::new(self.documents.remove(path).map_or_else(Vec::new, |document| document.entries));
        let file = file_order(path);
        let found: Vec<(ErrorListEntry, Option<ErrorListEntryId>)> = reported
            .into_iter()
            .map(|entry| {
                let id = known.take_at_place(&entry);
                (entry, id)
            })
            .collect();
        let entries = found.into_iter().map(|(entry, at_place)| {
            let id = at_place.or_else(|| known.take_elsewhere(&entry)).unwrap_or_else(&mut next_id);
            LiveEntry { order: EntryOrder::new(&entry, id, Some(Arc::clone(&file))), entry: Arc::new(entry) }
        });
        let document = LiveDocument { entries: entries.collect(), replaces_build: report.replaces_build() };
        self.documents.insert(path, document);
        true
    }

    /// Removes all entries of the document at `path`, which was closed, and returns whether it was known.
    pub(crate) fn remove(&mut self, path: &Path) -> bool {
        self.documents.remove(path).is_some()
    }

    /// Shows each entry of the document at `path` as `moved` returns it, and those for which it returns `None` as before. Returns whether there were others.
    pub(crate) fn move_entries(&mut self, path: &Path, moved: impl Fn(&ErrorListEntry) -> Option<Arc<ErrorListEntry>>) -> bool {
        let Some(document) = self.documents.get_mut(path) else { return false };
        let mut has_changed = false;
        for live in &mut document.entries {
            if let Some(entry) = moved(&live.entry) {
                live.order.follow(&entry);
                live.entry = entry;
                has_changed = true;
            }
        }
        has_changed
    }

    /// Returns all entries, in the order shown.
    pub(crate) fn listed(&self) -> Vec<(&EntryOrder, ListedEntry)> {
        let all = self.documents.entries().flat_map(|(_, document)| &document.entries);
        let mut listed: Vec<(&EntryOrder, ListedEntry)> =
            all.map(|live| (&live.order, ListedEntry { id: live.order.id, source: LIVE_ANALYSIS, entry: Arc::clone(&live.entry) })).collect();
        listed.sort_unstable_by_key(|(order, _)| *order);
        listed
    }

    /// Returns those entries of a build that are not shown beside these ones (DIAG-052, DIAG-053). `build_entries` returns the entries of a file that builds
    /// have reported.
    pub(crate) fn hidden<'list, Entries: Iterator<Item = (ErrorListEntryId, &'list ErrorListEntry)>>(
        &'list self,
        build_entries: impl Fn(&'list Path) -> Entries,
    ) -> HashSet<ErrorListEntryId> {
        let mut hidden = HashSet::new();
        for (path, document) in self.documents.entries() {
            let same: HashSet<_> = document.entries.iter().map(|live| same_error(&live.entry)).collect();
            let gives_way = |entry: &ErrorListEntry| (document.replaces_build && is_of_compiler(entry)) || same.contains(&same_error(entry));
            hidden.extend(build_entries(path).filter(|(_, entry)| gives_way(entry)).map(|(id, _)| id));
        }
        hidden
    }
}

/// The ids of the entries that a document had, for those that it has again.
#[derive(Debug)]
struct KnownIds {
    /// The entries, by what they say, in the order of the text.
    entries: HashMap<Words, VecDeque<LiveEntry>>,
}

impl KnownIds {
    /// Creates the one of `entries`.
    fn new(entries: Vec<LiveEntry>) -> Self {
        let mut by_words: HashMap<Words, VecDeque<LiveEntry>> = HashMap::new();
        for live in entries {
            by_words.entry(words_of(&live.entry)).or_default().push_back(live);
        }
        Self { entries: by_words }
    }

    /// Takes the id of the entry that says the same as `entry` at the same place.
    fn take_at_place(&mut self, entry: &ErrorListEntry) -> Option<ErrorListEntryId> {
        let start = start_of(entry);
        let same = self.entries.get_mut(&words_of(entry))?;
        let index = same.iter().position(|live| start_of(&live.entry) == start)?;
        same.remove(index).map(|live| live.order.id)
    }

    /// Takes the id of the first entry left that says the same as `entry`.
    fn take_elsewhere(&mut self, entry: &ErrorListEntry) -> Option<ErrorListEntryId> {
        self.entries.get_mut(&words_of(entry))?.pop_front().map(|live| live.order.id)
    }
}

/// Returns where `entry` begins.
fn start_of(entry: &ErrorListEntry) -> Option<SourcePosition> {
    entry.place.as_ref().and_then(|place| place.start)
}

/// Returns what `entry` says.
fn words_of(entry: &ErrorListEntry) -> Words {
    (entry.severity, entry.code.clone(), entry.description.clone())
}

/// Returns what an entry of a build and one found while typing agree in when they are about the same error of a file: the severity, the code and the line. The
/// text is left out, since the compiler can have another language or version (DIAG-052).
fn same_error(entry: &ErrorListEntry) -> (Severity, Option<&str>, Option<u32>) {
    (entry.severity, entry.code.as_deref(), start_of(entry).map(|start| start.line))
}

/// Returns whether the C# compiler made `entry`: its code is `CS` and digits (DIAG-053).
fn is_of_compiler(entry: &ErrorListEntry) -> bool {
    let number = entry.code.as_deref().and_then(|code| code.strip_prefix("CS"));
    number.is_some_and(|digits| !digits.is_empty() && digits.bytes().all(|digit| digit.is_ascii_digit()))
}

#[cfg(test)]
#[path = "../tests/unit/live_entries.rs"]
mod tests;
