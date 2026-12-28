//! End-to-end tests of the expressions that a user has evaluated in a paused program, with the real debugger and the .NET SDK (specs/debugger/immediate.md).
//! They need what the tests in `real_debugger.rs` need.

use rustide_workspace::{DebugSessionEvent, ExpressionAnswer, PausedFrames};

use crate::real_debugger_variables::PausedProgram;

/// The program of the specification, with a method of its own. It is paused on [`PAUSE_LINE`].
const PROGRAM: &str = "namespace River.Gate;

internal static class Program
{
    private static int Double(int value)
    {
        return value * 2;
    }

    private static int Fail()
    {
        throw new System.FormatException(\"no pears\");
    }

    private static int Main(string[] arguments)
    {
        int depth = 4;
        string name = \"Tamsel\";
        var gates = new System.Collections.Generic.List<int> { 3, 5, 8 };
        System.Console.WriteLine(name + depth + gates.Count + Double(1));
        return 3;
    }
}
";

/// The line of [`PROGRAM`], counted from one, on which it is paused.
const PAUSE_LINE: u32 = 20;

/// Has `expression` evaluated in the newest call of `paused`, and returns what comes of it; `None` when nothing does.
fn evaluate(paused: &mut PausedProgram, expression: &str) -> Option<ExpressionAnswer> {
    let PausedFrames::Listed { frames, .. } = paused.driven.session.frames() else { return None };
    let frame_id = frames.first()?.id;
    paused.driven.events.clear();
    let step = paused.driven.session.evaluate(1, expression.to_owned(), frame_id).ok()?;
    paused.driven.take(step);
    let is_over = |event: &DebugSessionEvent| matches!(event, DebugSessionEvent::ExpressionEvaluated { .. });
    paused.driven.drive_until_happened(is_over);
    paused.driven.events.iter().find_map(|event| if let DebugSessionEvent::ExpressionEvaluated { answer, .. } = event { Some(answer.clone()) } else { None })
}

/// Covers IMMEDIATE-004 and IMMEDIATE-005 with the debugger that Rustide ships, for the inputs of the table of the specification. What it can do has the answer
/// of the table; what it cannot do, assigning and declaring, it refuses in words of its own, and nothing has changed then. A value comes with its members, and
/// an exception that a method throws is its value.
#[test]
fn evaluate_when_a_real_program_is_paused_should_answer_what_the_debugger_can() {
    // Arrange
    let mut paused = PausedProgram::of(PROGRAM, PAUSE_LINE).expect("the program pauses");
    let plain = |text: &str| Some(ExpressionAnswer::Value { text: text.to_owned(), members: Ok(Vec::new()), other_count: 0 });
    let answered = [("depth", "4"), ("name", "\"Tamsel\""), ("Double(depth)", "8"), ("gates.Count", "3"), ("gates[1]", "5")];
    let refused = [("depth = 9", "not implemented"), ("int extra = 5;", "no expression"), ("nothing", "does not exist in the current context")];

    for (expression, value) in answered {
        // Act
        let answer = evaluate(&mut paused, expression);

        // Assert
        assert_eq!(answer, plain(value), "{expression}");
    }
    for (expression, words) in refused {
        let answer = evaluate(&mut paused, expression);
        assert!(matches!(&answer, Some(ExpressionAnswer::Refused { words: told }) if told.contains(words)), "{expression}: {answer:?}");
    }
    let without_a_value = evaluate(&mut paused, "gates.Clear()");
    assert!(matches!(&without_a_value, Some(ExpressionAnswer::Value { text, .. }) if text.contains("no value")), "{without_a_value:?}");
    let list = evaluate(&mut paused, "gates");
    assert_eq!(told_member(list.as_ref(), "Count"), Some(("{System.Collections.Generic.List<int>}", "0")), "{list:?}");
    let thrown = evaluate(&mut paused, "Fail()");
    assert_eq!(told_member(thrown.as_ref(), "Message"), Some(("{System.FormatException}", "\"no pears\"")), "{thrown:?}");
    assert_eq!(evaluate(&mut paused, "depth"), plain("4"));
}

/// Returns the value that `answer` tells, and that of its member `name`.
fn told_member<'answer>(answer: Option<&'answer ExpressionAnswer>, name: &str) -> Option<(&'answer str, &'answer str)> {
    let Some(ExpressionAnswer::Value { text, members: Ok(members), .. }) = answer else { return None };
    members.iter().find(|member| member.name == name).map(|member| (text.as_str(), member.value.as_str()))
}

/// Covers IMMEDIATE-012 (edge case) with the debugger that Rustide ships: an expression that ends the program ends the session, and its evaluation says so.
#[test]
fn evaluate_when_the_expression_ends_a_real_program_should_tell_that_the_session_has_ended() {
    // Arrange
    let mut paused = PausedProgram::of(PROGRAM, PAUSE_LINE).expect("the program pauses");

    // Act
    let answer = evaluate(&mut paused, "System.Environment.Exit(4)");

    // Assert
    assert_eq!(answer, Some(ExpressionAnswer::SessionEnded), "{:?}", paused.driven.session.state());
}

/// Covers DEBUGRUN-151 with the debugger that Rustide ships: texts that would end it are refused by Rustide, and it goes on. What is just inside of the limits
/// it takes itself, whatever it answers.
#[test]
fn evaluate_when_a_text_would_end_the_real_debugger_should_be_refused_and_the_program_stays_paused() {
    // Arrange
    let mut paused = PausedProgram::of(PROGRAM, PAUSE_LINE).expect("the program pauses");
    let nested = |count: usize| format!("{}depth{}", "(".repeat(count), ")".repeat(count));
    let plain = |text: &str| Some(ExpressionAnswer::Value { text: text.to_owned(), members: Ok(Vec::new()), other_count: 0 });
    let refused = ["depth + 😀".to_owned(), "\"\\ud83d\"".to_owned(), "\"a\n😀\"".to_owned(), nested(2_000), "a<".repeat(2_000), "a".repeat(1_000_000)];
    let at_the_limits = ["class A{".repeat(100), "a<".repeat(250), "!".repeat(500), format!("/// {}\ndepth", "<a>".repeat(166))];

    for text in refused {
        // Act
        let answer = evaluate(&mut paused, &text);

        // Assert
        let start: String = text.chars().take(20).collect();
        assert!(matches!(&answer, Some(ExpressionAnswer::Refused { words }) if words.starts_with("Not sent to the debugger")), "{start}: {answer:?}");
    }
    for text in at_the_limits {
        let answer = evaluate(&mut paused, &text);
        assert!(!matches!(&answer, Some(ExpressionAnswer::Refused { words }) if words.starts_with("Not sent to the debugger")), "{answer:?}");
        assert_eq!(evaluate(&mut paused, "depth"), plain("4"));
    }
    assert_eq!(evaluate(&mut paused, &nested(100)), plain("4"));
    assert_eq!(evaluate(&mut paused, "\"😀\""), plain("\"😀\""));
}
