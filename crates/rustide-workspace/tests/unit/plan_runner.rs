//! Unit tests for [`PlanRunner`] with answers that the tests make up (specs/debugger/reading-expressions.md, EXPREAD-013).

use std::{collections::VecDeque, time::Duration};

use rustide_debug_adapter::{AdapterRequest, AdapterResponse, CallFrameId, DebugAdapterError, DebuggedVariable, EvaluatedValue, VariableSetId};
use rustide_host_protocol::{EvaluationPart, EvaluationStep};

use crate::{
    ExpressionFailure, PlanAnswer,
    plan_runner::{PlanProgress, PlanRunner},
};

/// The frame in which the plans of these tests are carried out.
const FRAME: CallFrameId = CallFrameId::new(3);

/// What the debugger answers to one request.
struct Answered(Result<AdapterResponse, DebugAdapterError>);

/// Returns the step that asks for `text`, whose value is no exception.
fn ask(text: &str) -> EvaluationStep {
    EvaluationStep::Ask { parts: vec![EvaluationPart::Text(text.to_owned())], may_be_exception: false }
}

/// Returns the step that asks for `before`, the result of `step` and `behind` as one text.
fn ask_around(before: &str, step: EvaluationStep, behind: &str) -> EvaluationStep {
    let parts = vec![EvaluationPart::Text(before.to_owned()), EvaluationPart::Step(step), EvaluationPart::Text(behind.to_owned())];
    EvaluationStep::Ask { parts, may_be_exception: false }
}

/// Returns the step with the value `value`.
fn constant(value: &str, type_name: Option<&str>) -> EvaluationStep {
    EvaluationStep::Constant { value: value.to_owned(), type_name: type_name.map(str::to_owned) }
}

/// Returns the step that is `when_true` or `when_false`.
fn choose(condition: EvaluationStep, when_true: EvaluationStep, when_false: EvaluationStep) -> EvaluationStep {
    EvaluationStep::Choose { condition: Box::new(condition), when_true: Box::new(when_true), when_false: Box::new(when_false) }
}

/// Returns the step that tells whether `step` is `null`.
fn is_null(step: EvaluationStep) -> EvaluationStep {
    EvaluationStep::IsNull { step: Box::new(step) }
}

/// Returns the step that tells how long `step` is.
fn length(step: EvaluationStep) -> EvaluationStep {
    EvaluationStep::Length { step: Box::new(step) }
}

/// Returns the value `text` of the type `type_name` without members.
fn plain(text: &str, type_name: &str) -> EvaluatedValue {
    EvaluatedValue { text: text.to_owned(), type_name: Some(type_name.to_owned()), members: None, named_count: None }
}

/// Returns an object of the type `type_name` with `count` members.
fn object(type_name: &str, count: u64) -> EvaluatedValue {
    EvaluatedValue { members: VariableSetId::from_reference(7), named_count: Some(count), ..plain(&format!("{{{type_name}}}"), type_name) }
}

/// Returns the answer of the debugger that is `value`.
fn value(value: EvaluatedValue) -> Answered {
    Answered(Ok(AdapterResponse::Value(value)))
}

/// Returns the answer of the debugger that refuses with `words`.
fn refused(words: &str) -> Answered {
    Answered(Err(DebugAdapterError::RequestRefused { command: "evaluate".to_owned(), message: words.to_owned() }))
}

/// Returns the answer that lists members, each with its name, its value and its type.
fn members(told: &[(&str, &str, &str)]) -> Answered {
    let member = |(name, text, type_name): &(&str, &str, &str)| DebuggedVariable {
        name: (*name).to_owned(),
        value: (*text).to_owned(),
        type_name: (*type_name).to_owned(),
        evaluate_name: String::new(),
        members: None,
        named_count: None,
    };
    Answered(Ok(AdapterResponse::Variables(told.iter().map(member).collect())))
}

/// Returns the last members of an exception with the message `message`, as the pinned debugger lists them.
fn exception_members(message: &str) -> Answered {
    members(&[
        ("Message", message, "string"),
        ("InnerException", "null", "System.Exception"),
        ("HResult", "-2146233088", "int"),
        ("StackTrace", "null", "string"),
        ("Static members", "", ""),
    ])
}

/// Runs `plan` with `answers`, and returns what was asked, in short, and what came of it; `None` in its place when the plan asked more than there are answers.
fn run(plan: EvaluationStep, answers: Vec<Answered>) -> (Vec<String>, Option<PlanAnswer>) {
    let mut runner = PlanRunner::new(plan, FRAME);
    let (mut answers, mut asked) = (VecDeque::from(answers), Vec::new());
    let mut progress = runner.start();
    loop {
        match progress {
            PlanProgress::Done(answer) => return (asked, Some(answer)),
            PlanProgress::Asks(request) => asked.push(if let AdapterRequest::Variables { set, first, count } = request {
                format!("members {} from {first}, {count}", set.get())
            } else if let AdapterRequest::SetExpression { expression, value, frame_id: FRAME } = request {
                format!("{expression} := {value}")
            } else if let AdapterRequest::Evaluate { expression, frame_id: FRAME, .. } = request {
                expression
            } else {
                format!("{request:?}")
            }),
        }
        let Some(Answered(answer)) = answers.pop_front() else { return (asked, None) };
        progress = runner.take(answer, Duration::ZERO);
    }
}

/// Returns the answer that is the value `text` of the type `type_name`.
fn told(text: &str, type_name: &str) -> PlanAnswer {
    PlanAnswer::Value(plain(text, type_name))
}

#[test]
fn start_when_the_plan_asks_one_text_should_hand_on_the_value() {
    // Arrange
    let item = object("Shop.App.Item", 2);

    // Act
    let (asked, answer) = run(ask("cart.First"), vec![value(item.clone())]);

    // Assert
    assert_eq!((asked, answer), (vec!["cart.First".to_owned()], Some(PlanAnswer::Value(item))));
}

#[test]
fn start_when_results_stand_in_a_text_should_put_them_there_as_literals() {
    // Arrange
    let cases = [
        (plain("-4", "long"), "Max((-4L), 1)"),
        (plain("120 'x'", "char"), "Max('\\u0078', 1)"),
        (plain("\"a\\\"b\"", "string"), "Max(\"a\\\"b\", 1)"),
        (plain("null", "string"), "Max(null, 1)"),
        (plain("true", "bool"), "Max(true, 1)"),
    ];

    for (result, expected) in cases {
        // Act
        let (asked, answer) = run(ask_around("Max(", ask("inner"), ", 1)"), vec![value(result), value(plain("9", "int"))]);

        // Assert
        assert_eq!((asked, answer), (vec!["inner".to_owned(), expected.to_owned()], Some(told("9", "int"))));
    }
}

#[test]
fn start_when_a_constant_stands_in_a_text_should_ask_nothing_for_it() {
    // Act
    let (asked, answer) = run(ask_around("total - ", constant("-5L", Some("long")), ""), vec![value(plain("9", "long"))]);

    // Assert
    assert_eq!((asked, answer), (vec!["total - (-5L)".to_owned()], Some(told("9", "long"))));
}

#[test]
fn start_when_the_plan_is_a_constant_should_ask_nothing() {
    // Arrange
    let cases = [
        (constant("5L", Some("long")), Some(told("5", "long"))),
        (constant("null", None), Some(PlanAnswer::Value(EvaluatedValue { type_name: None, ..plain("null", "") }))),
    ];

    for (plan, expected) in cases {
        // Act
        let outcome = run(plan, Vec::new());

        // Assert
        assert_eq!(outcome, (Vec::new(), expected));
    }
}

#[test]
fn start_when_something_is_looked_at_for_null_should_tell_a_truth_value() {
    // Arrange
    let cases = [
        (plain("null", "Shop.App.Item"), "true"),
        (plain("\"null\"", "string"), "false"),
        (plain("\"\"", "string"), "false"),
        (object("Shop.App.Item", 2), "false"),
    ];

    for (result, expected) in cases {
        // Act
        let (_, answer) = run(is_null(ask("item")), vec![value(result)]);

        // Assert
        assert_eq!(answer, Some(told(expected, "bool")));
    }
}

#[test]
fn start_when_a_length_is_wanted_should_read_it_from_the_value() {
    // Arrange
    let null_reference = ExpressionFailure::Threw { type_name: "System.NullReferenceException".to_owned(), message: None };
    let cases = [
        (object("int[4]", 4), Some(told("4", "int"))),
        (plain("null", "int[]"), Some(PlanAnswer::Failed(null_reference))),
        (object("Shop.App.Item", 2), Some(PlanAnswer::Failed(ExpressionFailure::NotEvaluable))),
        (plain("\"[4]\"", "string"), Some(PlanAnswer::Failed(ExpressionFailure::NotEvaluable))),
    ];

    for (result, expected) in cases {
        // Act
        let outcome = run(length(ask("numbers")), vec![value(result)]);

        // Assert
        assert_eq!(outcome, (vec!["numbers".to_owned()], expected));
    }
}

/// Covers EXPREAD-003: what C# skips is never asked.
#[test]
fn start_when_one_of_two_steps_is_chosen_should_ask_only_that_one() {
    // Arrange
    let plan = || choose(ask("isOpen"), ask("Open()"), ask("Close()"));

    for (condition, chosen) in [("true", "Open()"), ("false", "Close()")] {
        // Act
        let (asked, answer) = run(plan(), vec![value(plain(condition, "bool")), value(plain("1", "int"))]);

        // Assert
        assert_eq!((asked, answer), (vec!["isOpen".to_owned(), chosen.to_owned()], Some(told("1", "int"))));
    }
}

#[test]
fn start_when_the_condition_is_no_truth_value_should_ask_no_side() {
    // Arrange
    let plan = || choose(ask("isOpen"), ask("Open()"), ask("Close()"));

    for result in [plain("1", "int"), plain("null", "bool?"), plain("\"true\"", "string"), object("Shop.App.Item", 2)] {
        // Act
        let (asked, answer) = run(plan(), vec![value(result)]);

        // Assert
        assert_eq!((asked.len(), answer), (1, Some(PlanAnswer::Failed(ExpressionFailure::NotEvaluable))));
    }
}

/// Covers EXPREAD-013: the text of an `ask` goes to the debugger as the new value, any other step runs first. What the row shows is what is read afterwards.
#[test]
fn start_when_something_is_set_should_set_it_and_read_it_again() {
    // Arrange
    let set = |new_value| EvaluationStep::Set { target: "cart.Owner".to_owned(), value: Box::new(new_value) };
    let done = || Answered(Ok(AdapterResponse::Done));
    let after = || value(plain("\"Ada\"", "string"));
    let cases = [
        (set(ask("other")), vec![done(), after()], vec!["cart.Owner := other", "cart.Owner"]),
        (
            set(ask_around("Name(", length(ask("all")), ")")),
            vec![value(object("int[4]", 4)), done(), after()],
            vec!["all", "cart.Owner := Name(4)", "cart.Owner"],
        ),
        (set(constant("-5", Some("int"))), vec![done(), after()], vec!["cart.Owner := (-5)", "cart.Owner"]),
        (
            set(choose(ask("isOpen"), ask("a"), ask("b"))),
            vec![value(plain("true", "bool")), value(plain("\"x\"", "string")), done(), after()],
            vec!["isOpen", "a", "cart.Owner := \"x\"", "cart.Owner"],
        ),
    ];

    for (plan, answers, expected) in cases {
        // Act
        let (asked, answer) = run(plan, answers);

        // Assert
        assert_eq!((asked, answer), (expected.into_iter().map(str::to_owned).collect(), Some(told("\"Ada\"", "string"))));
    }
}

/// Covers VARIABLES-092: a value that the debugger does not take is told in our own words, and nothing is read again as if it had been set.
#[test]
fn take_when_the_debugger_does_not_set_the_value_should_say_so() {
    // Arrange
    let plan = || EvaluationStep::Set { target: "total".to_owned(), value: Box::new(ask("\"a\"")) };
    let cases = [
        ("", ExpressionFailure::NotSet),
        ("error: 0x80070057", ExpressionFailure::NotSet),
        ("error: 'total' cannot be assigned to", ExpressionFailure::NotSet),
        ("Evaluation timed out.", ExpressionFailure::TimedOut),
    ];

    for (words, expected) in cases {
        // Act
        let (asked, answer) = run(plan(), vec![refused(words)]);

        // Assert
        assert_eq!((asked.len(), answer), (1, Some(PlanAnswer::Failed(expected))), "{words}");
    }
}

/// Covers EXPREAD-013: the debugger tells an exception that was thrown as a success. The members at the end of the value show what it is, and only these are
/// asked for, so that no property of the program runs for it.
#[test]
fn take_when_the_value_is_an_exception_that_was_thrown_should_fail_with_its_type_and_message() {
    // Arrange
    let threw = || value(object("Shop.App.Failure", 28));
    let failure = |message: Option<&str>| {
        Some(PlanAnswer::Failed(ExpressionFailure::Threw { type_name: "Shop.App.Failure".to_owned(), message: message.map(str::to_owned) }))
    };
    let window = "members 7 from 18, 10".to_owned();
    let cases = [
        (ask("Fail()"), exception_members("\"no\\n\\\"pears\\\"\""), failure(Some("no\n\"pears\""))),
        (is_null(ask("Fail()")), exception_members("null"), failure(None)),
        (ask_around("Double(", ask("Fail()"), ")"), exception_members("<error>"), failure(None)),
    ];

    for (plan, listed, expected) in cases {
        // Act
        let (asked, answer) = run(plan, vec![threw(), listed]);

        // Assert
        assert_eq!((asked, answer), (vec!["Fail()".to_owned(), window.clone()], expected));
    }
}

#[test]
fn take_when_the_members_of_an_exception_cannot_be_read_should_not_take_it_for_a_value() {
    // Arrange
    let too_long = || Answered(Err(DebugAdapterError::MessageTooLarge { length: 17_000_000, maximum: 16_777_216 }));
    let named_so = object("System.FormatException", 26);
    let other = object("Shop.App.Large", 40);

    // Act
    let (_, of_an_exception) = run(ask("Fail()"), vec![value(named_so), too_long()]);
    let (_, of_another) = run(ask("Make()"), vec![value(other), too_long()]);

    // Assert
    let threw = ExpressionFailure::Threw { type_name: "System.FormatException".to_owned(), message: None };
    assert_eq!(of_an_exception, Some(PlanAnswer::Failed(threw)));
    assert!(matches!(of_another, Some(PlanAnswer::Failed(ExpressionFailure::Unshowable { .. }))), "{of_another:?}");
}

#[test]
fn take_when_a_value_only_has_many_members_should_be_that_value() {
    // Arrange
    let large = object("Shop.App.Large", 40);
    let listed = members(&[("Message", "\"hello\"", "string"), ("HResult", "\"3\"", "string"), ("StackTrace", "null", "string")]);

    // Act
    let (asked, answer) = run(ask("large"), vec![value(large.clone()), listed]);

    // Assert
    assert_eq!((asked.len(), answer), (2, Some(PlanAnswer::Value(large))));
}

/// Covers EXPREAD-013: when the value can rightly be an exception, it is the value. The elements of a long array are not looked at either.
#[test]
fn take_when_the_value_cannot_be_a_thrown_exception_should_look_at_no_members() {
    // Arrange
    let rightly = EvaluationStep::Ask { parts: vec![EvaluationPart::Text("error".to_owned())], may_be_exception: true };
    let cases = [(rightly, object("Shop.App.Failure", 28)), (ask("numbers"), object("int[250]", 250)), (ask("item"), object("Shop.App.Item", 5))];

    for (plan, result) in cases {
        // Act
        let (asked, answer) = run(plan, vec![value(result.clone())]);

        // Assert
        assert_eq!((asked.len(), answer), (1, Some(PlanAnswer::Value(result))));
    }
}

/// Covers VARIABLES-115: a call without a result has run and has no value, which nothing else can go on with.
#[test]
fn take_when_a_call_has_no_result_should_say_so_and_give_nothing_to_another_step() {
    // Arrange
    let nothing = || value(plain("Expression has been evaluated and has no value", "void"));

    // Act
    let answers = [run(ask("Clear()"), vec![nothing()]).1, run(is_null(ask("Clear()")), vec![nothing()]).1];

    // Assert
    assert_eq!(answers, [Some(PlanAnswer::NoValue), Some(PlanAnswer::Failed(ExpressionFailure::NotEvaluable))]);
}

#[test]
fn take_when_the_answer_is_no_value_should_fail_and_ask_nothing_more() {
    // Arrange
    let cases = [
        ("a refusal", refused("error: 0x80004005"), ExpressionFailure::NotEvaluable),
        ("something else", members(&[]), ExpressionFailure::NotEvaluable),
        ("an object for a literal", value(object("Shop.App.Item", 2)), ExpressionFailure::NotEvaluable),
        ("a wrong type", value(plain("abc", "int")), ExpressionFailure::NotEvaluable),
        ("a very long text", value(plain(&format!("\"{}\"", "a".repeat(2_000_000)), "string")), ExpressionFailure::NotEvaluable),
    ];

    for (case, answer, expected) in cases {
        // Act
        let (asked, outcome) = run(ask_around("Double(", ask("inner"), ")"), vec![answer]);

        // Assert
        assert_eq!((asked.len(), outcome), (1, Some(PlanAnswer::Failed(expected))), "{case}");
    }
}

/// Many texts that are each short enough do not make one that is as long as all of them.
#[test]
fn start_when_the_results_make_a_very_long_text_should_give_up_before_all_of_them_were_asked_for() {
    // Arrange
    let parts = (0..499).map(|_| EvaluationPart::Step(ask("text"))).collect();
    let answers = (0..499).map(|_| value(plain(&format!("\"{}\"", "a".repeat(60_000)), "string"))).collect();

    // Act
    let (asked, answer) = run(EvaluationStep::Ask { parts, may_be_exception: false }, answers);

    // Assert
    assert_eq!(answer, Some(PlanAnswer::Failed(ExpressionFailure::NotEvaluable)));
    assert!(asked.len() < 20, "{} were asked for", asked.len());
}

#[test]
fn start_when_the_plan_is_deep_should_run_it_to_its_end() {
    // Arrange
    let depth = 1_000;
    let plan = (0..depth).fold(ask("isOpen"), |inner, _| choose(inner, constant("true", Some("bool")), ask("Close()")));

    // Act
    let outcome = run(plan, vec![value(plain("true", "bool"))]);

    // Assert
    assert_eq!(outcome, (vec!["isOpen".to_owned()], Some(told("true", "bool"))));
}

#[test]
fn start_when_something_is_set_below_the_root_should_set_nothing() {
    // Arrange
    let set = EvaluationStep::Set { target: "total".to_owned(), value: Box::new(constant("5", Some("int"))) };

    // Act
    let outcome = run(is_null(set), Vec::new());

    // Assert
    assert_eq!(outcome, (Vec::new(), Some(PlanAnswer::Failed(ExpressionFailure::NotEvaluable))));
}
