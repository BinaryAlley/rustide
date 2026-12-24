//! Unit tests for [`BreakpointSettings`] and [`would_wait_for_itself`].

use super::would_wait_for_itself;
use crate::{BreakpointAction, BreakpointExpression, BreakpointId, BreakpointMessage, BreakpointSettings, ExpressionKind, HitComparison, HitCondition};

/// Covers BREAKPOINT-052: what makes the program run code is told apart from what does not.
#[test]
fn runs_code_when_there_is_an_expression_or_a_message_should_be_true() {
    // Arrange
    let expression = BreakpointExpression::new(ExpressionKind::HasChanged, "total".to_owned()).expect("the expression is one line");
    let message = BreakpointMessage::new("reached".to_owned()).expect("the message is one line");
    let cases = [
        (BreakpointSettings::default(), false),
        (BreakpointSettings { hit_condition: HitCondition::new(HitComparison::Equal, 2).ok(), ..BreakpointSettings::default() }, false),
        (BreakpointSettings { is_disabled_once_hit: true, waits_for: Some(BreakpointId::new(1)), ..BreakpointSettings::default() }, false),
        (BreakpointSettings { expression: Some(expression), ..BreakpointSettings::default() }, true),
        (BreakpointSettings { action: Some(BreakpointAction { message, should_go_on: true }), ..BreakpointSettings::default() }, true),
    ];

    for (settings, expected) in cases {
        // Act
        let runs_code = settings.runs_code();

        // Assert
        assert_eq!(runs_code, expected, "settings: {settings:?}");
    }
}

/// Covers BREAKPOINT-086.
#[test]
fn would_wait_for_itself_when_the_wait_leads_back_should_be_true() {
    // Arrange: 2 waits for 1, 3 for 2, and 5 and 6 for each other.
    let awaited_by = |id: BreakpointId| {
        [(2, 1), (3, 2), (5, 6), (6, 5)].into_iter().find(|(waiting, _)| *waiting == id.get()).map(|(_, awaited)| BreakpointId::new(awaited))
    };
    let cases = [((1, 1), true), ((1, 3), true), ((3, 1), false), ((1, 5), false), ((4, 3), false)];

    for ((id, awaited), expected) in cases {
        // Act
        let is_circle = would_wait_for_itself(BreakpointId::new(id), BreakpointId::new(awaited), awaited_by);

        // Assert
        assert_eq!(is_circle, expected, "{id} waits for {awaited}");
    }
}
