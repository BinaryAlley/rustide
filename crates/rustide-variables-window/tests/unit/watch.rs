//! Unit tests for what a [`Watch`] shows after an evaluation ended, for the ends that no double of the debugger brings about.

use rustide_host_protocol::ExpressionSymbol;
use rustide_user_interface::{EffectsRule, EvaluatedExpression, ExpressionEnd, ExpressionFacts};
use rustide_workspace::ExpressionFailure;

use crate::{
    node_numbers::NodeNumbers,
    watch::{AskedWatch, MomentChange, Watch, WatchNeed},
};

/// Returns a watch of `basket.Clear()` that was evaluated on request and ended with `end`.
fn ended(end: ExpressionEnd) -> Watch {
    let mut watch = Watch::new(NodeNumbers::default().number(None, "", 0), "basket.Clear()".to_owned(), WatchNeed::Run);
    let facts = ExpressionFacts { symbol: ExpressionSymbol::Method, type_name: Some("int".to_owned()), has_effects: true, can_be_set: false };
    let answer = EvaluatedExpression { number: 1, facts: Some(facts), end };
    watch.take(answer, AskedWatch { rule: EffectsRule::Run, is_present: true, looks_effectful: false });
    watch
}

/// Covers VARIABLES-115: what has run without a value says so, with the type `void`, and is no error.
#[test]
fn take_when_there_is_no_value_should_say_so_with_the_type_void() {
    // Act
    let watch = ended(ExpressionEnd::NoValue);

    // Assert
    let (shown, mark) = (watch.variable(), watch.mark(true, false));
    assert!(shown.value.contains("no value"), "{}", shown.value);
    assert_eq!((shown.type_name.as_str(), mark.is_error, mark.button), ("void", false, None));
}

/// Covers VARIABLES-086 and VARIABLES-087: a failure is an error without a type, with the button.
#[test]
fn take_when_the_debugger_fails_should_show_an_error_with_the_button() {
    // Act
    let watch = ended(ExpressionEnd::Failed(ExpressionFailure::NotEvaluable));

    // Assert
    let mark = watch.mark(true, false);
    assert!(watch.variable().type_name.is_empty() && !watch.variable().value.is_empty());
    assert_eq!((mark.icon, mark.is_error, mark.button.is_some()), ("error", true, true));
}

/// Covers VARIABLES-125: an evaluation that the end of the pause cut off leaves nothing behind, and at the next pause the watch is one that was added before.
#[test]
fn take_when_the_program_ran_on_should_wait_for_the_next_pause() {
    // Act
    let mut watch = ended(ExpressionEnd::RanOn);
    watch.begin_moment(MomentChange::NewPause { is_compared: true }, true);

    // Assert
    assert!(!watch.has_result() && !watch.is_current());
    assert_eq!(watch.need, WatchNeed::Look);
}
