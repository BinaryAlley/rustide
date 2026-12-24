//! Unit tests for [`LeftOutTests`].

use super::LeftOutTests;

/// Covers TESTEXP-128: each reason for which tests were not run has a sentence of its own with its number, and one test is not "1 tests".
#[test]
fn reasons_when_tests_were_left_out_should_give_each_reason_its_number() {
    // Arrange
    let one = LeftOutTests { no_result_count: 0, missing_count: 1, not_built_count: 1, not_built_projects: 1 };
    let several = LeftOutTests { no_result_count: 0, missing_count: 2, not_built_count: 3, not_built_projects: 4 };

    // Act
    let (for_one, for_several, without_any) = (one.reasons(), several.reasons(), LeftOutTests::default().reasons());

    // Assert
    let starts = |reasons: &[String], expected: [&str; 3]| reasons.len() == 3 && reasons.iter().zip(expected).all(|(reason, start)| reason.starts_with(start));
    assert!(starts(&for_one, ["1 test was", "1 test was", "The tests of 1 project were"]), "{for_one:?}");
    assert!(starts(&for_several, ["2 tests were", "3 tests were", "The tests of 4 projects were"]), "{for_several:?}");
    assert_eq!(without_any, Vec::<String>::new());
    assert!(LeftOutTests::default().is_empty() && !one.is_empty());
}

/// Covers TESTEXP-004 and TESTEXP-128: when no test was run, the sentence says so first and then why, with the numbers when there are two reasons.
#[test]
fn nothing_ran_text_when_no_test_was_run_should_say_so_and_why() {
    // Arrange
    let missing = LeftOutTests { missing_count: 2, ..LeftOutTests::default() };
    let not_built = LeftOutTests { not_built_count: 3, ..LeftOutTests::default() };
    let both = LeftOutTests { missing_count: 2, not_built_count: 3, ..LeftOutTests::default() };

    // Act
    let texts = [missing, not_built, both].map(|left_out| left_out.nothing_ran_text());

    // Assert
    assert!(texts.iter().all(|text| text.starts_with("No tests were run")), "{texts:?}");
    let [of_missing, of_not_built, of_both] = &texts;
    assert!(of_missing.contains("found") && !of_missing.contains("built"), "{of_missing}");
    assert!(of_not_built.contains("built") && !of_not_built.contains("found"), "{of_not_built}");
    assert!(of_both.contains("2 tests") && of_both.contains("3 tests"), "{of_both}");
}
