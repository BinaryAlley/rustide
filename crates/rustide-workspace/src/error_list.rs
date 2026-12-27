//! The [`ErrorList`] type.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    hash::{Hash, Hasher},
    ops::Range,
    path::{Path, PathBuf},
    sync::Arc,
};

use crate::{
    EarlierEntries, EntryPlace, EntrySources, ErrorListEntry, ErrorListEntryId, ErrorListSnapshot, ListedEntry, LiveReport, Severity, SourcePosition,
    document_edit::DocumentEdit,
    edit_log::EditLog,
    entry_order::{EntryOrder, file_order},
    error_list_snapshot::SeverityCounts,
    live_entries::LiveEntries,
};

/// The most entries a list keeps unless it is told otherwise (ERRORLIST-041).
const DEFAULT_LIMIT: usize = 100_000;

/// The errors, warnings and messages of the solution, from every source that finds some (ERRORLIST-050).
///
/// The entries are always in the order shown, in a tree: one more entry takes a number of steps that grows with the logarithm of their number, and nothing is
/// ever sorted as a whole. Beside it are the ids of the entries of each project and of each file, so that the end of a project and an edit of a document touch
/// only the entries they are about. A snapshot goes over all entries once, and shares each of them with the list.
///
/// This type is for one thread at a time. [`crate::SharedErrorList`] lets several threads fill a list that the user interface thread reads without waiting.
#[derive(Debug)]
pub struct ErrorList {
    /// The most entries that are kept.
    limit: usize,
    /// The id the next entry gets.
    next_id: u64,
    /// The last run of each source that began one.
    runs: HashMap<&'static str, SourceRun>,
    /// The number of the run that began last, as its source gave it.
    run_number: Option<u64>,
    /// Whether any source has reported something since the list was empty from the start: an entry, or the end of a run or of one of its projects.
    has_reports: bool,
    /// The entries in the order shown.
    order: BTreeMap<EntryOrder, ListedEntry>,
    /// What is known of each entry beside what is shown.
    entries: HashMap<ErrorListEntryId, KeptEntry>,
    /// The entry of each report, so that the same one again is no further entry (ERRORLIST-034).
    reports: HashMap<Report, ErrorListEntryId>,
    /// The entries of each project.
    projects: HashMap<ProjectOfSource, HashSet<ErrorListEntryId>>,
    /// The entries of each file.
    files: HashMap<PathBuf, FileEntries>,
    /// How many entries are left out.
    left_out: HashMap<LeftOut, usize>,
    /// The edits made since the first of the runs in `runs` began.
    edits: EditLog,
    /// The entries about open documents, found while typing. They are apart from those of builds, which they can hide.
    live: LiveEntries,
    /// Which of both are shown.
    sources: EntrySources,
}

/// The last run of a source.
#[derive(Debug, Clone, Copy)]
struct SourceRun {
    /// How many runs of the source began before it, plus one; 0 stands for what was reported before any.
    ordinal: u64,
    /// The number of the first edit made after it began, which is the first one that places it reports have to follow.
    first_edit: u64,
}

/// What the list knows of an entry beside what is shown.
#[derive(Debug)]
struct KeptEntry {
    /// Where it is in the order.
    order: EntryOrder,
    /// The run that reported it last.
    run: u64,
    /// What was reported.
    report: Report,
    /// What is shown for it: the same, or with its place moved by edits.
    shown: Arc<ErrorListEntry>,
}

/// What a source reported. Two reports are the same when they agree in source, severity, code, text, project and place, where the place is the one reported,
/// from which edits may have moved the entry.
#[derive(Debug, Clone)]
struct Report {
    /// The source.
    source: &'static str,
    /// The entry as it was reported.
    entry: Arc<ErrorListEntry>,
}

/// A project, or the lack of one, as one source reports it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct ProjectOfSource {
    /// The source.
    source: &'static str,
    /// The project's file.
    project: Option<PathBuf>,
}

/// The entries of a file.
#[derive(Debug)]
struct FileEntries {
    /// What the file is ordered by.
    order: Arc<str>,
    /// The entries.
    ids: HashSet<ErrorListEntryId>,
}

/// Which entries are counted together as left out.
#[derive(Debug, PartialEq, Eq, Hash)]
struct LeftOut {
    /// Their project.
    project: ProjectOfSource,
    /// The run that reported them.
    run: u64,
    /// Their severity.
    severity: Severity,
}

impl Report {
    /// Returns what two reports of the same error agree in.
    fn identity(&self) -> (&'static str, Severity, Option<&str>, &str, Option<&Path>, Option<&EntryPlace>) {
        let entry = &*self.entry;
        (
            self.source,
            entry.severity,
            entry.code.as_deref(),
            &entry.description,
            entry.project.as_ref().map(|project| project.path.as_path()),
            entry.place.as_ref(),
        )
    }

    /// Returns the project the report is about.
    fn project(&self) -> ProjectOfSource {
        ProjectOfSource { source: self.source, project: self.entry.project.as_ref().map(|project| project.path.clone()) }
    }
}

impl PartialEq for Report {
    fn eq(&self, other: &Self) -> bool {
        self.identity() == other.identity()
    }
}

impl Eq for Report {}

impl Hash for Report {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.identity().hash(state);
    }
}

impl ErrorList {
    /// Creates an empty list that keeps up to 100,000 entries (ERRORLIST-041).
    pub fn new() -> Self {
        Self::with_limit(DEFAULT_LIMIT)
    }

    /// Creates an empty list that keeps up to `limit` entries: the first ones in the order shown, so errors before warnings before messages. Those left out are
    /// only counted, each time they are reported.
    pub fn with_limit(limit: usize) -> Self {
        Self {
            limit,
            next_id: 0,
            runs: HashMap::new(),
            run_number: None,
            has_reports: false,
            order: BTreeMap::new(),
            entries: HashMap::new(),
            reports: HashMap::new(),
            projects: HashMap::new(),
            files: HashMap::new(),
            left_out: HashMap::new(),
            edits: EditLog::default(),
            live: LiveEntries::default(),
            sources: EntrySources::default(),
        }
    }

    /// Begins a run of `source`, such as a build, with the number `number`. The entries `source` added without a project go, and those of its projects stay
    /// until [`Self::finish_project`] (ERRORLIST-031). Places that are added from now on are those of the files as they are now, so they follow the edits made
    /// until they are added.
    pub fn begin_run(&mut self, source: &'static str, number: u64) {
        self.begin_run_without_number(source);
        self.run_number = Some(number);
    }

    /// Begins a run of `source` as [`Self::begin_run`] does, but of one that is no build, such as a restore of packages: the number of the last build stays.
    pub fn begin_run_without_number(&mut self, source: &'static str) {
        let ordinal = self.runs.get(source).map_or(1, |run| run.ordinal.saturating_add(1));
        self.runs.insert(source, SourceRun { ordinal, first_edit: self.edits.next_number() });
        if let Some(first_edit) = self.runs.values().map(|run| run.first_edit).min() {
            self.edits.forget_before(first_edit);
        }
        self.remove_earlier(&ProjectOfSource { source, project: None }, EarlierEntries::Remove);
    }

    /// Adds `entry`, which `source` found, unless the same one is there already (ERRORLIST-034).
    pub fn add(&mut self, source: &'static str, entry: ErrorListEntry) {
        self.has_reports = true;
        let run = self.runs.get(source).copied();
        let ordinal = run.map_or(0, |current| current.ordinal);
        let report = Report { source, entry: Arc::new(entry) };
        let moved = run.and_then(|current| moved_entry(&report.entry, |path, position| self.edits.map(path, position, current.first_edit)));
        let shown = moved.unwrap_or_else(|| Arc::clone(&report.entry));
        if let Some(id) = self.reports.get(&report).copied() {
            if let Some(kept) = self.entries.get_mut(&id) {
                kept.run = ordinal;
            }
            self.show(id, shown);
            return;
        }
        let id = ErrorListEntryId::new(self.next_id);
        self.next_id = self.next_id.saturating_add(1);
        self.insert(id, report, shown, ordinal);
        if self.entries.len() > self.limit
            && let Some(last) = self.order.last_key_value().map(|(order, _)| order.id)
            && let Some(removed) = self.remove(last)
        {
            let left_out = LeftOut { project: removed.report.project(), run: removed.run, severity: removed.order.severity };
            let count = self.left_out.entry(left_out).or_default();
            *count = count.saturating_add(1);
        }
    }

    /// Ends what the current run of `source` does with the project whose file is `project`: the entries that the project had before the run go, or only the
    /// errors among them, as `earlier` says (ERRORLIST-031). Entries that the run reported again stay.
    pub fn finish_project(&mut self, source: &'static str, project: &Path, earlier: EarlierEntries) {
        self.has_reports = true;
        self.remove_earlier(&ProjectOfSource { source, project: Some(project.to_path_buf()) }, earlier);
    }

    /// Ends a run as a whole. Entries of projects that it did not finish stay (ERRORLIST-031), and a run that found nothing has reported that from now on
    /// (ERRORLIST-005).
    pub const fn finish_run(&mut self) {
        self.has_reports = true;
    }

    /// Removes all entries of all sources, and forgets their runs (ERRORLIST-036).
    pub fn clear(&mut self) {
        *self = Self { next_id: self.next_id, sources: self.sources, ..Self::with_limit(self.limit) };
    }

    /// Puts what `report` says in the place of all entries found while typing about the document at `path` (DIAG-051).
    pub fn report_live(&mut self, path: &Path, report: &LiveReport) {
        let next_id = &mut self.next_id;
        self.live.replace(path, report, || {
            let id = ErrorListEntryId::new(*next_id);
            *next_id = next_id.saturating_add(1);
            id
        });
    }

    /// Removes the entries found while typing about the document at `path`, which was closed (DIAG-051), and returns whether anything was known of it.
    pub fn close_live(&mut self, path: &Path) -> bool {
        self.live.remove(path)
    }

    /// Shows the entries of `sources` from now on (DIAG-055).
    pub const fn show_sources(&mut self, sources: EntrySources) {
        self.sources = sources;
    }

    /// Makes the places in the document at `path` follow an edit that replaced its text from `replaced.start` to `replaced.end` by text ending at `new_end`
    /// (ERRORLIST-033). It takes as many steps as there are entries in that document.
    pub fn map_through_edit(&mut self, path: &Path, replaced: Range<SourcePosition>, new_end: SourcePosition) {
        self.map_through_edits(path, &[DocumentEdit { replaced, new_end }]);
    }

    /// Returns the entries of the sources that are shown, as they are now. It takes as many steps as there are entries.
    pub fn snapshot(&self) -> ErrorListSnapshot {
        let mut left_out = SeverityCounts::default();
        let mut entries: Vec<ListedEntry> = Vec::new();
        let mut live = if self.sources.has_live() { self.live.listed() } else { Vec::new() };
        if self.sources.has_build() {
            for (key, count) in &self.left_out {
                left_out.add(key.severity, *count);
            }
            let hidden = if self.sources.has_live() { self.live.hidden(|path| self.entries_of_file(path)) } else { HashSet::new() };
            let build_count = self.order.len().saturating_sub(hidden.len());
            // What a build found is left out last (DIAG-056).
            for (order, _) in live.drain(self.limit.saturating_sub(build_count).min(live.len())..) {
                left_out.add(order.severity, 1);
            }
            entries.reserve(build_count.saturating_add(live.len()));
            let mut live_left = live.into_iter().peekable();
            for (order, listed) in self.order.iter().filter(|(order, _)| !hidden.contains(&order.id)) {
                while let Some((_, before)) = live_left.next_if(|(live_order, _)| *live_order < order) {
                    entries.push(before);
                }
                entries.push(listed.clone());
            }
            entries.extend(live_left.map(|(_, listed)| listed));
        } else {
            entries.extend(live.into_iter().map(|(_, listed)| listed));
        }
        ErrorListSnapshot::new(entries, left_out, self.run_number, self.has_reports)
    }

    /// Returns the entries that builds have reported about the file at `path`, as they are shown.
    fn entries_of_file(&self, path: &Path) -> impl Iterator<Item = (ErrorListEntryId, &ErrorListEntry)> {
        let ids = self.files.get(path).into_iter().flat_map(|file| &file.ids);
        ids.filter_map(|id| Some((*id, &*self.entries.get(id)?.shown)))
    }

    /// Returns whether `source` began a run.
    pub(crate) fn has_run(&self, source: &str) -> bool {
        self.runs.contains_key(source)
    }

    /// Makes the places in the document at `path` follow `edits`, one after the other, and returns whether that moved any.
    pub(crate) fn map_through_edits(&mut self, path: &Path, edits: &[DocumentEdit]) -> bool {
        if !self.runs.is_empty() {
            self.edits.record(path, edits);
        }
        let follow = |entry: &ErrorListEntry| moved_entry(entry, |_, position| edits.iter().fold(position, |current, edit| edit.map(current)));
        let has_moved_live = self.live.move_entries(path, follow);
        self.move_entries(path, |kept| follow(&kept.shown)) || has_moved_live
    }

    /// Puts the places in the document at `path` back to where they were reported, because its edits are gone: it was closed without saving (ERRORLIST-033).
    /// Returns whether that moved any.
    pub(crate) fn forget_edits(&mut self, path: &Path) -> bool {
        self.edits.forget(path);
        self.move_entries(path, |kept| (kept.shown.place != kept.report.entry.place).then(|| Arc::clone(&kept.report.entry)))
    }

    /// Shows each entry of the file at `path` as `moved` returns it, and those for which it returns `None` as before. Returns whether there were others.
    fn move_entries(&mut self, path: &Path, moved: impl Fn(&KeptEntry) -> Option<Arc<ErrorListEntry>>) -> bool {
        let Some(file) = self.files.get(path) else { return false };
        let changed: Vec<(ErrorListEntryId, Arc<ErrorListEntry>)> = file.ids.iter().filter_map(|id| Some((*id, moved(self.entries.get(id)?)?))).collect();
        let has_changed = !changed.is_empty();
        for (id, entry) in changed {
            self.show(id, entry);
        }
        has_changed
    }

    /// Shows `entry` for the entry `id`, at the place in the order that it has now.
    fn show(&mut self, id: ErrorListEntryId, entry: Arc<ErrorListEntry>) {
        let Some(kept) = self.entries.get_mut(&id) else { return };
        let Some(mut listed) = self.order.remove(&kept.order) else { return };
        kept.order.follow(&entry);
        listed.entry = Arc::clone(&entry);
        kept.shown = entry;
        self.order.insert(kept.order.clone(), listed);
    }

    /// Adds the new entry `id`, which the run `run` reported as `report`, shown as `shown`.
    fn insert(&mut self, id: ErrorListEntryId, report: Report, shown: Arc<ErrorListEntry>, run: u64) {
        let file = shown.place.as_ref().map(|place| {
            let file = self.files.entry(place.path.clone()).or_insert_with(|| FileEntries { order: file_order(&place.path), ids: HashSet::new() });
            file.ids.insert(id);
            Arc::clone(&file.order)
        });
        let order = EntryOrder::new(&shown, id, file);
        self.projects.entry(report.project()).or_default().insert(id);
        self.reports.insert(report.clone(), id);
        self.order.insert(order.clone(), ListedEntry { id, source: report.source, entry: Arc::clone(&shown) });
        self.entries.insert(id, KeptEntry { order, run, report, shown });
    }

    /// Removes the entry `id` and returns what was known of it.
    fn remove(&mut self, id: ErrorListEntryId) -> Option<KeptEntry> {
        let removed = self.entries.remove(&id)?;
        self.order.remove(&removed.order);
        self.reports.remove(&removed.report);
        let project = removed.report.project();
        if let Some(ids) = self.projects.get_mut(&project) {
            ids.remove(&id);
            if ids.is_empty() {
                self.projects.remove(&project);
            }
        }
        if let Some(path) = removed.report.entry.place.as_ref().map(|place| &place.path)
            && let Some(file) = self.files.get_mut(path)
        {
            file.ids.remove(&id);
            if file.ids.is_empty() {
                self.files.remove(path);
            }
        }
        Some(removed)
    }

    /// Removes what runs before the current one reported for `project`, or only the errors among it, as `earlier` says.
    fn remove_earlier(&mut self, project: &ProjectOfSource, earlier: EarlierEntries) {
        let current = self.runs.get(project.source).map_or(0, |run| run.ordinal);
        let is_replaced = |run: u64, severity: Severity| run < current && (earlier == EarlierEntries::Remove || severity == Severity::Error);
        self.left_out.retain(|left_out, _| left_out.project != *project || !is_replaced(left_out.run, left_out.severity));
        let Some(ids) = self.projects.get(project) else { return };
        let replaced: Vec<ErrorListEntryId> =
            ids.iter().filter(|id| self.entries.get(id).is_some_and(|kept| is_replaced(kept.run, kept.order.severity))).copied().collect();
        for id in replaced {
            self.remove(id);
        }
    }
}

impl Default for ErrorList {
    fn default() -> Self {
        Self::new()
    }
}

/// Returns `entry` with its place moved as `map` says, or `None` when it stays where it is.
fn moved_entry(entry: &ErrorListEntry, map: impl Fn(&Path, SourcePosition) -> SourcePosition) -> Option<Arc<ErrorListEntry>> {
    let place = entry.place.as_ref()?;
    let [start, end] = [place.start, place.end].map(|position| position.map(|known| map(&place.path, known)));
    if (start, end) == (place.start, place.end) {
        return None;
    }
    Some(Arc::new(ErrorListEntry { place: Some(EntryPlace { path: place.path.clone(), start, end }), ..entry.clone() }))
}

#[cfg(test)]
#[path = "../tests/unit/error_list.rs"]
mod tests;
