//! The [`SymbolResultArrangement`] type: which places of a results window are shown, in which order, and in which groups.

use std::{
    array,
    collections::{BTreeSet, HashMap},
    path::PathBuf,
};

use rustide_language::ReferenceKind;
use rustide_platform::PathSet;

use crate::{
    symbol_result_grouping::{GroupLevel, SymbolResultGrouping},
    symbol_result_places::SymbolResultPlaces,
    symbol_results::compare_projects,
    symbol_results_rows::SymbolResultEntry,
};

/// The most levels that groups have.
const MOST_LEVELS: usize = 2;

/// A heading of the results and the places below it (GODEF-004, FINDREF-007).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SymbolResultGroup {
    /// The name of the project that its places are in, or an empty text for a definition that stands in none. For a file it is the whole path.
    pub(crate) project: String,
    /// The number of the definition that its places use, unless it stands for a project with all its places.
    pub(crate) definition: Option<u32>,
    /// What the heading names.
    pub(crate) named: GroupLevel,
    /// In how many other groups it stands.
    pub(crate) level: usize,
    /// The position of its first place among those that are shown.
    pub(crate) first: usize,
    /// How many places it holds.
    pub(crate) count: usize,
}

impl SymbolResultGroup {
    /// Creates the group of the `count` places from the position `first` on that are in the project `project`.
    pub(crate) const fn of_project(project: String, first: usize, count: usize) -> Self {
        Self { project, definition: None, named: GroupLevel::Project, level: 0, first, count }
    }

    /// Returns what tells the group apart from all others, as commands and the state write it (FINDREF-022).
    pub(crate) fn id(&self) -> String {
        match (self.named, self.definition) {
            (GroupLevel::Project, Some(definition)) => format!("definition {definition} > {}", self.project),
            (GroupLevel::Definition, Some(definition)) if self.level > 0 => format!("{} > definition {definition}", self.project),
            (GroupLevel::Definition, Some(definition)) => format!("definition {definition}"),
            (GroupLevel::Project | GroupLevel::Definition, None) | (GroupLevel::File, _) => self.project.clone(),
        }
    }
}

/// The files whose places are shown.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) enum PlacesInScope {
    /// All.
    #[default]
    All,
    /// Those of the project with this name, whatever its target framework, or none when there is no such project.
    Project(Option<String>),
    /// Those in these files.
    Files(Vec<PathBuf>),
}

/// What decides how places are arranged.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct ArrangementRequest {
    /// Their groups.
    pub(crate) grouping: SymbolResultGrouping,
    /// Which places are in the scope.
    pub(crate) scope: PlacesInScope,
    /// The text that a place must have in one of its columns, whatever its capitals. An empty one leaves all.
    pub(crate) text: String,
}

/// The places that a results window shows, by their positions in [`SymbolResultPlaces`], and their groups.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct SymbolResultArrangement {
    /// The places that are shown, in the order shown.
    order: Vec<usize>,
    /// Where each place is in that order, by its position. Places behind the end are not shown either.
    positions: Vec<Option<usize>>,
    /// The groups in the order shown, each before those in it.
    groups: Vec<SymbolResultGroup>,
    /// The position in the order of the place with the longest line of text.
    widest: Option<usize>,
}

/// Where a place stands among the others: its groups, its file, line and column, and its position.
type SortKey = ([usize; MOST_LEVELS], usize, u32, u32, usize);

impl SymbolResultArrangement {
    /// Creates the arrangement of all of `entries` as they are, in `groups`.
    pub(crate) fn in_groups(entries: &[SymbolResultEntry], groups: Vec<SymbolResultGroup>) -> Self {
        let widest = entries.iter().enumerate().max_by_key(|(_, entry)| text_length(entry)).map(|(index, _)| index);
        Self { order: (0..entries.len()).collect(), positions: (0..entries.len()).map(Some).collect(), groups, widest }
    }

    /// Arranges `places` as `request` says: projects by name, definitions by number, and below them the places by file name, line and column (FINDREF-007).
    /// Places that use no definition stay in the order they have (GODEF-004). Below files each place stands once, however many
    /// projects the file is in (REFHINT-054). It looks at every place, so it is work for the background when there are many.
    pub(crate) fn new(places: &SymbolResultPlaces, request: &ArrangementRequest) -> Self {
        let filter = PlaceFilter::new(places, request);
        let shown: Vec<(usize, &SymbolResultEntry)> = places.iter_from(0).filter(|(_, entry)| filter.accepts(entry)).collect();
        let projects = project_ranks(&shown);
        let files = file_ranks(&shown);
        let is_by_file = request.grouping == SymbolResultGrouping::ByFile;
        let paths = if is_by_file { path_ranks(&shown) } else { HashMap::new() };
        let levels = request.grouping.levels();
        let key_at = |level: usize, entry: &SymbolResultEntry| match levels.get(level) {
            Some(GroupLevel::Project) => projects.get(entry.project.as_str()).copied().unwrap_or_default(),
            Some(GroupLevel::Definition) => entry.usage.as_ref().and_then(|usage| usize::try_from(usage.definition).ok()).unwrap_or_default(),
            Some(GroupLevel::File) => paths.get(&entry.file.number).copied().unwrap_or_default(),
            None => 0,
        };
        let edits = places.edits();
        let mut keys: Vec<SortKey> = shown
            .iter()
            .map(|(index, entry)| {
                let groups = array::from_fn(|level| key_at(level, entry));
                if entry.usage.is_none() {
                    return (groups, 0, 0, 0, *index);
                }
                let start = entry.span_after(&edits).start;
                (groups, files.get(&entry.file.number).copied().unwrap_or_default(), start.line, start.column.unwrap_or_default(), *index)
            })
            .collect();
        keys.sort_unstable();
        let mut arranged = Self { positions: vec![None; places.count()], ..Self::default() };
        let mut previous = None;
        let mut previous_place = None;
        let mut longest = 0;
        for (groups, _, line, column, index) in keys {
            let Some(entry) = places.get(index) else { continue };
            if previous_place.replace((groups, line, column)) == Some((groups, line, column)) && is_by_file {
                continue;
            }
            arranged.add(index, entry, (levels, previous.map_or(Some(0), |before| first_difference(before, groups))));
            previous = Some(groups);
            let length = text_length(entry);
            if arranged.widest.is_none() || length > longest {
                longest = length;
                arranged.widest = arranged.order.len().checked_sub(1);
            }
        }
        arranged
    }

    /// Adds the place `entry` with the position `index` behind the others, in groups of `levels`, of which those from the level `opened` on begin with it.
    fn add(&mut self, index: usize, entry: &SymbolResultEntry, (levels, opened): (&[GroupLevel], Option<usize>)) {
        let first = self.order.len();
        if let Some(position) = self.positions.get_mut(index) {
            *position = Some(first);
        }
        self.order.push(index);
        for (level, named) in levels.iter().copied().enumerate().skip(opened.unwrap_or(levels.len())) {
            let around = levels.iter().take(level.saturating_add(1));
            let is_in = |wanted: GroupLevel| around.clone().any(|known| *known == wanted);
            let project = if is_in(GroupLevel::File) {
                entry.file.path_text.clone()
            } else if is_in(GroupLevel::Project) {
                entry.project.clone()
            } else {
                String::new()
            };
            let definition = entry.usage.as_ref().map(|usage| usage.definition).filter(|_| is_in(GroupLevel::Definition));
            self.groups.push(SymbolResultGroup { project, definition, named, level, first, count: 0 });
        }
        // The place is in the last group of each level.
        let mut inner = usize::MAX;
        for group in self.groups.iter_mut().rev() {
            if group.level < inner {
                inner = group.level;
                group.count = group.count.saturating_add(1);
            }
            if inner == 0 {
                break;
            }
        }
    }

    /// Returns the arrangement with only those places whose positions `is_kept` accepts, and without the groups that lose all of theirs.
    pub(crate) fn keeping(&self, is_kept: impl Fn(usize) -> bool) -> Self {
        // How many places are kept before each position in the order.
        let mut kept_before = Vec::with_capacity(self.order.len().saturating_add(1));
        let mut kept = Self { positions: vec![None; self.positions.len()], ..Self::default() };
        for index in &self.order {
            kept_before.push(kept.order.len());
            if is_kept(*index) {
                if let Some(position) = kept.positions.get_mut(*index) {
                    *position = Some(kept.order.len());
                }
                kept.order.push(*index);
            }
        }
        let before = |position: usize| kept_before.get(position).copied().unwrap_or(kept.order.len());
        let remaining = |group: &SymbolResultGroup| {
            let first = before(group.first);
            let count = before(group.first.saturating_add(group.count)).saturating_sub(first);
            (count > 0).then(|| SymbolResultGroup { first, count, ..group.clone() })
        };
        kept.groups = self.groups.iter().filter_map(remaining).collect();
        kept
    }

    /// Returns the positions of the places that are shown, in the order shown.
    pub(crate) fn order(&self) -> &[usize] {
        &self.order
    }

    /// Returns where the place with the position `index` is in the order, or `None` when it is not shown.
    pub(crate) fn position(&self, index: usize) -> Option<usize> {
        self.positions.get(index).copied().flatten()
    }

    /// Returns the groups in the order shown, each before those in it.
    pub(crate) fn groups(&self) -> &[SymbolResultGroup] {
        &self.groups
    }

    /// Returns the position in the order of the place whose line of text is the longest, about.
    pub(crate) const fn widest(&self) -> Option<usize> {
        self.widest
    }
}

/// Decides which places are shown.
struct PlaceFilter<'request> {
    /// What was asked for.
    request: &'request ArrangementRequest,
    /// The text of the request in lower case.
    text: String,
    /// The numbers of the files in the scope, when that consists of files.
    files: Option<BTreeSet<usize>>,
}

impl<'request> PlaceFilter<'request> {
    /// Creates the filter of `request` for `places`.
    fn new(places: &SymbolResultPlaces, request: &'request ArrangementRequest) -> Self {
        let files = match &request.scope {
            PlacesInScope::All | PlacesInScope::Project(_) => None,
            PlacesInScope::Files(paths) => {
                let wanted: PathSet = paths.iter().cloned().collect();
                let mut asked: HashMap<usize, bool> = HashMap::new();
                for (_, entry) in places.iter_from(0) {
                    asked.entry(entry.file.number).or_insert_with(|| wanted.contains(&entry.file.path));
                }
                Some(asked.into_iter().filter(|(_, is_wanted)| *is_wanted).map(|(number, _)| number).collect())
            }
        };
        Self { request, text: request.text.to_lowercase(), files }
    }

    /// Returns whether `entry` is shown.
    fn accepts(&self, entry: &SymbolResultEntry) -> bool {
        let is_in_scope = match &self.request.scope {
            PlacesInScope::All => true,
            PlacesInScope::Project(project) => project.as_deref().is_some_and(|name| is_project(&entry.project, name)),
            PlacesInScope::Files(_) => self.files.as_ref().is_some_and(|files| files.contains(&entry.file.number)),
        };
        is_in_scope && (self.text.is_empty() || self.has_text(entry))
    }

    /// Returns whether one of the columns of `entry` has the text that was asked for (FINDREF-019).
    fn has_text(&self, entry: &SymbolResultEntry) -> bool {
        let has = |column: &str| column.to_lowercase().contains(&self.text);
        let kind = entry.usage.as_ref().map_or("", |usage| kind_text(usage.kind));
        has(&entry.code)
            || has(&entry.file.path_text)
            || has(&entry.project)
            || has(kind)
            || entry.start_line.to_string().contains(&self.text)
            || entry.start_column.to_string().contains(&self.text)
    }
}

/// Returns whether the project that a place names `told` is the one that the solution calls `name`: one with several target frameworks has the framework behind
/// its name (FINDREF-002).
fn is_project(told: &str, name: &str) -> bool {
    told.strip_prefix(name).is_some_and(|rest| rest.is_empty() || (rest.starts_with(" (") && rest.ends_with(')')))
}

/// Returns what the column Kind says of a use (FINDREF-010).
pub(crate) const fn kind_text(kind: ReferenceKind) -> &'static str {
    match kind {
        ReferenceKind::Read => "Read",
        ReferenceKind::Write => "Write",
        ReferenceKind::ReadWrite => "Read, Write",
        ReferenceKind::Constructor => "Constructor",
        ReferenceKind::Name => "Name",
        ReferenceKind::Other => "",
    }
}

/// Returns the place of each project of `shown` in their order by name.
fn project_ranks<'places>(shown: &[(usize, &'places SymbolResultEntry)]) -> HashMap<&'places str, usize> {
    let mut names: Vec<&str> = shown.iter().map(|(_, entry)| entry.project.as_str()).collect::<BTreeSet<_>>().into_iter().collect();
    names.sort_by(|first, second| compare_projects(first, second));
    names.into_iter().enumerate().map(|(rank, name)| (name, rank)).collect()
}

/// Returns the place of each file of `shown`, by its number, in their order by name and then by path.
fn file_ranks(shown: &[(usize, &SymbolResultEntry)]) -> HashMap<usize, usize> {
    let files: HashMap<usize, _> = shown.iter().map(|(_, entry)| (entry.file.number, &entry.file)).collect();
    let mut sorted: Vec<_> = files.into_values().map(|file| (file.name.to_lowercase(), &file.path_text, file.number)).collect();
    sorted.sort_unstable();
    sorted.into_iter().enumerate().map(|(rank, (_, _, number))| (number, rank)).collect()
}

/// Returns the place of each file of `shown`, by its number, in their order by path.
fn path_ranks(shown: &[(usize, &SymbolResultEntry)]) -> HashMap<usize, usize> {
    let files: HashMap<usize, &str> = shown.iter().map(|(_, entry)| (entry.file.number, entry.file.path_text.as_str())).collect();
    let mut sorted: Vec<_> = files.into_iter().map(|(number, path)| (path.to_lowercase(), path, number)).collect();
    sorted.sort_unstable();
    sorted.into_iter().enumerate().map(|(rank, (_, _, number))| (number, rank)).collect()
}

/// Returns the first level in which `before` and `after` are in different groups.
fn first_difference(before: [usize; MOST_LEVELS], after: [usize; MOST_LEVELS]) -> Option<usize> {
    before.iter().zip(&after).position(|(first, second)| first != second)
}

/// Returns about how long the line of text is that stands for `entry` in the list view.
fn text_length(entry: &SymbolResultEntry) -> usize {
    entry.file.path_text.len().saturating_add(entry.code.len())
}

#[cfg(test)]
#[path = "../tests/unit/symbol_result_arrangement.rs"]
mod tests;
