//! The [`TestRows`] type: the rows of the Test Explorer's list as they are shown.

use std::{collections::HashMap, sync::Arc};

use rustide_user_interface::{ListRows, RowExpansion};

use crate::{
    TestItem, TestState, folded_groups::FoldedGroups, left_out_tests::LeftOutTests, method_tests::MethodTests, result_text::ResultTexts, run_tally::RunTally,
    test_progress::TestProgress,
};

/// What a row of the list stands for (TESTEXP-020).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) enum RowKind {
    /// A test project, or one framework of a project that is built for several.
    Project,
    /// A namespace.
    Namespace,
    /// A class.
    Class,
    /// A method with several cases.
    Method,
    /// A test.
    Test,
}

impl RowKind {
    /// Returns the name of the kind in the states that agents read.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Project => "project",
            Self::Namespace => "namespace",
            Self::Class => "class",
            Self::Method => "method",
            Self::Test => "test",
        }
    }
}

/// One row of the list: a group or a test, with all that the list, the details and the states show of it.
#[derive(Debug, Clone)]
pub(crate) struct TestRow {
    /// What names the row among all. It stays the same while the tests are found again and while they run.
    pub(crate) key: u64,
    /// What the row stands for.
    pub(crate) kind: RowKind,
    /// How many groups the row is in.
    pub(crate) level: usize,
    /// The name as the list writes it: a group's with its number of tests.
    pub(crate) name: String,
    /// Whether the row can be folded, and whether it is.
    pub(crate) expansion: RowExpansion,
    /// How many tests the row stands for: one for a test.
    pub(crate) test_count: usize,
    /// How many of these tests are in each state, in the order of [`TestState::ALL`].
    pub(crate) counts: [usize; 4],
    /// The state of the test, or the one a group takes from its tests (TESTEXP-024).
    pub(crate) state: TestState,
    /// How far the test is in the run that goes on, or the one a group takes from its tests; `None` for a row that the run does not wait for.
    pub(crate) progress: Option<TestProgress>,
    /// Whether every result the row stands for is outdated.
    pub(crate) is_outdated: bool,
    /// How long the test took, or all tests of a group that have a result together; `None` while none has one.
    pub(crate) duration_microseconds: Option<u64>,
    /// The texts of the test's result, which the details show (TESTEXP-051). A group has none.
    pub(crate) texts: Option<Arc<ResultTexts>>,
    /// The test, for a row that is one.
    pub(crate) test: Option<Arc<TestItem>>,
}

impl TestRow {
    /// Returns the first line of the message of a failed or skipped test (TESTEXP-023).
    pub(crate) fn message(&self) -> Option<&str> {
        Some(self.texts.as_ref()?.message.as_ref()?.first_line())
    }

    /// Returns whether the message was longer than what is kept of it (TESTEXP-130).
    pub(crate) fn is_message_cut(&self) -> bool {
        self.texts.as_ref().and_then(|texts| texts.message.as_ref()).is_some_and(|message| message.is_cut)
    }
}

/// The rows of the list from top to bottom, without those in folded groups, and the number of tests in each state. A clone shares them, and no answer takes
/// longer the more rows there are.
#[derive(Debug, Clone, Default)]
pub(crate) struct TestRows {
    /// What all clones share.
    shared: Arc<SharedRows>,
    /// What the run left out that these rows show, once its host called it complete.
    left_out: LeftOutTests,
    /// The serial of the work whose host named tests last, and how many different ones it has named.
    found: (u64, usize),
    /// The groups that are folded, those without tests among them too.
    folded: FoldedGroups,
    /// The tests of each method, those in folded groups too.
    methods: MethodTests,
}

/// What the clones of a [`TestRows`] share.
#[derive(Debug, Default)]
struct SharedRows {
    /// Which of the model's changes these rows show: a larger number is a later one.
    sequence: u64,
    /// The rows.
    rows: Vec<TestRow>,
    /// The position of each row, by its key.
    positions: HashMap<u64, usize>,
    /// How many tests are in each state, folded away or not, in the order of [`TestState::ALL`].
    counts: [usize; 4],
    /// How far the run is that these rows show.
    tally: RunTally,
}

impl TestRows {
    /// Creates the rows `rows` of the change number `sequence` of the model, whose tests are in the states `counts` says, and which show the run as far as
    /// `tally` says.
    pub(crate) fn new(sequence: u64, rows: Vec<TestRow>, counts: [usize; 4], tally: RunTally) -> Self {
        let positions = rows.iter().enumerate().map(|(position, row)| (row.key, position)).collect();
        Self { shared: Arc::new(SharedRows { sequence, rows, positions, counts, tally }), ..Self::default() }
    }

    /// Returns the rows as those that the model has while the groups `folded` are folded.
    pub(crate) fn with_folded(self, folded: FoldedGroups) -> Self {
        Self { folded, ..self }
    }

    /// Returns the groups that are folded, those without tests among them too.
    pub(crate) const fn folded(&self) -> &FoldedGroups {
        &self.folded
    }

    /// Returns the rows with `methods`, the tests of each method at the same moment.
    pub(crate) fn with_methods(self, methods: MethodTests) -> Self {
        Self { methods, ..self }
    }

    /// Returns the tests of each method, those in folded groups too.
    pub(crate) const fn methods(&self) -> &MethodTests {
        &self.methods
    }

    /// Returns the rows as those of a run that left out `left_out`.
    pub(crate) fn with_left_out(self, left_out: LeftOutTests) -> Self {
        Self { left_out, ..self }
    }

    /// Returns the rows as those that the model has while the host of the work `serial` has named `count` different tests.
    pub(crate) fn with_found(self, serial: u64, count: usize) -> Self {
        Self { found: (serial, count), ..self }
    }

    /// Returns how many different tests the host of the work `serial` has named, as far as these rows know: none before they show anything of that work.
    pub(crate) const fn found_count(&self, serial: u64) -> usize {
        if self.found.0 == serial { self.found.1 } else { 0 }
    }

    /// Returns what the run left out that these rows show, once its host called it complete.
    pub(crate) const fn left_out(&self) -> LeftOutTests {
        self.left_out
    }

    /// Returns how far the run is that these rows show.
    pub(crate) fn tally(&self) -> RunTally {
        self.shared.tally
    }

    /// Returns which of the model's changes these rows show.
    pub(crate) fn sequence(&self) -> u64 {
        self.shared.sequence
    }

    /// Returns the rows, top to bottom.
    pub(crate) fn rows(&self) -> &[TestRow] {
        &self.shared.rows
    }

    /// Returns the row `key`, if it is shown.
    pub(crate) fn row(&self, key: u64) -> Option<&TestRow> {
        self.shared.rows.get(*self.shared.positions.get(&key)?)
    }

    /// Returns the row `key` with its position from the top, if it is shown.
    pub(crate) fn position_and_row(&self, key: u64) -> Option<(usize, &TestRow)> {
        let position = *self.shared.positions.get(&key)?;
        Some((position, self.shared.rows.get(position)?))
    }

    /// Returns how many tests are in `state`, also those in folded groups.
    pub(crate) fn count(&self, state: TestState) -> usize {
        self.shared.counts.get(state.place()).copied().unwrap_or(0)
    }

    /// Returns how many tests there are, also those in folded groups.
    pub(crate) fn test_count(&self) -> usize {
        self.shared.counts.iter().sum()
    }
}

impl ListRows for TestRows {
    type Key = u64;

    fn row_count(&self) -> usize {
        self.shared.rows.len()
    }

    fn key_at(&self, position: usize) -> Option<u64> {
        self.shared.rows.get(position).map(|row| row.key)
    }

    fn position(&self, key: u64) -> Option<usize> {
        self.shared.positions.get(&key).copied()
    }
}
