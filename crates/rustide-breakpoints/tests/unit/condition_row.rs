//! Unit tests for the rows of conditions (BREAKPOINT-092, BREAKPOINT-093, BREAKPOINT-102).

use std::collections::BTreeSet;

use rustide_commands::CommandArguments;
use rustide_workspace::{BreakpointExpression, BreakpointSettings, ExpressionKind, HitComparison, HitCondition};

use super::{ConditionComparison, ConditionKind, ConditionRow};

/// Returns every comparison.
fn comparisons() -> Vec<ConditionComparison> {
    ConditionKind::ALL.into_iter().flat_map(ConditionKind::comparisons).copied().collect()
}

/// Covers BREAKPOINT-102: every kind and every comparison is found by its own name, and nothing by another.
#[test]
fn named_when_a_name_is_given_should_return_what_has_it() {
    // Arrange
    let names: BTreeSet<&str> = comparisons().iter().map(|comparison| comparison.name()).collect();

    // Act
    let kinds = ConditionKind::ALL.map(|kind| ConditionKind::named(kind.name()));
    let found: Vec<Option<ConditionComparison>> = comparisons().iter().map(|comparison| ConditionComparison::named(comparison.name())).collect();

    // Assert
    assert_eq!(kinds, ConditionKind::ALL.map(Some));
    assert_eq!(found, comparisons().into_iter().map(Some).collect::<Vec<_>>());
    assert_eq!(names, BTreeSet::from(["isTrue", "hasChanged", "equal", "multiple", "atLeast"]));
    assert_eq!((ConditionKind::named("filter"), ConditionComparison::named("Is true")), (None, None));
}

/// Covers BREAKPOINT-093: each comparison belongs to the kind in whose list it stands, and a new condition has the first one of its kind.
#[test]
fn comparisons_when_asked_for_a_kind_should_be_those_of_that_kind() {
    for kind in ConditionKind::ALL {
        // Act
        let listed = kind.comparisons();

        // Assert
        assert!(listed.iter().all(|comparison| comparison.kind() == kind), "{kind:?}: {listed:?}");
        assert_eq!(listed.first(), Some(&kind.first_comparison()));
    }
}

/// Covers BREAKPOINT-092: an expression stands above a hit count, and the arguments that are made of the rows say the same again.
#[test]
fn all_of_when_there_are_both_conditions_should_give_the_expression_first() {
    // Arrange
    let expression = BreakpointExpression::new(ExpressionKind::HasChanged, "total".to_owned()).expect("the expression can be used");
    let hit_condition = HitCondition::new(HitComparison::MultipleOf, 3).expect("the count can be used");
    let settings = BreakpointSettings { expression: Some(expression), hit_condition: Some(hit_condition), ..BreakpointSettings::default() };

    // Act
    let rows = ConditionRow::all_of(&settings);
    let arguments = ConditionRow::add_to(&rows, CommandArguments::default());

    // Assert
    let said: Vec<(ConditionKind, ConditionComparison, &str)> = rows.iter().map(|row| (row.kind, row.comparison, row.text.as_str())).collect();
    assert_eq!(said, [(ConditionKind::Expression, ConditionComparison::HasChanged, "total"), (ConditionKind::HitCount, ConditionComparison::MultipleOf, "3")]);
    assert_eq!(["expression", "when", "hits", "count"].map(|name| arguments.get(name)), [Some("total"), Some("hasChanged"), Some("multiple"), Some("3")]);
    assert_eq!(ConditionRow::all_of(&BreakpointSettings::default()), []);
}

/// Covers BREAKPOINT-092: spaces around a typed number do not make it wrong, and those of an expression are kept.
#[test]
fn add_to_when_a_text_has_spaces_around_it_should_leave_them_out_of_a_number_alone() {
    // Arrange
    let row = |kind: ConditionKind, text: &str| ConditionRow { kind, comparison: kind.first_comparison(), text: text.to_owned() };

    // Act
    let rows = [row(ConditionKind::Expression, " isFull "), row(ConditionKind::HitCount, " 5 ")];
    let arguments = ConditionRow::add_to(&rows, CommandArguments::default());

    // Assert
    assert_eq!((arguments.get("expression"), arguments.get("count")), (Some(" isFull "), Some("5")));
}
