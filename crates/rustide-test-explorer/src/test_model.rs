//! The [`TestModel`] type.

use std::{
    collections::{HashMap, HashSet},
    iter, mem,
    path::{Path, PathBuf},
    sync::Arc,
};

use rustide_host_protocol::{DiscoveredTest, TestOutcome, TestResult};
use rustide_platform::{PathSet, is_same_path};
use rustide_user_interface::RowExpansion;

use crate::{
    TestItem, TestReport, TestState,
    folded_groups::{FoldedGroups, GroupPath, project_identity, row_key},
    left_out_tests::LeftOutTests,
    method_tests::{MethodPlaces, MethodTest, MethodTests},
    result_text::ResultTexts,
    run_selection::{RunScope, RunSelection, TestName},
    run_tally::RunTally,
    test_place::TestPlace,
    test_progress::TestProgress,
    test_rows::{RowKind, TestRow, TestRows},
};

/// What the result of a test says whose test process ended before the test had finished, when the host gives no words of its own (TESTEXP-125).
const PROCESS_ENDED: &str = "The test process ended before this test had finished.";

/// What the result of a test says that was to run and got no result, although the host called the run complete (TESTEXP-036).
const NO_RESULT: &str = "No result came for this test, although the run was said to be complete.";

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
    /// Whether the result is older than the last build of the project, or than the run that covers the test.
    is_outdated: bool,
}

/// A test with its result.
#[derive(Debug)]
struct TestEntry {
    /// The test.
    item: Arc<TestItem>,
    /// Its result, if it has one.
    result: Option<ShownResult>,
    /// How far it is in the run that goes on, while it is part of that run and has no result of it.
    progress: Option<TestProgress>,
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
    /// What tells a group from others of its kind in the same group, and nothing for a test.
    identity: String,
}

/// How the class of a test stands to a type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TypeRelation {
    /// The class is the type.
    Same,
    /// The class is inside the type, however deep.
    Inside,
    /// The class is another one.
    Other,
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
    /// How many tests wait for their turn in the run that goes on.
    waiting_count: usize,
    /// How many tests run.
    running_count: usize,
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
        totals.waiting_count = usize::from(entry.progress == Some(TestProgress::Waiting));
        totals.running_count = usize::from(entry.progress == Some(TestProgress::Running));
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
        self.waiting_count = self.waiting_count.saturating_add(inner.waiting_count);
        self.running_count = self.running_count.saturating_add(inner.running_count);
    }

    /// Returns the state the row shows: of its tests' states the first that occurs in the order of [`TestState::ALL`] (TESTEXP-024).
    fn state(&self) -> TestState {
        let occurring = TestState::ALL.into_iter().zip(self.counts).find(|(_, count)| *count > 0);
        occurring.map_or(TestState::NotRun, |(state, _)| state)
    }

    /// Returns how far the row is in the run that goes on: it runs while one of its tests does, and waits while one of them waits (TESTEXP-033).
    const fn progress(&self) -> Option<TestProgress> {
        if self.running_count > 0 {
            Some(TestProgress::Running)
        } else if self.waiting_count > 0 {
            Some(TestProgress::Waiting)
        } else {
            None
        }
    }
}

/// The tests of the solution with their results, as a tree by project, namespace and class (TESTEXP-020), which of its groups are folded, and how far the
/// run is that it was last told of. A group is unfolded until it is folded, so that tests that are found are shown.
///
/// It is changed and read off the user interface thread only: what the window shows are the rows of [`Self::snapshot`].
#[derive(Debug, Default)]
pub(crate) struct TestModel {
    /// The tests: in the order of the tree, and after them those that came since the rows of the tree were made.
    entries: Vec<TestEntry>,
    /// The position of each test in `entries`.
    places: HashMap<TestName, usize>,
    /// The rows of the whole tree, each group before what is in it.
    nodes: Vec<TreeNode>,
    /// Where the tests of each method are in `entries`, as they were when the rows of the tree were made.
    methods: MethodPlaces,
    /// Whether tests came or went since the rows of the tree were made.
    is_tree_outdated: bool,
    /// The groups that are folded.
    folded: FoldedGroups,
    /// The identifiers of the tests that were named for each project and framework since tests began to be found (TESTEXP-123).
    found: HashMap<(PathBuf, String), HashSet<String>>,
    /// The serial of the work that these tests were named for.
    finding_serial: u64,
    /// The tests that the run which goes on covers, by the identifier with which the run reports on them.
    run_tests: HashMap<String, TestName>,
    /// How far the run is that the model was last told of.
    tally: RunTally,
    /// What that run left out, once its host called it complete.
    left_out: LeftOutTests,
    /// How many snapshots were taken.
    sequence: u64,
}

impl TestModel {
    /// Takes `tests` as all tests of the solution. A test that was there before keeps its result, and groups stay as they were folded. Of a test that occurs
    /// twice the later naming counts.
    pub(crate) fn replace_tests(&mut self, tests: Vec<TestItem>) {
        let named: HashSet<TestName> = tests.iter().map(test_name).collect();
        self.add_tests(tests);
        self.keep_tests(|test| named.contains(&test_name(test)));
    }

    /// Takes each of `tests` as found: it is one more test, or takes the place of the test with the same project, framework and identifier, which keeps its
    /// result (TESTEXP-130).
    fn add_tests(&mut self, tests: Vec<TestItem>) {
        for test in tests {
            let name = test_name(&test);
            let place = self.places.get(&name).copied();
            if let Some(entry) = place.and_then(|found| self.entries.get_mut(found)) {
                entry.item = Arc::new(test);
            } else {
                self.places.insert(name, self.entries.len());
                self.entries.push(TestEntry { item: Arc::new(test), result: None, progress: None });
            }
            self.is_tree_outdated = true;
        }
    }

    /// Forgets the tests that `is_kept` does not keep.
    fn keep_tests(&mut self, is_kept: impl Fn(&TestItem) -> bool) {
        let count = self.entries.len();
        self.entries.retain(|entry| is_kept(&entry.item));
        if self.entries.len() != count {
            self.places = self.entries.iter().enumerate().map(|(place, entry)| (test_name(&entry.item), place)).collect();
            self.is_tree_outdated = true;
        }
    }

    /// Forgets the tests of `projects`, which the user has unloaded (SECTX-058).
    pub(crate) fn forget_projects(&mut self, projects: &HashSet<PathBuf>) {
        self.found.retain(|(project_path, _), _| !projects.contains(project_path));
        self.keep_tests(|test| !projects.contains(&test.project_path));
    }

    /// Forgets which tests were named, because the host of the work `serial` begins to find tests.
    pub(crate) fn begin_finding_for(&mut self, serial: u64) {
        self.begin_finding();
        self.finding_serial = serial;
    }

    /// Forgets which tests were named, because a host begins to find tests.
    pub(crate) fn begin_finding(&mut self) {
        self.found.clear();
    }

    /// Takes the tests that a host named for the project at `project_path` built for `target_framework`. When that `is_last` for this project and framework,
    /// those of its tests that were not named since the host began are gone (TESTEXP-123).
    pub(crate) fn add_found(&mut self, project_path: &str, target_framework: &str, tests: Vec<DiscoveredTest>, is_last: bool) {
        let pair = (PathBuf::from(project_path), target_framework.to_owned());
        let items: Vec<TestItem> = tests.into_iter().map(|test| found_item(&pair, test)).collect();
        self.found.entry(pair.clone()).or_default().extend(items.iter().map(|item| item.identifier.clone()));
        self.add_tests(items);
        if is_last {
            let found = mem::take(&mut self.found);
            let named = found.get(&pair);
            self.keep_tests(|test| {
                test.project_path != pair.0 || test.target_framework != pair.1 || named.is_some_and(|identifiers| identifiers.contains(&test.identifier))
            });
            self.found = found;
        }
    }

    /// Ends finding all tests of the solution: the tests of a project and framework for which none was named are gone, unless the project is among
    /// `not_built_project_paths`, whose tests could not be looked for (TESTEXP-127).
    pub(crate) fn end_finding(&mut self, not_built_project_paths: &[String]) {
        let found = mem::take(&mut self.found);
        let not_built: HashSet<PathBuf> = not_built_project_paths.iter().map(PathBuf::from).collect();
        self.keep_tests(|test| not_built.contains(&test.project_path) || found.contains_key(&(test.project_path.clone(), test.target_framework.clone())));
    }

    /// Makes the rows of the whole tree again, when tests came or went since they were made.
    fn refresh_tree(&mut self) {
        if !mem::take(&mut self.is_tree_outdated) {
            return;
        }
        let entries = mem::take(&mut self.entries);
        let several_frameworks = projects_with_several_frameworks(&entries);
        let mut case_counts: HashMap<MethodName, usize> = HashMap::new();
        for entry in &entries {
            if let Some(method) = method_name(&entry.item) {
                let count = case_counts.entry(method).or_default();
                *count = count.saturating_add(1);
            }
        }
        let mut placed: Vec<(Vec<GroupStep>, TestEntry)> =
            entries.into_iter().map(|entry| (groups_of(&entry.item, &several_frameworks, &case_counts), entry)).collect();
        placed.sort_by_cached_key(|(groups, entry)| sort_key(groups, &entry.item));
        self.build_tree(placed);
        self.methods = MethodPlaces::new(self.entries.iter().map(|entry| (entry.item.as_ref(), type_name_of(&entry.item))));
    }

    /// Returns the tests of each method with their results as they are now. The rows of the tree are up to date.
    fn method_tests(&self) -> MethodTests {
        // The tests stand in the tree in their own order.
        let tests = self.nodes.iter().filter_map(|node| {
            let entry = self.entries.get(node.entry?)?;
            let result = entry.result.as_ref();
            Some(MethodTest {
                item: Arc::clone(&entry.item),
                key: node.key,
                state: result.map_or(TestState::NotRun, |known| known.state),
                duration_microseconds: result.map(|known| known.duration_microseconds),
                texts: result.map(|known| Arc::clone(&known.texts)),
            })
        });
        MethodTests::new(self.methods.clone(), tests.collect())
    }

    /// Unfolds the groups that the row `key` is in, so that the list shows it (TESTEXP-083).
    pub(crate) fn unfold_around(&mut self, key: u64) {
        self.refresh_tree();
        let mut above = self.nodes.iter().find(|node| node.key == key).and_then(|node| node.parent);
        let mut groups = Vec::new();
        while let Some(group) = above.and_then(|position| self.nodes.get(position)) {
            groups.push(group.key);
            above = group.parent;
        }
        self.folded.unfold(&groups);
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
        let key = row_key(above.map(|node| node.key), kind, identity);
        let kept_identity = if entry.is_none() { identity.to_owned() } else { String::new() };
        let level = above.map_or(0, |node| node.level.saturating_add(1));
        let position = self.nodes.len();
        self.nodes.push(TreeNode { key, kind, name, level, parent, end: position.saturating_add(1), entry, identity: kept_identity });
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

    /// Returns the tests that `scope` names, as they are now.
    pub(crate) fn select(&mut self, scope: &RunScope) -> RunSelection {
        let places: Vec<usize> = match scope {
            RunScope::All => return RunSelection::All,
            RunScope::Same(selection) => return selection.clone(),
            RunScope::State(state) => {
                let is_in_state = |entry: &TestEntry| entry.result.as_ref().map_or(TestState::NotRun, |result| result.state) == *state;
                self.entries.iter().enumerate().filter(|(_, entry)| is_in_state(entry)).map(|(place, _)| place).collect()
            }
            RunScope::Names(names) => {
                let wanted: HashSet<&str> = names.iter().map(String::as_str).collect();
                let is_wanted = |entry: &TestEntry| wanted.contains(entry.item.fully_qualified_name.as_str());
                self.entries.iter().enumerate().filter(|(_, entry)| is_wanted(entry)).map(|(place, _)| place).collect()
            }
            RunScope::Project(path) => {
                let is_of_the_project = |entry: &TestEntry| is_same_path(&entry.item.project_path, path);
                self.entries.iter().enumerate().filter(|(_, entry)| is_of_the_project(entry)).map(|(place, _)| place).collect()
            }
            RunScope::Rows(rows) => {
                let mut chosen: Vec<usize> = Vec::new();
                for (start, end) in self.spans_of(rows) {
                    chosen.extend(self.nodes.get(start..end).into_iter().flatten().filter_map(|node| node.entry));
                }
                chosen.sort_unstable();
                chosen.dedup();
                chosen
            }
            RunScope::Place(place) => self.entries_at(place),
        };
        RunSelection::Tests(places.into_iter().filter_map(|place| self.entries.get(place)).map(|entry| test_name(&entry.item)).collect())
    }

    /// Returns where the tests at `place` are among the tests: those of the method around it, every case of it; or else, when no test is one of that
    /// method, those of the type around it and of the types inside that one; or else those whose source is in the file (TESTEXP-031).
    fn entries_at(&self, place: &TestPlace) -> Vec<usize> {
        let (mut of_the_method, mut of_the_type) = (Vec::new(), Vec::new());
        for (position, entry) in self.entries.iter().enumerate() {
            let relation = place.type_name.as_deref().map_or(TypeRelation::Other, |type_name| type_relation(&entry.item, type_name));
            if relation == TypeRelation::Other {
                continue;
            }
            of_the_type.push(position);
            if relation == TypeRelation::Same && place.method_name.is_some() && entry.item.method_name == place.method_name {
                of_the_method.push(position);
            }
        }
        if !of_the_method.is_empty() {
            return of_the_method;
        }
        if !of_the_type.is_empty() {
            return of_the_type;
        }
        let is_in_the_file = |entry: &TestEntry| entry.item.source.as_ref().is_some_and(|(file, _)| is_same_path(file, &place.file));
        self.entries.iter().enumerate().filter(|(_, entry)| is_in_the_file(entry)).map(|(position, _)| position).collect()
    }

    /// Begins to run the tests of `selection` in the run `number`: each of them waits for its turn, and its result so far is outdated until the run brings
    /// a new one (TESTEXP-033, TESTEXP-034).
    pub(crate) fn begin_run(&mut self, number: u64, selection: &RunSelection) {
        self.run_tests.clear();
        let places: Vec<usize> = match selection {
            RunSelection::All => (0..self.entries.len()).collect(),
            RunSelection::Tests(names) => names.iter().filter_map(|name| self.places.get(name).copied()).collect(),
        };
        for place in places {
            let Some(entry) = self.entries.get_mut(place) else { continue };
            entry.progress = Some(TestProgress::Waiting);
            if let Some(result) = &mut entry.result {
                result.is_outdated = true;
            }
            self.run_tests.insert(entry.item.identifier.clone(), test_name(&entry.item));
        }
        self.tally = RunTally { number, test_count: self.run_tests.len(), ..RunTally::default() };
        self.left_out = LeftOutTests::default();
    }

    /// Makes the results outdated that the tests of the projects at `rebuilt_project_paths` have now, because a build has built these projects again
    /// (TESTEXP-025). A path may be spelled in another way than the tests spell it. The tests are gone through once, and each project is looked up once.
    pub(crate) fn outdate_results(&mut self, rebuilt_project_paths: &[PathBuf]) {
        if rebuilt_project_paths.is_empty() {
            return;
        }
        let rebuilt: PathSet = rebuilt_project_paths.iter().cloned().collect();
        let mut is_rebuilt: HashMap<&Path, bool> = HashMap::new();
        for TestEntry { item, result, .. } in &mut self.entries {
            let Some(shown) = result else { continue };
            let project_path = item.project_path.as_path();
            if *is_rebuilt.entry(project_path).or_insert_with(|| rebuilt.contains(project_path)) {
                shown.is_outdated = true;
            }
        }
    }

    /// Returns the test that the run knows as `identifier`, while it is part of the run and has no result of it.
    fn waiting_entry(&mut self, identifier: &str) -> Option<&mut TestEntry> {
        let place = *self.places.get(self.run_tests.get(identifier)?)?;
        self.entries.get_mut(place).filter(|entry| entry.progress.is_some())
    }

    /// Takes note that the tests which the run knows as `identifiers` began to run. One that is not part of the run is left out (TESTEXP-130).
    pub(crate) fn start_tests(&mut self, identifiers: &[String]) {
        for identifier in identifiers {
            if let Some(entry) = self.waiting_entry(identifier) {
                entry.progress = Some(TestProgress::Running);
            }
        }
    }

    /// Takes the results of the run. One for a test that is not part of the run, or that has a result of it already, is left out (TESTEXP-130).
    pub(crate) fn finish_tests(&mut self, results: Vec<TestResult>) {
        for result in results {
            // A text that the host cut is longer than what is kept here, so it counts as cut whatever the host says about it (TESTEXP-125).
            let TestResult { test_identifier, outcome, duration_microseconds, message, stack_trace, standard_output, .. } = result;
            let Some(entry) = self.waiting_entry(&test_identifier) else { continue };
            let (state, shown_message) = match outcome {
                TestOutcome::Passed => (TestState::Passed, message),
                TestOutcome::Failed => (TestState::Failed, message),
                TestOutcome::Skipped => (TestState::Skipped, message),
                TestOutcome::ProcessEnded => (TestState::Failed, Some(message.unwrap_or_else(|| PROCESS_ENDED.to_owned()))),
            };
            let texts = Arc::new(ResultTexts::new(shown_message.as_deref(), stack_trace.as_deref(), standard_output.as_deref()));
            entry.result = Some(ShownResult { state, duration_microseconds, texts, is_outdated: false });
            entry.progress = None;
            let count = match state {
                TestState::Passed => &mut self.tally.passed_count,
                TestState::Skipped => &mut self.tally.skipped_count,
                TestState::Failed | TestState::NotRun => &mut self.tally.failed_count,
            };
            *count = count.saturating_add(1);
        }
    }

    /// Ends the run `number`. The tests that have no result of it keep the one they had, as outdated (TESTEXP-034); when the run `is_broken_off`, they
    /// have failed instead, with a message that says that the test process ended (TESTEXP-036).
    pub(crate) fn end_run(&mut self, number: u64, is_broken_off: bool) {
        self.close_run(number, is_broken_off.then_some(PROCESS_ENDED));
    }

    /// Ends the run `number`, which its host calls complete. It says that it did not find `missing_test_count` chosen tests again; when it
    /// left out more tests than that without naming them, those count too. The projects at
    /// `not_built_project_paths` are not built: the tests of these keep the result they had, as outdated (TESTEXP-128). Every other test that has no result
    /// of the run has failed, with a message that says that none came (TESTEXP-036).
    pub(crate) fn complete_run(&mut self, number: u64, missing_test_count: usize, not_built_project_paths: &[String]) {
        let not_built: HashSet<&Path> = not_built_project_paths.iter().map(Path::new).collect();
        let mut with_known_tests: HashSet<&Path> = HashSet::new();
        let (mut not_built_count, mut unnamed_count) = (0_usize, 0_usize);
        for TestEntry { item, progress, .. } in &mut self.entries {
            if progress.is_none() {
                continue;
            }
            if let Some(path) = not_built.get(item.project_path.as_path()) {
                with_known_tests.insert(path);
                not_built_count = not_built_count.saturating_add(1);
                *progress = None;
            } else if missing_test_count > 0 {
                let named = self.found.get(&(item.project_path.clone(), item.target_framework.clone()));
                if named.is_none_or(|identifiers| !identifiers.contains(&item.identifier)) {
                    *progress = None;
                    unnamed_count = unnamed_count.saturating_add(1);
                }
            }
        }
        let failed_before = if self.tally.number == number { self.tally.failed_count } else { 0 };
        self.close_run(number, Some(NO_RESULT));
        self.left_out = LeftOutTests {
            no_result_count: self.tally.failed_count.saturating_sub(failed_before),
            missing_count: missing_test_count.saturating_sub(not_built_count).max(unnamed_count),
            not_built_count,
            not_built_projects: not_built.len().saturating_sub(with_known_tests.len()),
        };
    }

    /// Ends the run `number`. The tests that have no result of it have failed with `message`, or keep the result they had, as outdated.
    fn close_run(&mut self, number: u64, message: Option<&str>) {
        if self.tally.number != number {
            // The run ended before it began to run tests.
            self.tally = RunTally { number, ..RunTally::default() };
        }
        self.left_out = LeftOutTests::default();
        for entry in &mut self.entries {
            if let (Some(_), Some(reason)) = (entry.progress.take(), message) {
                let texts = Arc::new(ResultTexts::new(Some(reason), None, None));
                entry.result = Some(ShownResult { state: TestState::Failed, duration_microseconds: 0, texts, is_outdated: false });
                self.tally.failed_count = self.tally.failed_count.saturating_add(1);
            }
        }
        self.run_tests.clear();
        self.tally.is_ended = true;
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
            let groups = self.nodes.get(start..last).into_iter().flatten().filter(|node| node.entry.is_none());
            if is_expanded {
                let keys: Vec<u64> = groups.map(|node| node.key).collect();
                self.folded.unfold(&keys);
            } else {
                let paths: Vec<GroupPath> = groups.map(|node| self.path_of(node)).collect();
                self.folded.fold(paths);
            }
        }
    }

    /// Returns what names the group `node` for good.
    fn path_of(&self, node: &TreeNode) -> GroupPath {
        let above = iter::successors(Some(node), |inner| self.nodes.get(inner.parent?));
        let mut path: GroupPath = above.map(|group| (group.kind, group.identity.clone())).collect();
        path.reverse();
        path
    }

    /// Folds the groups `folded` and unfolds all others. One that has no tests yet is folded when it has some (SOLSTATE-043).
    pub(crate) fn put_back(&mut self, folded: FoldedGroups) {
        self.folded = folded;
    }

    /// Unfolds all groups.
    pub(crate) fn expand_all(&mut self) {
        self.folded = FoldedGroups::default();
    }

    /// Folds all groups.
    pub(crate) fn collapse_all(&mut self) {
        self.refresh_tree();
        let paths: Vec<GroupPath> = self.nodes.iter().filter(|node| node.entry.is_none()).map(|node| self.path_of(node)).collect();
        self.folded.fold(paths);
    }

    /// Returns where each of the rows `rows` and what is below it stands in the tree: its position and the one after the last row below it.
    fn spans_of(&mut self, rows: &[u64]) -> Vec<(usize, usize)> {
        self.refresh_tree();
        let named: HashSet<u64> = rows.iter().copied().collect();
        let spans = self.nodes.iter().enumerate().filter(|(_, node)| named.contains(&node.key));
        spans.map(|(position, node)| (position, node.end.max(position.saturating_add(1)))).collect()
    }

    /// Returns the rows as the list shows them now: those of the tree without what is in folded groups.
    pub(crate) fn snapshot(&mut self) -> TestRows {
        self.refresh_tree();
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
        let found_count = self.found.values().map(HashSet::len).sum();
        let shown = TestRows::new(self.sequence, rows, all.counts, self.tally).with_folded(self.folded.clone());
        shown.with_left_out(self.left_out).with_found(self.finding_serial, found_count).with_methods(self.method_tests())
    }

    /// Returns the row of the list for the row `node` of the tree, which knows `totals` of its tests.
    fn row_of(&self, node: &TreeNode, totals: Totals) -> TestRow {
        let entry = node.entry.and_then(|place| self.entries.get(place));
        let test_count = totals.counts.iter().sum();
        let (name, expansion) = match (entry, self.folded.has(node.key)) {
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
            progress: totals.progress(),
            is_outdated: totals.result_count > 0 && totals.outdated_count == totals.result_count,
            duration_microseconds: (totals.result_count > 0).then_some(totals.duration_microseconds),
            texts: entry.and_then(|found| found.result.as_ref()).map(|result| Arc::clone(&result.texts)),
            test: entry.map(|found| Arc::clone(&found.item)),
        }
    }
}

/// Returns what names `test` among all tests.
pub(crate) fn test_name(test: &TestItem) -> TestName {
    (test.project_path.clone(), test.target_framework.clone(), test.identifier.clone())
}

/// Returns how the class of `test` stands to the type with the full name `type_name`, which is written with dots and without type parameters. A test
/// framework writes a class inside a class after a plus sign, and a class with type parameters with a backtick and their number: `Box`1+Lid`2` in the
/// namespace `Shop` is the type `Shop.Box.Lid`. Nothing is copied to compare the two, since every test is asked.
fn type_relation(test: &TestItem, type_name: &str) -> TypeRelation {
    let Some(mut written) = written_type(test) else { return TypeRelation::Other };
    let mut wanted = type_name.chars();
    loop {
        match (wanted.next(), written.next()) {
            (None, None) => return TypeRelation::Same,
            (None, Some('.')) => return TypeRelation::Inside,
            (Some(asked), Some(found)) if asked == found => {}
            (None | Some(_), _) => return TypeRelation::Other,
        }
    }
}

/// Returns the characters of the full name of the class of `test`, written as [`type_relation`] says, or `None` for a test in no class.
fn written_type(test: &TestItem) -> Option<impl Iterator<Item = char>> {
    let class_name = test.class_name.as_deref()?;
    let namespace = test.namespace_name.as_deref().filter(|name| !name.is_empty());
    let mut is_in_number = false;
    let class = class_name.chars().filter_map(move |character| {
        let is_skipped = character == '`' || (is_in_number && character.is_ascii_digit());
        is_in_number = is_skipped;
        (!is_skipped).then_some(if character == '+' { '.' } else { character })
    });
    Some(namespace.into_iter().flat_map(|name| name.chars().chain(iter::once('.'))).chain(class))
}

/// Returns the full name of the class of `test` with dots and without type parameters, or `None` for a test in no class.
fn type_name_of(test: &TestItem) -> Option<String> {
    written_type(test).map(Iterator::collect)
}

/// Returns the test that a host named as `test` for the project and framework `pair`.
fn found_item(pair: &(PathBuf, String), test: DiscoveredTest) -> TestItem {
    let DiscoveredTest { identifier, fully_qualified_name, name, namespace_name, class_name, method_name, source_path, source_line, traits } = test;
    TestItem {
        project_path: pair.0.clone(),
        target_framework: pair.1.clone(),
        identifier,
        fully_qualified_name,
        name,
        namespace_name,
        class_name,
        method_name,
        source: source_path.map(PathBuf::from).zip(source_line),
        traits: traits.into_iter().map(|found| (found.name, found.value)).collect(),
    }
}

/// Returns what names the method of `test` among all methods, if the test is one.
fn method_name(test: &TestItem) -> Option<MethodName> {
    let method = test.method_name.clone()?;
    Some((test.project_path.clone(), test.target_framework.clone(), test.namespace_name.clone(), test.class_name.clone(), method))
}

/// Returns the projects of the tests `entries` that were built for more than one framework.
fn projects_with_several_frameworks(entries: &[TestEntry]) -> HashSet<PathBuf> {
    let mut first_frameworks: HashMap<&PathBuf, &String> = HashMap::new();
    let mut several = HashSet::new();
    for test in entries.iter().map(|entry| &entry.item) {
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
    let identity = project_identity(&test.project_path, &test.target_framework);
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
