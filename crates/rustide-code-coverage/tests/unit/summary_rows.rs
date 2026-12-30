//! Unit tests for [`CoverageTotals`] and [`SummaryRows`].

use std::time::SystemTime;

use crate::{
    coverage_rows::FileMarks,
    coverage_service::RunCoverage,
    sample_results::sample_results,
    summary_rows::{CoverageTotals, SummaryRows},
};

/// Returns a run of 1,200 tests with two assemblies.
fn run() -> RunCoverage {
    let results = sample_results(&[
        (("Shop.Core", "Shop.Core.Cart", "/Shop/Cart.cs"), &[1, 0, 1], None),
        (("Shop.Tests", "Shop.Tests.CartTests", "/Shop/CartTests.cs"), &[1], None),
    ]);
    RunCoverage { results, tested_at: SystemTime::UNIX_EPOCH, ended_at: SystemTime::now(), test_count: 1200 }
}

/// Covers COVERAGE-057: the view has every number, the shares with what they are of, and when the run ended.
#[test]
fn new_when_there_is_a_run_should_have_its_numbers() {
    // Arrange
    let run = run();

    // Act
    let summary = SummaryRows::new(&run, CoverageTotals::new(&run.results, &FileMarks::default()));

    // Assert
    let value = |name: &str| summary.rows().iter().find(|(known, _)| *known == name).map(|(_, value)| value.as_str());
    let counts = ["Tests", "Assemblies", "Classes", "Files", "Covered lines", "Uncovered lines", "Coverable lines", "Total lines"].map(value);
    assert_eq!(counts, ["1,200", "2", "2", "2", "3", "1", "4", "20"].map(Some));
    assert_eq!((value("Line coverage"), value("Branch coverage")), (Some("75% (3 of 4)"), Some("(0 of 0)")));
    assert!(value("Run ended").is_some_and(|time| !time.is_empty()));
}

/// Covers COVERAGE-120: what is in a closed file is in none of the numbers.
#[test]
fn new_when_a_file_is_closed_should_not_count_it() {
    // Arrange
    let files = FileMarks { closed: [0].into_iter().collect(), ..FileMarks::default() };

    // Act
    let totals = CoverageTotals::new(&run().results, &files);

    // Assert
    assert_eq!((totals.assemblies, totals.classes, totals.files), (1, 1, 1));
    assert_eq!((totals.numbers.coverable_lines, totals.numbers.total_lines), (1, 10));
}

/// Covers COVERAGE-120: a class with a part in a closed file is not told, so its part in an open file is in none of the numbers either, and what others have in
/// that file is.
#[test]
fn new_when_a_class_is_partly_in_a_closed_file_should_not_count_its_other_part() {
    // Arrange
    let results = sample_results(&[
        (("Shop.Core", "Shop.Core.Cart", "/Shop/Cart.cs"), &[1], None),
        (("Shop.Core", "Shop.Core.Order", "/Shop/Closed/Order.cs"), &[1, 1], None),
        (("Shop.Core", "Shop.Core.Order", "/Shop/Order.cs"), &[1, 1, 1], None),
        (("Shop.Core", "Shop.Core.Price", "/Shop/Cart.cs"), &[1, 1], None),
    ]);
    let closed = (0_u32..).zip(results.files()).find(|(_, file)| file.path.ends_with("Closed/Order.cs")).map(|(number, _)| number);
    let files = FileMarks { closed: closed.into_iter().collect(), ..FileMarks::default() };

    // Act
    let totals = CoverageTotals::new(&results, &files);

    // Assert
    assert_eq!((totals.classes, totals.files, totals.numbers.total_lines), (2, 1, 10));
}
