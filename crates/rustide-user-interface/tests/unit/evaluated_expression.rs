//! Unit tests for [`ExpressionEnd`].

use std::collections::HashSet;

use rustide_host_protocol::ExpressionConstruct;
use rustide_text::ByteOffset;
use rustide_workspace::ExpressionFailure;

use super::ExpressionEnd;

/// Every construct that the debugger cannot do.
const CONSTRUCTS: [ExpressionConstruct; 15] = [
    ExpressionConstruct::Lambda,
    ExpressionConstruct::Query,
    ExpressionConstruct::Creation,
    ExpressionConstruct::Await,
    ExpressionConstruct::Pattern,
    ExpressionConstruct::TypeTest,
    ExpressionConstruct::Conversion,
    ExpressionConstruct::Argument,
    ExpressionConstruct::ParameterArray,
    ExpressionConstruct::ReferenceComparison,
    ExpressionConstruct::HiddenMember,
    ExpressionConstruct::Range,
    ExpressionConstruct::Assignment,
    ExpressionConstruct::Declaration,
    ExpressionConstruct::Other,
];

/// Covers EXPREAD-014: each construct has a sentence of its own.
#[test]
fn sentence_when_a_construct_cannot_be_done_should_say_which() {
    // Arrange
    let ends = CONSTRUCTS.map(ExpressionEnd::NotEvaluable);

    // Act
    let sentences: HashSet<String> = ends.iter().filter_map(ExpressionEnd::sentence).collect();

    // Assert
    assert_eq!(sentences.len(), CONSTRUCTS.len());
    assert!(sentences.iter().all(|sentence| sentence.starts_with("The debugger ") && sentence.ends_with('.')), "{sentences:?}");
}

/// Covers EXPREAD-014 and VARIABLES-087: the compiler's words are passed on as they are, a failure says its own, and what ended with the pause says nothing.
#[test]
fn sentence_when_there_is_no_value_should_say_why_unless_nobody_waits_any_more() {
    // Arrange
    let wrong = ExpressionEnd::Wrong {
        message: "The name 'dept' does not exist in the current context".to_owned(),
        code: "CS0103".to_owned(),
        range: ByteOffset::new(0)..ByteOffset::new(4),
        is_in_value: false,
    };
    let forbidden = ExpressionEnd::Forbidden { reason: "This did not run.".to_owned() };
    let told = [ExpressionEnd::NoValue, ExpressionEnd::NeedsLanguageService, ExpressionEnd::SkippedForEffects];

    // Act
    let sentence = wrong.sentence();
    let failed = ExpressionEnd::Failed(ExpressionFailure::TimedOut).sentence();
    let silent = [ExpressionEnd::Withdrawn, ExpressionEnd::RanOn, ExpressionEnd::SessionEnded].map(|end| end.sentence());

    // Assert
    assert_eq!(sentence.as_deref(), Some("The name 'dept' does not exist in the current context"));
    assert_eq!(failed, Some(ExpressionFailure::TimedOut.sentence()));
    assert!(told.iter().all(|end| end.sentence().is_some()));
    assert_eq!((forbidden.sentence().as_deref(), forbidden.has_run()), (Some("This did not run."), false));
    assert_eq!(silent, [None, None, None]);
}
