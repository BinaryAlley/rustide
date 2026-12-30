//! Unit tests for [`TestModel`].

use std::{collections::HashSet, path::PathBuf, slice};

use rustide_host_protocol::{DiscoveredTest, TestOutcome, TestResult};
use rustide_testkit::Override;
use rustide_user_interface::RowExpansion;

use crate::{
    TestItem, TestReport, TestState,
    fixtures::{TestItemFixture, TestItemOverrides},
    left_out_tests::LeftOutTests,
    run_selection::{RunScope, RunSelection, TestName},
    run_tally::RunTally,
    test_model::TestModel,
    test_place::TestPlace,
    test_progress::TestProgress,
    test_rows::{RowKind, TestRow, TestRows},
};

/// The project of most tests here.
const PROJECT: &str = "/shop/Shop.Tests/Shop.Tests.csproj";

/// A second project, for the tests about what a build does to the results of one project among several.
const MAIL_PROJECT: &str = "/shop/Shop.Mail.Tests/Shop.Mail.Tests.csproj";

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

/// Covers SECTX-058: the tests of a project that was unloaded are gone, and those of the others stay.
#[test]
fn forget_projects_when_a_project_was_unloaded_should_keep_the_tests_of_the_others() {
    // Arrange
    let mut fixture = TestItemFixture::default();
    let mut model = TestModel::default();
    let mail = TestItem { project_path: PathBuf::from(MAIL_PROJECT), ..test_of(&mut fixture, "MailTests", "Sends_the_order", "Sends_the_order") };
    model.replace_tests(sample_tests(&mut fixture).into_iter().chain([mail]).collect());
    model.expand_all();

    // Act
    model.forget_projects(&HashSet::from([PathBuf::from(PROJECT)]));

    // Assert
    let rows = model.snapshot();
    let names: Vec<&str> = shown(&rows).into_iter().map(|(_, name)| name).collect();
    assert!(names.contains(&"Sends_the_order") && !names.contains(&"CartTests"), "{names:?}");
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

/// Returns a test of the project at `project`, which has neither namespace nor class and which the list names `name`.
fn test_in(fixture: &mut TestItemFixture, project: &str, name: &str) -> TestItem {
    fixture.create_with(TestItemOverrides {
        project_path: Override::Fixed(PathBuf::from(project)),
        target_framework: Override::Fixed("net11.0".to_owned()),
        namespace_name: Override::Fixed(None),
        class_name: Override::Fixed(None),
        method_name: Override::Fixed(None),
        name: Override::Fixed(name.to_owned()),
        ..TestItemOverrides::default()
    })
}

/// Returns `test` as a host names it when it finds it.
fn found(test: &TestItem) -> DiscoveredTest {
    DiscoveredTest {
        identifier: test.identifier.clone(),
        fully_qualified_name: test.fully_qualified_name.clone(),
        name: test.name.clone(),
        namespace_name: test.namespace_name.clone(),
        class_name: test.class_name.clone(),
        method_name: test.method_name.clone(),
        source_path: None,
        source_line: None,
        traits: Vec::new(),
    }
}

/// Returns the result that a run brings for `test`: `outcome` after 1.5 ms, with `message`.
fn result_of(test: &TestItem, outcome: TestOutcome, message: Option<&str>) -> TestResult {
    TestResult {
        test_identifier: test.identifier.clone(),
        outcome,
        duration_microseconds: 1_500,
        message: message.map(str::to_owned),
        stack_trace: None,
        standard_output: None,
        is_text_cut: false,
    }
}

/// Returns what names `test` among all tests.
fn name_of(test: &TestItem) -> TestName {
    (test.project_path.clone(), test.target_framework.clone(), test.identifier.clone())
}

/// Returns the tests that `selection` names, sorted, or `None` when it names all tests.
fn named(selection: RunSelection) -> Option<Vec<TestName>> {
    match selection {
        RunSelection::All => None,
        RunSelection::Tests(mut names) => {
            names.sort();
            Some(names)
        }
    }
}

/// Returns the row of `rows` whose name is `name`.
fn row_named<'rows>(rows: &'rows TestRows, name: &str) -> &'rows TestRow {
    rows.rows().iter().find(|row| row.name == name).expect("a row has this name")
}

/// Returns a model with the tests of [`sample_tests`], which have all passed, and these tests: the second case, `removes_an_item`, the first case and
/// `Adds_the_price`.
fn model_with_passed_tests() -> (TestModel, [TestItem; 4]) {
    let mut fixture = TestItemFixture::default();
    let tests = sample_tests(&mut fixture);
    let mut model = TestModel::default();
    model.replace_tests(tests.clone());
    model.report(tests.iter().map(|test| report_of(test, TestState::Passed, 1_000)).collect());
    (model, tests.try_into().expect("there are four tests"))
}

/// Covers TESTEXP-123 and TESTEXP-130: the tests that a host names are added as they come, a later naming replaces an earlier one, and with the last list
/// of a project and framework the tests that were not named for it are gone. A test that is still there keeps its result.
#[test]
fn add_found_when_the_last_list_of_a_project_leaves_a_test_out_should_drop_it_and_keep_the_results_of_the_others() {
    // Arrange
    let (mut model, [_case_two, removes, case_one, adds]) = model_with_passed_tests();
    let renamed = DiscoveredTest { name: "Adds_the_tax".to_owned(), ..found(&adds) };

    // Act
    model.begin_finding();
    model.add_found(PROJECT, "net11.0", vec![found(&adds), found(&removes)], false);
    let while_finding = model.snapshot();
    model.add_found(PROJECT, "net11.0", vec![renamed, found(&case_one)], true);
    let found_again = model.snapshot();

    // Assert
    assert_eq!(while_finding.test_count(), 4, "nothing is gone before the last list");
    assert_eq!(
        shown(&found_again),
        [
            (0, "Shop.Tests (3)"),
            (1, "Shop.Tests.Orders (3)"),
            (2, "CartTests (2)"),
            (3, "Adds_the_tax"),
            (3, "removes_an_item"),
            (2, "ScoreTests (1)"),
            (3, "Counts(points: 1)"),
        ]
    );
    assert_eq!(found_again.count(TestState::Passed), 3);
}

/// Covers TESTEXP-127: when all tests of the solution were looked for, the tests of a project for which none was named are gone, unless the host says that
/// the project is not built, so that it could not look in it.
#[test]
fn end_finding_when_no_test_of_a_project_was_named_should_drop_its_tests_unless_the_project_is_not_built() {
    // Arrange
    let (removed_project, not_built_project) = ("/shop/Removed.Tests/Removed.Tests.csproj", "/shop/Unbuilt.Tests/Unbuilt.Tests.csproj");
    let mut fixture = TestItemFixture::default();
    let kept = test_in(&mut fixture, PROJECT, "Stays");
    let tests = vec![kept.clone(), test_in(&mut fixture, removed_project, "Goes"), test_in(&mut fixture, not_built_project, "Waits")];
    let mut model = TestModel::default();
    model.replace_tests(tests);

    // Act
    model.begin_finding();
    model.add_found(PROJECT, "net11.0", vec![found(&kept)], true);
    let before_the_end = model.snapshot();
    model.end_finding(&[not_built_project.to_owned()]);
    let after_the_end = model.snapshot();

    // Assert
    assert_eq!(before_the_end.test_count(), 3);
    assert_eq!(shown(&after_the_end), [(0, "Shop.Tests (1)"), (1, "Stays"), (0, "Unbuilt.Tests (1)"), (1, "Waits")]);
}

/// Covers TESTEXP-030 and TESTEXP-110: each command that runs tests names them in its way: all, those of rows with what is in them, those in a state, those
/// with a fully qualified name, or those of the run before.
#[test]
fn select_when_a_scope_names_tests_should_return_those_tests() {
    // Arrange
    let (mut model, [case_two, removes, case_one, adds]) = model_with_passed_tests();
    model.clear_results(None);
    model.report(vec![report_of(&removes, TestState::Failed, 1_000), report_of(&adds, TestState::Passed, 1_000)]);
    let class = key_of(&model.snapshot(), "ScoreTests (2)");
    let mut both_cases = vec![name_of(&case_one), name_of(&case_two)];
    both_cases.sort();
    let earlier = RunSelection::Tests(vec![name_of(&adds)]);

    // Act
    let all = model.select(&RunScope::All);
    let failed = model.select(&RunScope::State(TestState::Failed));
    let not_run = model.select(&RunScope::State(TestState::NotRun));
    let of_the_class = model.select(&RunScope::Rows(vec![class, class]));
    let by_name = model.select(&RunScope::Names(vec![adds.fully_qualified_name.clone(), "No.Such.Test".to_owned()]));
    let by_no_name = model.select(&RunScope::Names(vec!["No.Such.Test".to_owned()]));
    let of_the_project = model.select(&RunScope::Project(adds.project_path.clone()));
    let of_no_project = model.select(&RunScope::Project(PathBuf::from("/no/such/Project.csproj")));
    let same = model.select(&RunScope::Same(earlier.clone()));

    // Assert
    assert_eq!(all, RunSelection::All);
    assert_eq!(named(failed), Some(vec![name_of(&removes)]));
    assert_eq!(named(not_run), Some(both_cases.clone()));
    assert_eq!(named(of_the_class), Some(both_cases), "a group names the tests in it, each once");
    assert_eq!(named(by_name), Some(vec![name_of(&adds)]));
    assert!(by_no_name.is_empty());
    let is_of_the_project =
        named(of_the_project).is_some_and(|names| names.contains(&name_of(&adds)) && names.iter().all(|(path, ..)| *path == adds.project_path));
    assert!(is_of_the_project, "the tests of a project are those with its path (SECTX-045)");
    assert!(of_no_project.is_empty());
    assert_eq!(same, earlier);
}

/// The file of the class `ScoreTests` in the tests of places.
const SCORE_FILE: &str = "/shop/Shop.Tests/ScoreTests.cs";

/// Returns a test of the namespace `namespace` and the class `class` of [`PROJECT`], whose method is `method` and whose source is in `file`.
fn test_at(fixture: &mut TestItemFixture, namespace: Option<&str>, class: &str, method: &str, file: Option<&str>) -> TestItem {
    fixture.create_with(TestItemOverrides {
        project_path: Override::Fixed(PathBuf::from(PROJECT)),
        target_framework: Override::Fixed("net11.0".to_owned()),
        namespace_name: Override::Fixed(namespace.map(str::to_owned)),
        class_name: Override::Fixed(Some(class.to_owned())),
        method_name: Override::Fixed(Some(method.to_owned())),
        name: Override::Fixed(method.to_owned()),
        source: Override::Fixed(file.map(|path| (PathBuf::from(path), 10))),
        ..TestItemOverrides::default()
    })
}

/// Returns the place in the file `file` at which the caret is in the method `method_name` of the type `type_name`, as far as these are given.
fn place_in(file: &str, type_name: Option<&str>, method_name: Option<&str>) -> RunScope {
    RunScope::Place(TestPlace { file: PathBuf::from(file), type_name: type_name.map(str::to_owned), method_name: method_name.map(str::to_owned) })
}

/// Returns a model with tests in two files: in [`SCORE_FILE`] two cases of `ScoreTests.Counts`, `ScoreTests.Starts_at_zero`, a test of the class `Inner`
/// inside `ScoreTests` and one of the class `ScoreTestsMore`; elsewhere `CartTests.Counts`, a test of a class `ScoreTests` without a namespace, and a test
/// whose source nobody knows. Returns the tests in this order too.
fn model_with_tests_in_files() -> (TestModel, [TestItem; 8]) {
    let mut fixture = TestItemFixture::default();
    let orders = Some("Shop.Tests.Orders");
    let tests = [
        TestItem { name: "Counts(points: 1)".to_owned(), ..test_at(&mut fixture, orders, "ScoreTests", "Counts", Some(SCORE_FILE)) },
        TestItem { name: "Counts(points: 2)".to_owned(), ..test_at(&mut fixture, orders, "ScoreTests", "Counts", Some(SCORE_FILE)) },
        test_at(&mut fixture, orders, "ScoreTests", "Starts_at_zero", Some(SCORE_FILE)),
        test_at(&mut fixture, orders, "ScoreTests+Inner", "Counts", Some(SCORE_FILE)),
        test_at(&mut fixture, orders, "ScoreTestsMore", "Counts", Some(SCORE_FILE)),
        test_at(&mut fixture, orders, "CartTests", "Counts", Some("/shop/Shop.Tests/CartTests.cs")),
        test_at(&mut fixture, None, "ScoreTests", "Counts", Some("/shop/Shop.Tests/Other.cs")),
        test_at(&mut fixture, orders, "PriceTests", "Counts", None),
    ];
    let mut model = TestModel::default();
    model.replace_tests(tests.to_vec());
    (model, tests)
}

/// Returns the names of `tests`, sorted, as [`named`] returns those of a selection.
fn names_of(tests: &[&TestItem]) -> Vec<TestName> {
    let mut names: Vec<TestName> = tests.iter().map(|test| name_of(test)).collect();
    names.sort();
    names
}

/// Covers TESTEXP-031: a place in a method names the tests of that method of that class, every case of it, and no test of the same name elsewhere.
#[test]
fn select_when_a_place_is_in_a_test_method_should_return_every_case_of_that_method_only() {
    // Arrange
    let (mut model, [first_case, second_case, _starts, inner, ..]) = model_with_tests_in_files();

    // Act
    let of_the_method = model.select(&place_in(SCORE_FILE, Some("Shop.Tests.Orders.ScoreTests"), Some("Counts")));
    let of_the_inner_method = model.select(&place_in(SCORE_FILE, Some("Shop.Tests.Orders.ScoreTests.Inner"), Some("Counts")));

    // Assert
    assert_eq!(named(of_the_method), Some(names_of(&[&first_case, &second_case])));
    assert_eq!(named(of_the_inner_method), Some(names_of(&[&inner])), "a class inside a class is written with a plus sign by the test frameworks");
}

/// Covers TESTEXP-031: a place in a class and in no test method names the tests of that class and of the classes inside it, wherever their sources are,
/// and none of a class whose name only begins like it or that is in another namespace.
#[test]
fn select_when_a_place_is_in_no_test_method_should_return_the_tests_of_the_class_and_of_the_classes_inside_it() {
    // Arrange
    let (mut model, [first_case, second_case, starts, inner, _more, _cart, without_namespace, _unknown]) = model_with_tests_in_files();
    let of_the_class = Some(names_of(&[&first_case, &second_case, &starts, &inner]));

    // Act
    let outside_a_method = model.select(&place_in(SCORE_FILE, Some("Shop.Tests.Orders.ScoreTests"), None));
    let in_a_method_without_tests = model.select(&place_in(SCORE_FILE, Some("Shop.Tests.Orders.ScoreTests"), Some("Helper")));
    let in_a_class_without_namespace = model.select(&place_in("/shop/Shop.Tests/Other.cs", Some("ScoreTests"), None));

    // Assert
    assert_eq!(named(outside_a_method), of_the_class);
    assert_eq!(named(in_a_method_without_tests), of_the_class);
    assert_eq!(named(in_a_class_without_namespace), Some(names_of(&[&without_namespace])));
}

/// Covers TESTEXP-031: a place outside of a class, or in a class without tests, names the tests whose source is in the file, however the path of the file
/// is written. A file without tests names none, and a test whose source nobody knows is in no file.
#[test]
fn select_when_a_place_is_in_no_class_with_tests_should_return_the_tests_of_the_file() {
    // Arrange
    let (mut model, [first_case, second_case, starts, inner, more, ..]) = model_with_tests_in_files();
    let of_the_file = Some(names_of(&[&first_case, &second_case, &starts, &inner, &more]));
    let written_differently = if cfg!(windows) { "\\shop\\Shop.Tests\\scoretests.cs" } else { "/shop//Shop.Tests/./ScoreTests.cs" };

    // Act
    let outside_a_class = model.select(&place_in(SCORE_FILE, None, None));
    let in_a_class_without_tests = model.select(&place_in(SCORE_FILE, Some("Shop.Tests.Orders.Unrelated"), Some("Counts")));
    let by_another_spelling = model.select(&place_in(written_differently, None, None));
    let in_a_file_without_tests = model.select(&place_in("/shop/Shop.Tests/Prices.cs", Some("Shop.Tests.Orders.Prices"), None));
    let in_no_file = model.select(&place_in("", None, None));

    // Assert
    assert_eq!(named(outside_a_class), of_the_file);
    assert_eq!(named(in_a_class_without_tests), of_the_file);
    assert_eq!(named(by_another_spelling), of_the_file);
    assert!(in_a_file_without_tests.is_empty() && in_no_file.is_empty());
}

/// Covers TESTEXP-031: type parameters are no part of a name. A test framework writes a class with them as its name and their number, and the place has
/// the name alone.
#[test]
fn select_when_a_class_has_type_parameters_should_take_its_name_without_their_number() {
    // Arrange
    let mut fixture = TestItemFixture::default();
    let in_the_box = test_at(&mut fixture, Some("Shop"), "Box`1", "Holds", Some("/shop/Box.cs"));
    let inside_the_box = test_at(&mut fixture, Some("Shop"), "Box`1+Lid`2", "Closes", Some("/shop/Box.cs"));
    let in_the_boxes = test_at(&mut fixture, Some("Shop"), "Boxes", "Holds", Some("/shop/Boxes.cs"));
    let mut model = TestModel::default();
    model.replace_tests(vec![in_the_box.clone(), inside_the_box.clone(), in_the_boxes]);

    // Act
    let of_the_method = model.select(&place_in("/shop/Box.cs", Some("Shop.Box"), Some("Holds")));
    let of_the_class = model.select(&place_in("/shop/Box.cs", Some("Shop.Box"), None));
    let of_the_class_inside = model.select(&place_in("/shop/Box.cs", Some("Shop.Box.Lid"), None));

    // Assert
    assert_eq!(named(of_the_method), Some(names_of(&[&in_the_box])));
    assert_eq!(named(of_the_class), Some(names_of(&[&in_the_box, &inside_the_box])));
    assert_eq!(named(of_the_class_inside), Some(names_of(&[&inside_the_box])));
}

/// Covers TESTEXP-033, TESTEXP-024 and TESTEXP-130: the tests of a run wait, then run, then have their result, and the groups above them show that; the
/// result a test had is outdated until the run brings a new one. What the host says of a test that is not part of the run, and a second result of a test,
/// is left out.
#[test]
fn begin_run_when_tests_run_should_show_them_waiting_then_running_then_with_their_results() {
    // Arrange
    let (mut model, [_case_two, removes, case_one, adds]) = model_with_passed_tests();
    let selection = RunSelection::Tests(vec![name_of(&adds), name_of(&removes)]);

    // Act
    model.begin_run(3, &selection);
    let waiting = model.snapshot();
    model.start_tests(&[adds.identifier.clone(), "no such test".to_owned(), case_one.identifier.clone()]);
    let running = model.snapshot();
    model.finish_tests(vec![
        result_of(&adds, TestOutcome::Failed, Some("Expected 3 but was 4.")),
        result_of(&case_one, TestOutcome::Failed, Some("not part of the run")),
        result_of(&adds, TestOutcome::Passed, None),
    ]);
    let one_finished = model.snapshot();

    // Assert
    let progress_of = |rows: &TestRows, name: &str| row_named(rows, name).progress;
    let progress_names = ["Shop.Tests (4)", "CartTests (2)", "Adds_the_price", "removes_an_item", "ScoreTests (2)", "Counts(points: 1)"];
    let (wait, run) = (Some(TestProgress::Waiting), Some(TestProgress::Running));
    assert_eq!(progress_names.map(|name| progress_of(&waiting, name)), [wait, wait, wait, wait, None, None]);
    assert_eq!(progress_names.map(|name| progress_of(&running, name)), [run, run, run, wait, None, None]);
    assert_eq!(progress_names.map(|name| progress_of(&one_finished, name)), [wait, wait, None, wait, None, None]);
    let shown_before = row_named(&waiting, "Adds_the_price");
    assert_eq!((shown_before.state, shown_before.is_outdated), (TestState::Passed, true));
    assert!(!row_named(&waiting, "Counts(points: 1)").is_outdated, "a test outside the run keeps its result as it is");
    let finished = row_named(&one_finished, "Adds_the_price");
    assert_eq!((finished.state, finished.is_outdated, finished.message()), (TestState::Failed, false, Some("Expected 3 but was 4.")));
    assert_eq!(row_named(&one_finished, "Counts(points: 1)").state, TestState::Passed);
    let expected = RunTally { number: 3, is_ended: false, test_count: 2, passed_count: 0, failed_count: 1, skipped_count: 0 };
    assert_eq!(one_finished.tally(), expected);
    assert_eq!(waiting.tally(), RunTally { failed_count: 0, ..expected });
}

/// Covers TESTEXP-034, TESTEXP-036 and TESTEXP-039: when a run ends, the tests without a result of it keep the one they had, as outdated; when the run was
/// broken off, they have failed with a message instead. A run can also end before it began to run tests.
#[test]
fn end_run_when_tests_have_no_result_of_the_run_should_leave_them_outdated_or_fail_them_when_it_was_broken_off() {
    for is_broken_off in [false, true] {
        // Arrange
        let (mut model, [_case_two, removes, _case_one, adds]) = model_with_passed_tests();
        model.begin_run(1, &RunSelection::All);
        model.start_tests(slice::from_ref(&removes.identifier));
        model.finish_tests(vec![result_of(&adds, TestOutcome::Passed, None)]);

        // Act
        model.end_run(1, is_broken_off);
        let ended = model.snapshot();
        model.end_run(9, false);
        let ended_before_it_began = model.snapshot();

        // Assert
        assert!(ended.rows().iter().all(|row| row.progress.is_none()), "case: {is_broken_off}: a test still waits or runs");
        let unfinished = row_named(&ended, "removes_an_item");
        let finished = row_named(&ended, "Adds_the_price");
        assert_eq!((finished.state, finished.is_outdated), (TestState::Passed, false), "case: {is_broken_off}");
        let tally = ended.tally();
        assert_eq!((tally.number, tally.is_ended, tally.test_count, tally.passed_count), (1, true, 4, 1), "case: {is_broken_off}");
        if is_broken_off {
            assert_eq!((unfinished.state, unfinished.is_outdated), (TestState::Failed, false));
            assert!(unfinished.message().is_some_and(|message| !message.is_empty()), "a test that the run left unfinished says why it failed");
            assert_eq!(tally.failed_count, 3);
        } else {
            assert_eq!((unfinished.state, unfinished.is_outdated, unfinished.message()), (TestState::Passed, true, None));
            assert_eq!(tally.failed_count, 0);
        }
        assert_eq!(ended_before_it_began.tally(), RunTally { number: 9, is_ended: true, ..RunTally::default() });
    }
}

/// Covers TESTEXP-036 and TESTEXP-128: when a run is complete, a test that the host found again and gave no result has failed, and one that it did not find
/// again, as it said by a number, keeps its result as outdated. What was left out is forgotten when the next run begins.
#[test]
fn complete_run_when_tests_have_no_result_should_fail_those_that_were_found_and_keep_those_that_were_not() {
    // Arrange
    let (mut model, [_case_two, removes, case_one, adds]) = model_with_passed_tests();
    model.begin_finding();
    model.add_found(PROJECT, "net11.0", vec![found(&adds), found(&removes)], false);
    model.begin_run(1, &RunSelection::Tests(vec![name_of(&adds), name_of(&removes), name_of(&case_one)]));
    model.finish_tests(vec![result_of(&adds, TestOutcome::Passed, None)]);

    // Act
    model.complete_run(1, 1, &[]);
    let completed = model.snapshot();
    model.begin_run(2, &RunSelection::All);
    let next = model.snapshot();

    // Assert
    let (without_result, not_found) = (row_named(&completed, "removes_an_item"), row_named(&completed, "Counts(points: 1)"));
    assert_eq!((without_result.state, without_result.is_outdated), (TestState::Failed, false));
    assert!(without_result.message().is_some_and(|message| message.contains("result")), "{:?}", without_result.message());
    assert_eq!((not_found.state, not_found.is_outdated, not_found.progress), (TestState::Passed, true, None));
    assert_eq!(completed.left_out(), LeftOutTests { no_result_count: 1, missing_count: 1, ..LeftOutTests::default() });
    assert_eq!(completed.tally(), RunTally { number: 1, is_ended: true, test_count: 3, passed_count: 1, failed_count: 1, skipped_count: 0 });
    assert!(next.left_out().is_empty());
}

/// Covers TESTEXP-125 and TESTEXP-036: a test during which the test process ended has failed, with the words of the host or else with ours, and a skipped
/// test shows why it was skipped.
#[test]
fn finish_tests_when_the_test_process_ended_during_a_test_should_show_the_test_as_failed_with_a_message() {
    // Arrange
    let (mut model, [_case_two, removes, case_one, adds]) = model_with_passed_tests();
    model.begin_run(1, &RunSelection::All);

    // Act
    model.finish_tests(vec![
        result_of(&adds, TestOutcome::ProcessEnded, None),
        result_of(&removes, TestOutcome::ProcessEnded, Some("The process was ended by a signal.")),
        result_of(&case_one, TestOutcome::Skipped, Some("Not on this system")),
    ]);
    let rows = model.snapshot();

    // Assert
    let without_words = row_named(&rows, "Adds_the_price");
    assert_eq!(without_words.state, TestState::Failed);
    assert!(without_words.message().is_some_and(|message| !message.is_empty()));
    let with_words = row_named(&rows, "removes_an_item");
    assert_eq!((with_words.state, with_words.message()), (TestState::Failed, Some("The process was ended by a signal.")));
    let skipped = row_named(&rows, "Counts(points: 1)");
    assert_eq!((skipped.state, skipped.message()), (TestState::Skipped, Some("Not on this system")));
    let tally = rows.tally();
    assert_eq!((tally.failed_count, tally.skipped_count, tally.passed_count, tally.finished_count()), (2, 1, 0, 3));
}

/// Returns the state of the row of `rows` named `name` and whether its results are outdated.
fn shown_of(rows: &TestRows, name: &str) -> (TestState, bool) {
    let row = row_named(rows, name);
    (row.state, row.is_outdated)
}

/// Covers TESTEXP-025: when a build has built one of several projects again, the results that the tests of that project have are outdated and keep their
/// state, however the build spells the path of the project. The results of the other projects stay as they are, and a test without a result has nothing
/// that is outdated.
#[test]
fn outdate_results_when_one_of_several_projects_was_built_again_should_make_only_its_results_outdated() {
    // Arrange
    let mut fixture = TestItemFixture::default();
    let tests = [
        test_in(&mut fixture, PROJECT, "Adds_the_price"),
        test_in(&mut fixture, PROJECT, "Removes_an_item"),
        test_in(&mut fixture, MAIL_PROJECT, "Sends_a_mail"),
        test_in(&mut fixture, MAIL_PROJECT, "Keeps_the_address"),
        test_in(&mut fixture, MAIL_PROJECT, "Never_ran"),
    ];
    let [adds, removes, sends, keeps, _never_ran] = &tests;
    let mut model = TestModel::default();
    model.replace_tests(tests.to_vec());
    model.report(vec![
        report_of(adds, TestState::Passed, 1_000),
        report_of(removes, TestState::Failed, 1_000),
        report_of(sends, TestState::Failed, 1_000),
        report_of(keeps, TestState::Skipped, 1_000),
    ]);
    let spelled_in_another_way = PathBuf::from("/shop//Shop.Mail.Tests/Shop.Mail.Tests.csproj");

    // Act
    model.outdate_results(&[PathBuf::from("/shop/Shop.Web/Shop.Web.csproj"), spelled_in_another_way]);
    let rows = model.snapshot();

    // Assert
    assert_eq!(shown_of(&rows, "Sends_a_mail"), (TestState::Failed, true));
    assert_eq!(shown_of(&rows, "Keeps_the_address"), (TestState::Skipped, true));
    assert_eq!(shown_of(&rows, "Never_ran"), (TestState::NotRun, false));
    assert_eq!(shown_of(&rows, "Shop.Mail.Tests (3)"), (TestState::Failed, true), "a group whose results are all outdated is outdated");
    assert_eq!(shown_of(&rows, "Adds_the_price"), (TestState::Passed, false));
    assert_eq!(shown_of(&rows, "Removes_an_item"), (TestState::Failed, false));
    assert_eq!(shown_of(&rows, "Shop.Tests (2)"), (TestState::Failed, false));
}

/// Covers TESTEXP-025: a build that built no project again, or none that has tests, leaves every result as it is.
#[test]
fn outdate_results_when_no_project_with_tests_was_built_again_should_leave_every_result_as_it_is() {
    // Arrange
    let (mut model, _tests) = model_with_passed_tests();

    // Act
    model.outdate_results(&[]);
    let after_no_project = model.snapshot();
    model.outdate_results(&[PathBuf::from("/shop/Shop.Web/Shop.Web.csproj"), PathBuf::from("/shop/Shop.Tests")]);
    let after_other_projects = model.snapshot();

    // Assert
    for rows in [&after_no_project, &after_other_projects] {
        assert_eq!(rows.test_count(), 4);
        assert!(rows.rows().iter().all(|row| (row.state, row.is_outdated) == (TestState::Passed, false)), "{:?}", shown(rows));
    }
}

/// Covers TESTEXP-025: the results that a run brings after the build are new, and the results of the rebuilt project that the run does not cover stay
/// outdated when the run has ended.
#[test]
fn outdate_results_when_a_run_follows_the_build_should_leave_outdated_what_the_run_does_not_cover() {
    // Arrange
    let (mut model, [_case_two, _removes, _case_one, adds]) = model_with_passed_tests();

    // Act
    model.outdate_results(&[PathBuf::from(PROJECT)]);
    model.begin_run(1, &RunSelection::Tests(vec![name_of(&adds)]));
    model.finish_tests(vec![result_of(&adds, TestOutcome::Failed, Some("Expected 3 but was 4."))]);
    model.end_run(1, false);
    let rows = model.snapshot();

    // Assert
    assert_eq!(shown_of(&rows, "Adds_the_price"), (TestState::Failed, false));
    for name in ["removes_an_item", "Counts(points: 1)", "Counts(points: 2)"] {
        assert_eq!(shown_of(&rows, name), (TestState::Passed, true), "{name}");
    }
    assert_eq!(shown_of(&rows, "ScoreTests (2)"), (TestState::Passed, true));
    assert_eq!(shown_of(&rows, "CartTests (2)"), (TestState::Failed, false));
}
