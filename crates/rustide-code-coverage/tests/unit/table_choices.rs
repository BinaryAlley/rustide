//! Unit tests for [`TableChoices`] and what it consists of.

use std::array;

use crate::{
    coverage_results::CoverageNumbers,
    table_choices::{CoverageGrouping, Folding, GroupName, HiddenKinds, TableChoices},
};

/// Covers COVERAGE-054: there are as many levels as the longest namespace has parts, and each name leads back to its step.
#[test]
fn steps_when_the_longest_namespace_has_two_parts_should_end_with_level_two() {
    // Act
    let steps: Vec<CoverageGrouping> = CoverageGrouping::steps(2).collect();

    // Assert
    let labels: Vec<String> = steps.iter().map(|step| step.label()).collect();
    assert_eq!(labels, ["No grouping", "By assembly", "By namespace, level 1", "By namespace, level 2"]);
    assert!(steps.iter().all(|step| CoverageGrouping::from_name(&step.name()) == Some(*step)));
    assert_eq!(TableChoices::default().grouping, CoverageGrouping::Assembly);
}

/// Covers COVERAGE-054, COVERAGE-122.
#[test]
fn from_name_when_there_is_no_such_step_should_be_none() {
    // Act
    let steps = ["", "class", "namespace-0", "namespace-", "namespace-x"].map(CoverageGrouping::from_name);

    // Assert
    assert_eq!(steps, [None; 5]);
}

/// Covers COVERAGE-054: one group can be another way than all, until all are folded or unfolded again.
#[test]
fn is_folded_when_all_and_one_were_changed_should_follow_the_last() {
    // Arrange
    let [core, tests] = ["Shop.Core", "Shop.Tests"].map(|name| GroupName { assembly: name.to_owned(), namespace: None });
    let mut folding = Folding::default();
    let at_first = [true, false].map(|is_folded| folding.is_folded(&core, is_folded));

    // Act
    folding.set_all(true);
    folding.set(core.clone(), false);
    let after_one = [&core, &tests].map(|name| folding.is_folded(name, false));
    folding.set_all(true);
    let after_all = folding.is_folded(&core, false);

    // Assert
    assert_eq!((at_first, after_one, after_all), ([true, false], [false, true], true));
}

/// Covers COVERAGE-058: each setting hides its kind and no other.
#[test]
fn hide_when_one_kind_is_hidden_should_leave_the_others() {
    // Arrange
    let numbers = |covered_lines, coverable_lines, branches| CoverageNumbers { covered_lines, coverable_lines, branches, ..CoverageNumbers::default() };
    let classes = [numbers(0, 0, 0), numbers(0, 2, 0), numbers(2, 2, 0), numbers(1, 2, 0), numbers(2, 2, 2)];
    let kinds = [
        HiddenKinds { not_coverable: true, ..HiddenKinds::default() },
        HiddenKinds { uncovered: true, ..HiddenKinds::default() },
        HiddenKinds { fully_covered: true, ..HiddenKinds::default() },
        HiddenKinds::default(),
    ];

    // Act
    let hidden = kinds.map(|kind| classes.map(|class| kind.hide(class)));

    // Assert
    let only = |place: usize| array::from_fn(|index| index == place);
    assert_eq!(hidden, [only(0), only(1), only(2), [false; 5]]);
}
