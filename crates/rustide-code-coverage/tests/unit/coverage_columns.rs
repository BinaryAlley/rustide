//! Unit tests for the columns of the table of classes.

use rustide_theme::Theme;
use rustide_user_interface::SortValue;

use crate::{
    coverage_columns::{BRANCH_COVERAGE, COLUMNS, LINE_COVERAGE, NAME, coverage_content, number_text, share_text, sort_value},
    coverage_results::CoverageNumbers,
};

/// Covers COVERAGE-053: shares are cut and not rounded, so only everything is 100%, and nothing coverable has no share.
#[test]
fn share_text_when_a_share_is_not_whole_should_cut_it_to_one_decimal() {
    // Act
    let texts = [(63, 284), (9_999, 10_000), (3, 4), (5, 5), (0, 7), (0, 0)].map(|(part, whole)| share_text(part, whole));

    // Assert
    assert_eq!(texts.each_ref().map(Option::as_deref), [Some("22.1%"), Some("99.9%"), Some("75%"), Some("100%"), Some("0%"), None]);
}

/// Covers COVERAGE-053.
#[test]
fn number_text_when_a_number_is_long_should_group_its_digits() {
    // Act
    let texts = [0, 999, 12_345].map(number_text);

    // Assert
    assert_eq!(texts, ["0", "999", "12,345"]);
}

/// Covers COVERAGE-053: a row without a share sorts below one of which nothing ran.
#[test]
fn sort_value_when_there_is_no_share_should_be_the_lowest() {
    // Arrange
    let uncovered = CoverageNumbers { coverable_lines: 3, branches: 2, ..CoverageNumbers::default() };
    let value = |column, numbers| match sort_value(column, "Cart", numbers) {
        SortValue::Number(number) => number,
        SortValue::Text(_) => u64::MAX,
    };

    // Act
    let shares = [LINE_COVERAGE, BRANCH_COVERAGE].map(|column| (value(column, CoverageNumbers::default()), value(column, uncovered)));

    // Assert
    assert!(shares.iter().all(|(without, nothing)| without < nothing), "{shares:?}");
    assert!(matches!(sort_value(NAME, "Cart", uncovered), SortValue::Text("Cart")));
}

/// Covers COVERAGE-053: the table has the columns that the commands know, in the same order.
#[test]
fn coverage_content_when_made_should_have_the_known_columns() {
    // Act
    let content = coverage_content(&Theme::dark().metrics);

    // Assert
    assert_eq!(content.columns.iter().map(|column| column.id).collect::<Vec<_>>(), COLUMNS);
}
