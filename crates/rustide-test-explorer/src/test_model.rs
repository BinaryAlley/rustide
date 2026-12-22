//! The [`TestModel`] type.

use std::{
    collections::{HashMap, HashSet},
    hash::{DefaultHasher, Hash as _, Hasher as _},
    path::PathBuf,
    sync::Arc,
};

use rustide_user_interface::RowExpansion;

use crate::{
    TestItem, TestReport, TestState,
    result_text::ResultTexts,
    test_rows::{RowKind, TestRow, TestRows},
};

/// What names a test among all: its project, the framework and its identifier.
type TestName = (PathBuf, String, String);

/// What names the method of a test among all: its project, the framework, the namespace, the class and the method.
type MethodName = (PathBuf, String, Option<String>, Option<String>, String);

/// What the tests are sorted by: the name of each group from the project inwards and at last that of the test, each without regard to case first, then as it
/// is, then by its kind and by what tells two of the same name apart.
type SortKey = Vec<(String, String, RowKind, String)>;

/// A group that a test is in.
#[derive(Debug, Clone, PartialEq, Eq)]
struct GroupStep {
    /// What the group stands for.
    kind: RowKind,
    /// The name of the group as the list writes it, without its number of tests.
    name: String,
    /// What tells the group from others of its kind in the same group: two projects can have the same name.
    identity: String,
}

/// The result of a test.
#[derive(Debug, Clone)]
struct ShownResult {
    /// How the test ended. It is never [`TestState::NotRun`].
    state: TestState,
    /// How long the test took.
    duration_microseconds: u64,
    /// What the test left behind in words.
    texts: Arc<ResultTexts>,
    /// Whether the result is older than the last build of the project.
    is_outdated: bool,
}

/// A test with its result.
#[derive(Debug)]
struct TestEntry {
    /// The test.
    item: Arc<TestItem>,
    /// Its result, if it has one.
    result: Option<ShownResult>,
}

/// A row of the whole tree, shown or folded away.
#[derive(Debug)]
struct TreeNode {
    /// What names the row among all.
    key: u64,
    /// What the row stands for.
    kind: RowKind,
    /// The name without the number of tests.
    name: String,
    /// How many groups the row is in.
    level: usize,
    /// The group the row is in.
    parent: Option<usize>,
    /// The position after the last row below this one.
    end: usize,
    /// The test, for a row that is one.
    entry: Option<usize>,
}

/// What a row knows of the tests it stands for.
#[derive(Debug, Clone, Copy, Default)]
struct Totals {
    /// How many tests are in each state, in the order of [`TestState::ALL`].
    counts: [usize; 4],
    /// How many tests have a result.
    result_count: usize,
    /// How many of the results are outdated.
    outdated_count: usize,
    /// How long the tests with a result took together.
    duration_microseconds: u64,
}

impl Totals {
    /// Returns what the row of the test `entry` knows.
    fn of(entry: &TestEntry) -> Self {
        let mut totals = Self::default();
        let state = entry.result.as_ref().map_or(TestState::NotRun, |result| result.state);
        if let Some(count) = totals.counts.get_mut(state.place()) {
            *count = 1;
        }
        if let Some(result) = &entry.result {
            totals.result_count = 1;
            totals.outdated_count = usize::from(result.is_outdated);
            totals.duration_microseconds = result.duration_microseconds;
        }
        totals
    }

    /// Adds what a row below this one knows.
    fn add(&mut self, inner: Self) {
        for (count, added) in self.counts.iter_mut().zip(inner.counts) {
            *count = count.saturating_add(added);
        }
        self.result_count = self.result_count.saturating_add(inner.result_count);
        self.outdated_count = self.outdated_count.saturating_add(inner.outdated_count);
        self.duration_microseconds = self.duration_microseconds.saturating_add(inner.duration_microseconds);
    }

    /// Returns the state the row shows: of its tests' states the first that occurs in the order of [`TestState::ALL`] (TESTEXP-024).
    fn state(&self) -> TestState {
        let occurring = TestState::ALL.into_iter().zip(self.counts).find(|(_, count)| *count > 0);
        occurring.map_or(TestState::NotRun, |(state, _)| state)
    }
}

/// The tests of the solution with their results, as a tree by project, namespace and class (TESTEXP-020), and which of its groups are folded. A group is
/// unfolded until it is folded, so that tests that are found are shown.
///
/// It is changed and read off the user interface thread only: what the window shows are the rows of [`Self::snapshot`].
#[derive(Debug, Default)]
pub(crate) struct TestModel {
    /// The tests, in the order of the tree.
    entries: Vec<TestEntry>,
    /// The position of each test in `entries`.
    places: HashMap<TestName, usize>,
    /// The rows of the whole tree, each group before what is in it.
    nodes: Vec<TreeNode>,
    /// The keys of the groups that are folded.
    folded: HashSet<u64>,
    /// How many snapshots were taken.
    sequence: u64,
}

impl TestModel {
    /// Takes `tests` as all tests of the solution. A test that was there before keeps its result, and groups stay as they were folded. A test that occurs
    /// twice counts once.
    pub(crate) fn replace_tests(&mut self, tests: Vec<TestItem>) {
        let mut results: HashMap<TestName, ShownResult> = self.entries.drain(..).filter_map(|entry| Some((test_name(&entry.item), entry.result?))).collect();
        let several_frameworks = projects_with_several_frameworks(&tests);
        let mut case_counts: HashMap<MethodName, usize> = HashMap::new();
        let mut seen: HashSet<TestName> = HashSet::new();
        let unique: Vec<TestItem> = tests.into_iter().filter(|test| seen.insert(test_name(test))).collect();
        for test in &unique {
            if let Some(method) = method_name(test) {
                let count = case_counts.entry(method).or_default();
                *count = count.saturating_add(1);
            }
        }
        let mut placed: Vec<(Vec<GroupStep>, TestEntry)> = unique
            .into_iter()
            .map(|test| {
                let groups = groups_of(&test, &several_frameworks, &case_counts);
                let result = results.remove(&test_name(&test));
                (groups, TestEntry { item: Arc::new(test), result })
            })
            .collect();
        placed.sort_by_cached_key(|(groups, entry)| sort_key(groups, &entry.item));
        self.build_tree(placed);
    }

    /// Makes the rows of the whole tree from the tests `placed`, which are sorted, each with the groups it is in.
    fn build_tree(&mut self, placed: Vec<(Vec<GroupStep>, TestEntry)>) {
        self.nodes.clear();
        self.places.clear();
        let mut open: Vec<(GroupStep, usize)> = Vec::new();
        for (groups, entry) in placed {
            let shared = open.iter().zip(&groups).take_while(|((step, _), group)| step == *group).count();
            self.close_groups(&mut open, shared);
            for group in groups.into_iter().skip(shared) {
                let position = self.add_node(open.last().map(|(_, parent)| *parent), group.kind, (group.name.clone(), &group.identity), None);
                open.push((group, position));
            }
            let place = self.entries.len();
            let named = (entry.item.name.clone(), entry.item.identifier.as_str());
            self.add_node(open.last().map(|(_, parent)| *parent), RowKind::Test, named, Some(place));
            self.places.insert(test_name(&entry.item), place);
            self.entries.push(entry);
        }
        self.close_groups(&mut open, 0);
    }

    /// Adds a row of `kind` to the tree, in the group at `parent`, and returns its position. It has the name `name`, and `identity` tells it from others of
    /// its kind in the same group.
    fn add_node(&mut self, parent: Option<usize>, kind: RowKind, (name, identity): (String, &str), entry: Option<usize>) -> usize {
        let above = parent.and_then(|position| self.nodes.get(position));
        let mut hasher = DefaultHasher::new();
        (above.map(|node| node.key), kind.name(), identity).hash(&mut hasher);
        let level = above.map_or(0, |node| node.level.saturating_add(1));
        let position = self.nodes.len();
        self.nodes.push(TreeNode { key: hasher.finish(), kind, name, level, parent, end: position.saturating_add(1), entry });
        position
    }

    /// Ends the groups of `open` after the first `kept`: what follows in the tree is not in them.
    fn close_groups(&mut self, open: &mut Vec<(GroupStep, usize)>, kept: usize) {
        let end = self.nodes.len();
        for (_, position) in open.drain(kept.min(open.len())..) {
            if let Some(node) = self.nodes.get_mut(position) {
                node.end = end;
            }
        }
    }

    /// Takes the results `reports`. One for a test that is not there is left out.
    pub(crate) fn report(&mut self, reports: Vec<TestReport>) {
        for report in reports {
            let TestReport { project_path, target_framework, test_identifier, state, duration_microseconds, is_outdated, .. } = report;
            let texts = Arc::new(ResultTexts::new(report.message.as_deref(), report.stack_trace.as_deref(), report.standard_output.as_deref()));
            let place = self.places.get(&(project_path, target_framework, test_identifier)).copied();
            let Some(entry) = place.and_then(|found| self.entries.get_mut(found)) else { continue };
            entry.result = (state != TestState::NotRun).then_some(ShownResult { state, duration_microseconds, texts, is_outdated });
        }
    }

    /// Makes the tests of the rows `rows` not run, a group's with all tests in it; without `rows`, all tests (TESTEXP-030, TESTEXP-071).
    pub(crate) fn clear_results(&mut self, rows: Option<&[u64]>) {
        let Some(rows) = rows else {
            for entry in &mut self.entries {
                entry.result = None;
            }
            return;
        };
        for (start, end) in self.spans_of(rows) {
            let cleared: Vec<usize> = self.nodes.get(start..end).into_iter().flatten().filter_map(|node| node.entry).collect();
            for place in cleared {
                if let Some(entry) = self.entries.get_mut(place) {
                    entry.result = None;
                }
            }
        }
    }

    /// Unfolds or folds the groups among the rows `rows`, each alone or, when `is_deep`, with all groups in it (TESTEXP-026).
    pub(crate) fn set_expanded(&mut self, rows: &[u64], is_expanded: bool, is_deep: bool) {
        for (start, end) in self.spans_of(rows) {
            let last = if is_deep { end } else { start.saturating_add(1) };
            let groups: Vec<u64> = self.nodes.get(start..last).into_iter().flatten().filter(|node| node.entry.is_none()).map(|node| node.key).collect();
            for key in groups {
                if is_expanded {
                    self.folded.remove(&key);
                } else {
                    self.folded.insert(key);
                }
            }
        }
    }

    /// Unfolds all groups.
    pub(crate) fn expand_all(&mut self) {
        self.folded.clear();
    }

    /// Folds all groups.
    pub(crate) fn collapse_all(&mut self) {
        self.folded.extend(self.nodes.iter().filter(|node| node.entry.is_none()).map(|node| node.key));
    }

    /// Returns where each of the rows `rows` and what is below it stands in the tree: its position and the one after the last row below it.
    fn spans_of(&self, rows: &[u64]) -> Vec<(usize, usize)> {
        let named: HashSet<u64> = rows.iter().copied().collect();
        let spans = self.nodes.iter().enumerate().filter(|(_, node)| named.contains(&node.key));
        spans.map(|(position, node)| (position, node.end.max(position.saturating_add(1)))).collect()
    }

    /// Returns the rows as the list shows them now: those of the tree without what is in folded groups.
    pub(crate) fn snapshot(&mut self) -> TestRows {
        self.sequence = self.sequence.saturating_add(1);
        let mut totals = vec![Totals::default(); self.nodes.len()];
        for (position, node) in self.nodes.iter().enumerate().rev() {
            let own = match node.entry.and_then(|place| self.entries.get(place)) {
                Some(entry) => Totals::of(entry),
                None => totals.get(position).copied().unwrap_or_default(),
            };
            if let Some(kept) = totals.get_mut(position) {
                *kept = own;
            }
            if let Some(above) = node.parent.and_then(|parent| totals.get_mut(parent)) {
                above.add(own);
            }
        }
        let mut all = Totals::default();
        let mut rows = Vec::new();
        let mut position = 0;
        while let Some(node) = self.nodes.get(position) {
            let own = totals.get(position).copied().unwrap_or_default();
            if node.parent.is_none() {
                all.add(own);
            }
            let row = self.row_of(node, own);
            let is_folded = row.expansion == RowExpansion::Collapsed;
            rows.push(row);
            position = if is_folded { node.end.max(position.saturating_add(1)) } else { position.saturating_add(1) };
        }
        TestRows::new(self.sequence, rows, all.counts)
    }

    /// Returns the row of the list for the row `node` of the tree, which knows `totals` of its tests.
    fn row_of(&self, node: &TreeNode, totals: Totals) -> TestRow {
        let entry = node.entry.and_then(|place| self.entries.get(place));
        let test_count = totals.counts.iter().sum();
        let (name, expansion) = match (entry, self.folded.contains(&node.key)) {
            (Some(_), _) => (node.name.clone(), RowExpansion::None),
            (None, false) => (format!("{} ({test_count})", node.name), RowExpansion::Expanded),
            (None, true) => (format!("{} ({test_count})", node.name), RowExpansion::Collapsed),
        };
        TestRow {
            key: node.key,
            kind: node.kind,
            level: node.level,
            name,
            expansion,
            test_count,
            counts: totals.counts,
            state: totals.state(),
            is_outdated: totals.result_count > 0 && totals.outdated_count == totals.result_count,
            duration_microseconds: (totals.result_count > 0).then_some(totals.duration_microseconds),
            texts: entry.and_then(|found| found.result.as_ref()).map(|result| Arc::clone(&result.texts)),
            test: entry.map(|found| Arc::clone(&found.item)),
        }
    }
}

/// Returns what names `test` among all tests.
fn test_name(test: &TestItem) -> TestName {
    (test.project_path.clone(), test.target_framework.clone(), test.identifier.clone())
}

/// Returns what names the method of `test` among all methods, if the test is one.
fn method_name(test: &TestItem) -> Option<MethodName> {
    let method = test.method_name.clone()?;
    Some((test.project_path.clone(), test.target_framework.clone(), test.namespace_name.clone(), test.class_name.clone(), method))
}

/// Returns the projects of `tests` that were built for more than one framework.
fn projects_with_several_frameworks(tests: &[TestItem]) -> HashSet<PathBuf> {
    let mut first_frameworks: HashMap<&PathBuf, &String> = HashMap::new();
    let mut several = HashSet::new();
    for test in tests {
        let first = first_frameworks.entry(&test.project_path).or_insert(&test.target_framework);
        if *first != &test.target_framework {
            several.insert(test.project_path.clone());
        }
    }
    several
}

/// Returns the groups that `test` is in, from the project inwards. A project among `several_frameworks` is one group for each framework, named with it, and
/// a method that `case_counts` knows several tests of is a group too.
fn groups_of(test: &TestItem, several_frameworks: &HashSet<PathBuf>, case_counts: &HashMap<MethodName, usize>) -> Vec<GroupStep> {
    let whole_path = || test.project_path.to_string_lossy().into_owned();
    let project = test.project_path.file_stem().map_or_else(whole_path, |stem| stem.to_string_lossy().into_owned());
    let name = if several_frameworks.contains(&test.project_path) { format!("{project} ({})", test.target_framework) } else { project };
    let identity = format!("{}\n{}", test.project_path.display(), test.target_framework);
    let mut groups = vec![GroupStep { kind: RowKind::Project, name, identity }];
    let named = |kind: RowKind, text: &String| GroupStep { kind, name: text.clone(), identity: text.clone() };
    groups.extend(test.namespace_name.as_ref().map(|namespace| named(RowKind::Namespace, namespace)));
    groups.extend(test.class_name.as_ref().map(|class| named(RowKind::Class, class)));
    let has_several_cases = method_name(test).and_then(|method| case_counts.get(&method)).is_some_and(|count| *count > 1);
    groups.extend(test.method_name.as_ref().filter(|_| has_several_cases).map(|method| named(RowKind::Method, method)));
    groups
}

/// Returns what `test`, which is in `groups`, is sorted by.
fn sort_key(groups: &[GroupStep], test: &TestItem) -> SortKey {
    let mut key: SortKey = groups.iter().map(|group| (group.name.to_lowercase(), group.name.clone(), group.kind, group.identity.clone())).collect();
    key.push((test.name.to_lowercase(), test.name.clone(), RowKind::Test, test.identifier.clone()));
    key
}

#[cfg(test)]
#[path = "../tests/unit/test_model.rs"]
mod tests;
