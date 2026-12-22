//! Unit tests for [`TestModel`].

use std::{collections::HashSet, path::PathBuf};

use rustide_testkit::Override;
use rustide_user_interface::RowExpansion;

use crate::{
    TestItem, TestReport, TestState,
    fixtures::{TestItemFixture, TestItemOverrides},
    test_model::TestModel,
    test_rows::{RowKind, TestRows},
};

/// The project of most tests here.
const PROJECT: &str = "/shop/Shop.Tests/Shop.Tests.csproj";

/// Returns a test of `class` in the namespace `Shop.Tests.Orders` of [`PROJECT`], whose method is `method` and which the list names `name`.
fn test_of(fixture: &mut TestItemFixture, class: &str, method: &str, name: &str) -> TestItem {
    fixture.create_with(TestItemOverrides {
        project_path: Override::Fixed(PathBuf::from(PROJECT)),
        target_framework: Override::Fixed("net11.0".to_owned()),
        namespace_name: Override::Fixed(Some("Shop.Tests.Orders".to_owned())),
        class_name: Override::Fixed(Some(class.to_owned())),
        method_name: Override::Fixed(Some(method.to_owned())),
        name: Override::Fixed(name.to_owned()),
        ..TestItemOverrides::default()
    })
}

/// Returns what a run says of `test`: its `state` after `microseconds`, with a message when it failed.
fn report_of(test: &TestItem, state: TestState, microseconds: u64) -> TestReport {
    TestReport {
        project_path: test.project_path.clone(),
        target_framework: test.target_framework.clone(),
        test_identifier: test.identifier.clone(),
        state,
        duration_microseconds: microseconds,
        message: (state == TestState::Failed).then(|| "Expected 3 but was 4.\nat Shop.Tests".to_owned()),
        stack_trace: None,
        standard_output: None,
        is_outdated: false,
    }
}

/// Returns the level and the name of each row of `rows`, top to bottom.
fn shown(rows: &TestRows) -> Vec<(usize, &str)> {
    rows.rows().iter().map(|row| (row.level, row.name.as_str())).collect()
}

/// Returns the key of the row of `rows` whose name is `name`.
fn key_of(rows: &TestRows, name: &str) -> u64 {
    rows.rows().iter().find(|row| row.name == name).map(|row| row.key).expect("a row has this name")
}

/// Returns the two tests of `CartTests` and the two cases of one method of `ScoreTests`.
fn sample_tests(fixture: &mut TestItemFixture) -> Vec<TestItem> {
    vec![
        test_of(fixture, "ScoreTests", "Counts", "Counts(points: 2)"),
        test_of(fixture, "CartTests", "removes_an_item", "removes_an_item"),
        test_of(fixture, "ScoreTests", "Counts", "Counts(points: 1)"),
        test_of(fixture, "CartTests", "Adds_the_price", "Adds_the_price"),
    ]
}

/// Covers TESTEXP-020: tests are grouped by project, namespace and class, a method with several cases is one more group, groups and tests are sorted by name,
/// and a group's name is followed by its number of tests.
#[test]
fn snapshot_when_all_groups_are_unfolded_should_show_projects_namespaces_classes_and_cases_sorted_by_name() {
    // Arrange
    let mut fixture = TestItemFixture::default();
    let mut model = TestModel::default();
    model.replace_tests(sample_tests(&mut fixture));
    model.expand_all();

    // Act
    let rows = model.snapshot();

    // Assert
    assert_eq!(
        shown(&rows),
        [
            (0, "Shop.Tests (4)"),
            (1, "Shop.Tests.Orders (4)"),
            (2, "CartTests (2)"),
            (3, "Adds_the_price"),
            (3, "removes_an_item"),
            (2, "ScoreTests (2)"),
            (3, "Counts (2)"),
            (4, "Counts(points: 1)"),
            (4, "Counts(points: 2)"),
        ]
    );
    let kinds: Vec<RowKind> = rows.rows().iter().map(|row| row.kind).collect();
    assert_eq!(kinds.first(), Some(&RowKind::Project));
    assert_eq!(kinds.get(1..3), Some([RowKind::Namespace, RowKind::Class].as_slice()));
    assert_eq!(kinds.get(6..8), Some([RowKind::Method, RowKind::Test].as_slice()));
    assert_eq!(rows.test_count(), 4);
}

/// Covers TESTEXP-020 and TESTEXP-026: groups start unfolded, and one is folded and unfolded alone or with all groups in it.
#[test]
fn set_expanded_when_a_group_is_folded_or_unfolded_should_hide_or_show_what_is_below_it() {
    // Arrange
    let mut fixture = TestItemFixture::default();
    let mut model = TestModel::default();
    model.replace_tests(sample_tests(&mut fixture));
    let at_first = model.snapshot();
    let project = key_of(&at_first, "Shop.Tests (4)");

    // Act
    model.set_expanded(&[project], false, false);
    let folded = model.snapshot();
    model.set_expanded(&[project], true, false);
    let unfolded_again = model.snapshot();
    model.set_expanded(&[project], false, true);
    model.set_expanded(&[project], true, false);
    let one_level = model.snapshot();
    model.set_expanded(&[project], true, true);
    let all_levels = model.snapshot();
    model.collapse_all();
    let nothing_unfolded = model.snapshot();
    model.expand_all();
    let everything_unfolded = model.snapshot();

    // Assert
    assert_eq!(at_first.rows().len(), 9);
    assert_eq!(at_first.rows().first().map(|row| row.expansion), Some(RowExpansion::Expanded));
    assert_eq!(at_first.rows().last().map(|row| row.expansion), Some(RowExpansion::None));
    assert_eq!(shown(&folded), [(0, "Shop.Tests (4)")]);
    assert_eq!(folded.rows().first().map(|row| row.expansion), Some(RowExpansion::Collapsed));
    // What was unfolded below a folded group is unfolded again when the group is.
    assert_eq!(unfolded_again.rows().len(), 9);
    assert_eq!(shown(&one_level), [(0, "Shop.Tests (4)"), (1, "Shop.Tests.Orders (4)")]);
    assert_eq!(all_levels.rows().len(), 9);
    assert_eq!(shown(&nothing_unfolded), [(0, "Shop.Tests (4)")]);
    assert_eq!(everything_unfolded.rows().len(), 9);
    assert!(at_first.sequence() < folded.sequence() && folded.sequence() < unfolded_again.sequence());
}

/// Covers TESTEXP-022, TESTEXP-023 and TESTEXP-024: a group shows the first state that occurs in the order failed, skipped, passed, not run, and the sum of
/// the durations of its tests; a failed test shows the first line of its message.
#[test]
fn report_when_results_arrive_should_give_each_group_the_first_state_that_occurs_and_the_sum_of_the_durations() {
    // Arrange
    let mut fixture = TestItemFixture::default();
    let tests = sample_tests(&mut fixture);
    let mut model = TestModel::default();
    model.replace_tests(tests.clone());
    model.expand_all();
    let [case_two, removes, case_one, adds] = [0, 1, 2, 3].map(|index| tests.get(index).expect("there are four tests"));

    // Act
    model.report(vec![report_of(adds, TestState::Passed, 2_000), report_of(case_one, TestState::Skipped, 0)]);
    let passed_and_skipped = model.snapshot();
    model.report(vec![report_of(removes, TestState::Failed, 1_500_000), report_of(case_two, TestState::Passed, 500)]);
    let with_a_failure = model.snapshot();

    // Assert
    let state_of = |rows: &TestRows, name: &str| rows.rows().iter().find(|row| row.name == name).map(|row| (row.state, row.duration_microseconds));
    assert_eq!(state_of(&passed_and_skipped, "CartTests (2)"), Some((TestState::Passed, Some(2_000))));
    assert_eq!(state_of(&passed_and_skipped, "ScoreTests (2)"), Some((TestState::Skipped, Some(0))));
    assert_eq!(state_of(&passed_and_skipped, "Shop.Tests (4)"), Some((TestState::Skipped, Some(2_000))));
    assert_eq!(state_of(&passed_and_skipped, "removes_an_item"), Some((TestState::NotRun, None)));
    assert_eq!(state_of(&with_a_failure, "Shop.Tests (4)"), Some((TestState::Failed, Some(1_502_500))));
    assert_eq!(state_of(&with_a_failure, "Counts (2)"), Some((TestState::Skipped, Some(500))));
    let failed = with_a_failure.rows().iter().find(|row| row.name == "removes_an_item").expect("the test is shown");
    assert_eq!(failed.message(), Some("Expected 3 but was 4."));
    assert_eq!(TestState::ALL.map(|state| with_a_failure.count(state)), [1, 1, 2, 0]);
    assert_eq!(TestState::ALL.map(|state| passed_and_skipped.count(state)), [0, 1, 1, 2]);
}

/// Covers TESTEXP-024 and TESTEXP-025: a group is drawn as outdated when all results in it are, and a new result of a test is not outdated.
#[test]
fn report_when_all_results_of_a_group_are_outdated_should_mark_the_group_as_outdated() {
    // Arrange
    let mut fixture = TestItemFixture::default();
    let tests = sample_tests(&mut fixture);
    let mut model = TestModel::default();
    model.replace_tests(tests.clone());
    model.expand_all();
    let [case_two, removes, adds] = [0, 1, 3].map(|index| tests.get(index).expect("there are four tests"));
    let outdated = |test: &TestItem| TestReport { is_outdated: true, ..report_of(test, TestState::Passed, 1_000) };

    // Act
    model.report(vec![outdated(adds), outdated(removes), outdated(case_two)]);
    let all_outdated = model.snapshot();
    model.report(vec![report_of(adds, TestState::Passed, 1_000)]);
    let one_new = model.snapshot();

    // Assert
    let is_outdated = |rows: &TestRows, name: &str| rows.rows().iter().find(|row| row.name == name).map(|row| row.is_outdated);
    assert_eq!(is_outdated(&all_outdated, "CartTests (2)"), Some(true));
    assert_eq!(is_outdated(&all_outdated, "Shop.Tests (4)"), Some(true));
    assert_eq!(is_outdated(&all_outdated, "Counts(points: 1)"), Some(false), "a test without a result has nothing that is outdated");
    assert_eq!(is_outdated(&one_new, "Adds_the_price"), Some(false));
    assert_eq!(is_outdated(&one_new, "removes_an_item"), Some(true));
    assert_eq!(is_outdated(&one_new, "CartTests (2)"), Some(false));
    assert_eq!(is_outdated(&one_new, "ScoreTests (2)"), Some(true));
}

/// Covers TESTEXP-030: Clear Test Results makes the tests of the named rows not run, a group's with all tests in it, and without rows all tests.
#[test]
fn clear_results_when_rows_are_named_should_make_their_tests_not_run_and_keep_the_others() {
    // Arrange
    let mut fixture = TestItemFixture::default();
    let tests = sample_tests(&mut fixture);
    let mut model = TestModel::default();
    model.replace_tests(tests.clone());
    model.expand_all();
    model.report(tests.iter().map(|test| report_of(test, TestState::Passed, 1_000)).collect());
    let all_passed = model.snapshot();
    let class = key_of(&all_passed, "CartTests (2)");

    // Act
    model.clear_results(Some(&[class]));
    let class_cleared = model.snapshot();
    model.clear_results(None);
    let all_cleared = model.snapshot();

    // Assert
    assert_eq!(all_passed.count(TestState::Passed), 4);
    assert_eq!((class_cleared.count(TestState::Passed), class_cleared.count(TestState::NotRun)), (2, 2));
    let cleared = class_cleared.rows().iter().find(|row| row.key == class).expect("the class is shown");
    assert_eq!((cleared.state, cleared.duration_microseconds), (TestState::NotRun, None));
    assert_eq!(all_cleared.count(TestState::NotRun), 4);
}

/// Covers TESTEXP-026 and TESTEXP-010: when the tests are found again, a test that is still there keeps its result, groups stay unfolded, and rows keep their
/// keys, so that what is selected stays selected.
#[test]
fn replace_tests_when_tests_are_found_again_should_keep_results_keys_and_what_was_unfolded() {
    // Arrange
    let mut fixture = TestItemFixture::default();
    let tests = sample_tests(&mut fixture);
    let mut model = TestModel::default();
    model.replace_tests(tests.clone());
    model.expand_all();
    model.report(tests.iter().map(|test| report_of(test, TestState::Passed, 1_000)).collect());
    let before = model.snapshot();
    let mut found_again: Vec<TestItem> = tests.iter().skip(1).cloned().collect();
    found_again.push(test_of(&mut fixture, "CartTests", "Is_empty_at_first", "Is_empty_at_first"));

    // Act
    model.replace_tests(found_again);
    let after = model.snapshot();

    // Assert
    assert_eq!(
        shown(&after),
        [
            (0, "Shop.Tests (4)"),
            (1, "Shop.Tests.Orders (4)"),
            (2, "CartTests (3)"),
            (3, "Adds_the_price"),
            (3, "Is_empty_at_first"),
            (3, "removes_an_item"),
            (2, "ScoreTests (1)"),
            (3, "Counts(points: 1)"),
        ]
    );
    assert_eq!((after.count(TestState::Passed), after.count(TestState::NotRun)), (3, 1));
    assert_eq!(key_of(&before, "Adds_the_price"), key_of(&after, "Adds_the_price"));
    assert_eq!(key_of(&before, "Shop.Tests.Orders (4)"), key_of(&after, "Shop.Tests.Orders (4)"));
}

/// Covers the edge cases of specs/test/test-explorer.md: a test without namespace or class stands under what it has, a project built for several frameworks is
/// one group for each, named with the framework, and names that differ only in case keep one order.
#[test]
fn snapshot_when_tests_lack_a_class_or_a_project_has_two_frameworks_should_still_place_every_test() {
    // Arrange
    let mut fixture = TestItemFixture::default();
    let bare = |items: &mut TestItemFixture, project: &str, framework: &str, name: &str| {
        items.create_with(TestItemOverrides {
            project_path: Override::Fixed(PathBuf::from(project)),
            target_framework: Override::Fixed(framework.to_owned()),
            namespace_name: Override::Fixed(None),
            class_name: Override::Fixed(None),
            method_name: Override::Fixed(None),
            name: Override::Fixed(name.to_owned()),
            ..TestItemOverrides::default()
        })
    };
    let tests = vec![
        bare(&mut fixture, "/shop/Zebra/Zebra.csproj", "net11.0", "b_test"),
        bare(&mut fixture, "/shop/Zebra/Zebra.csproj", "net11.0", "A_test"),
        bare(&mut fixture, "/shop/apple/apple.csproj", "net11.0", "only"),
        bare(&mut fixture, "/shop/apple/apple.csproj", "net10.0", "only"),
    ];
    let mut model = TestModel::default();
    model.replace_tests(tests);
    model.expand_all();

    // Act
    let rows = model.snapshot();

    // Assert
    assert_eq!(
        shown(&rows),
        [(0, "apple (net10.0) (1)"), (1, "only"), (0, "apple (net11.0) (1)"), (1, "only"), (0, "Zebra (2)"), (1, "A_test"), (1, "b_test")]
    );
    let keys: HashSet<u64> = rows.rows().iter().map(|row| row.key).collect();
    assert_eq!(keys.len(), rows.rows().len(), "every row has its own key");
}

/// Covers the hostile inputs of the feed: no tests, a result for a test that is not there, a row that is not there, and the same test found twice.
#[test]
fn report_when_a_result_or_a_row_names_nothing_that_is_there_should_change_nothing() {
    // Arrange
    let mut fixture = TestItemFixture::default();
    let mut model = TestModel::default();
    let empty = model.snapshot();
    let test = test_of(&mut fixture, "CartTests", "Adds_the_price", "Adds_the_price");
    let unknown = TestReport { test_identifier: "no such test".to_owned(), ..report_of(&test, TestState::Failed, 1) };

    // Act
    model.report(vec![unknown.clone()]);
    model.set_expanded(&[7], true, true);
    model.clear_results(Some(&[7]));
    let still_empty = model.snapshot();
    model.replace_tests(vec![test.clone(), test]);
    model.report(vec![unknown]);
    model.expand_all();
    let twice = model.snapshot();

    // Assert
    assert_eq!((empty.rows().len(), empty.test_count()), (0, 0));
    assert_eq!(still_empty.rows().len(), 0);
    assert_eq!(twice.test_count(), 1, "a test found twice is one test");
    assert_eq!(twice.count(TestState::NotRun), 1);
}
