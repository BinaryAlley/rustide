//! End-to-end tests of the plans by which expressions are evaluated in a paused program, with the real debugger and the .NET SDK
//! (specs/debugger/reading-expressions.md). They need what the tests in `real_debugger.rs` need.

use rustide_debug_adapter::{CallFrameId, EvaluatedValue};
use rustide_host_protocol::{EvaluationPart, EvaluationStep};
use rustide_workspace::{DebugSessionEvent, DebugSessionState, ExpressionAnswer, ExpressionFailure, FinishedPlan, PausedFrames, PlanAnswer};

use crate::real_debugger_variables::PausedProgram;

/// A program with something of each kind that a plan reads or sets. It is paused on [`PAUSE_LINE`].
const PROGRAM: &str = "namespace River.Gate;

internal sealed class Boat
{
    public string Name { get; set; } = \"Tamsel\";
    public Boat? Next { get; set; }
    public int Endless { get { while (true) { } } }
    public string Refuse(string reason) { throw new System.ArgumentException(reason); }
}

internal static class Program
{
    private static int calls = 0;
    private static int Count(int value) { calls++; return value; }
    private static string Show(double value) { return value.ToString(\"R\", System.Globalization.CultureInfo.InvariantCulture); }
    private static string Show(long value) { return \"long \" + value; }
    private static string Show(char value) { return \"char \" + value; }
    private static string Show(string value) { return \"text \" + value.Length; }
    private static string Show(decimal value) { return \"decimal \" + value.ToString(System.Globalization.CultureInfo.InvariantCulture); }
    private static void Main()
    {
        var boat = new Boat { Next = new Boat { Name = \"a\\\"b\\\\\\n\\u0001é\" } };
        Boat? none = null;
        int depth = 4;
        long lowest = long.MinValue;
        double third = 0.1 + depth * 0.05;
        decimal price = -3.50m;
        char letter = '\\'';
        int[,] grid = new int[2, 3];
        int[]? nothing = null;
        System.Exception error = new System.InvalidOperationException(\"kept\");
        System.Console.WriteLine(boat.Name + none + depth + lowest + third + price + letter + grid + nothing + error + Count(0) + calls);
        System.Console.WriteLine(Show(1.5) + Show(1L) + Show('a') + Show(\"a\") + Show(1m));
    }
}
";

/// The line of [`PROGRAM`], counted from one, on which it is paused.
const PAUSE_LINE: u32 = 32;

/// Returns the step that asks for `text`, whose value is no exception.
fn ask(text: &str) -> EvaluationStep {
    EvaluationStep::Ask { parts: vec![EvaluationPart::Text(text.to_owned())], may_be_exception: false }
}

/// Returns the step that asks for `before`, the result of `step` and `)` as one text.
fn call(before: &str, step: EvaluationStep) -> EvaluationStep {
    let parts = vec![EvaluationPart::Text(before.to_owned()), EvaluationPart::Step(step), EvaluationPart::Text(")".to_owned())];
    EvaluationStep::Ask { parts, may_be_exception: false }
}

/// Returns the step with the value `value` of the type `type_name`.
fn constant(value: &str, type_name: &str) -> EvaluationStep {
    EvaluationStep::Constant { value: value.to_owned(), type_name: Some(type_name.to_owned()) }
}

/// Returns the step that is `when_true` or `when_false`.
fn choose(condition: EvaluationStep, when_true: EvaluationStep, when_false: EvaluationStep) -> EvaluationStep {
    EvaluationStep::Choose { condition: Box::new(condition), when_true: Box::new(when_true), when_false: Box::new(when_false) }
}

/// Returns the step that tells whether `text` is `null`.
fn is_null(text: &str) -> EvaluationStep {
    EvaluationStep::IsNull { step: Box::new(ask(text)) }
}

/// Returns the step that tells how long `text` is.
fn length(text: &str) -> EvaluationStep {
    EvaluationStep::Length { step: Box::new(ask(text)) }
}

/// Returns the plan that gives `target` the value of `value`.
fn set(target: &str, value: EvaluationStep) -> EvaluationStep {
    EvaluationStep::Set { target: target.to_owned(), value: Box::new(value) }
}

/// Returns the number of the newest call of `paused`; `None` when its calls are not known.
fn newest_frame(paused: &PausedProgram) -> Option<CallFrameId> {
    let PausedFrames::Listed { frames, .. } = paused.driven.session.frames() else { return None };
    frames.first().map(|frame| frame.id)
}

/// Asks for `plan` in the newest call of `paused` with the number `number`; `None` when the session does not take it.
fn begin(paused: &mut PausedProgram, number: u64, plan: EvaluationStep) -> Option<()> {
    let frame_id = newest_frame(paused)?;
    let step = paused.driven.session.evaluate_plan(number, plan, frame_id).ok()?;
    paused.driven.take(step);
    Some(())
}

/// Has `plan` carried out in the newest call of `paused`, and returns what comes of it; `None` when nothing does.
fn evaluate(paused: &mut PausedProgram, plan: EvaluationStep) -> Option<PlanAnswer> {
    paused.driven.finished_plans.clear();
    begin(paused, 1, plan)?;
    paused.driven.drive(|driven| !driven.finished_plans.is_empty());
    paused.driven.finished_plans.pop().map(|finished| finished.answer)
}

/// Returns the text and the type of the value that `answer` has.
fn told(answer: Option<&PlanAnswer>) -> Option<(&str, &str)> {
    let Some(PlanAnswer::Value(EvaluatedValue { text, type_name, .. })) = answer else { return None };
    Some((text.as_str(), type_name.as_deref().unwrap_or_default()))
}

/// Covers EXPREAD-013 and EXPREAD-003 with the debugger that Rustide ships: each kind of step, and results of every kind that is put into a text, which arrive
/// in the program with the value and the type that they had.
#[test]
fn evaluate_plan_when_a_real_program_is_paused_should_answer_each_kind_of_step() {
    // Arrange
    let mut paused = PausedProgram::of(PROGRAM, PAUSE_LINE).expect("the program pauses");
    // The debugger shows this number as 0.3, so that only its bits tell it from others.
    let bits = EvaluationPart::Step(ask("System.BitConverter.DoubleToInt64Bits(third)"));
    let text = |text: &str| EvaluationPart::Text(text.to_owned());
    let exact_third = EvaluationStep::Ask { parts: vec![text("Show(System.BitConverter.Int64BitsToDouble("), bits, text("))")], may_be_exception: false };
    let cases = [
        ("a text", ask("boat.Name"), ("\"Tamsel\"", "string")),
        ("a constant", constant("5L", "long"), ("5", "long")),
        ("null", is_null("none"), ("true", "bool")),
        ("not null", is_null("boat.Next"), ("false", "bool")),
        ("a length", length("grid"), ("6", "int")),
        ("a long", call("Show(", ask("lowest")), ("\"long -9223372036854775808\"", "string")),
        ("a double", call("Show(", ask("third * 0 + 0.5")), ("\"0.5\"", "string")),
        ("a double by its bits", exact_third, ("\"0.30000000000000004\"", "string")),
        ("a constant double", call("Show(", constant("2.5", "double")), ("\"2.5\"", "string")),
        ("a decimal", call("Show(", ask("price")), ("\"decimal -3.50\"", "string")),
        ("a character", call("Show(", ask("letter")), ("\"char '\"", "string")),
        ("a text with escapes", call("Show(", ask("boat.Next.Name")), ("\"text 7\"", "string")),
        ("a side", choose(is_null("none"), constant("-1", "int"), ask("none.Name")), ("-1", "int")),
        (
            "an exception that is a value",
            EvaluationStep::Ask { parts: vec![EvaluationPart::Text("error".to_owned())], may_be_exception: true },
            ("{System.InvalidOperationException}", "System.InvalidOperationException"),
        ),
    ];

    for (case, plan, expected) in cases {
        // Act
        let answer = evaluate(&mut paused, plan);

        // Assert
        assert_eq!(told(answer.as_ref()), Some(expected), "{case}: {answer:?}");
    }
}

/// Covers EXPREAD-003 with the debugger that Rustide ships: the side that is not chosen does not run, which a method that counts its calls shows.
#[test]
fn evaluate_plan_when_a_real_program_has_two_sides_should_run_only_the_chosen_one() {
    // Arrange
    let mut paused = PausedProgram::of(PROGRAM, PAUSE_LINE).expect("the program pauses");

    // Act
    let chosen = evaluate(&mut paused, choose(ask("depth == 4"), ask("depth"), ask("Count(7)")));
    let calls_before = evaluate(&mut paused, ask("calls"));
    let other = evaluate(&mut paused, choose(ask("depth == 5"), ask("depth"), ask("Count(7)")));
    let calls_after = evaluate(&mut paused, ask("calls"));

    // Assert
    let answers = [chosen, calls_before, other, calls_after];
    assert_eq!(answers.each_ref().map(|answer| told(answer.as_ref())), [("4", "int"), ("0", "int"), ("7", "int"), ("1", "int")].map(Some), "{answers:?}");
}

/// Covers EXPREAD-013 and VARIABLES-092 with the debugger that Rustide ships: a variable, a property, an element and an object are set, and what is told is
/// what the program has then. What cannot be set says so.
#[test]
fn evaluate_plan_when_something_of_a_real_program_is_set_should_tell_what_it_has_then() {
    // Arrange
    let mut paused = PausedProgram::of(PROGRAM, PAUSE_LINE).expect("the program pauses");
    let cases = [
        (set("depth", ask("depth + 5")), "depth", "9"),
        (set("boat.Name", constant("\"Ibar\"", "string")), "boat.Name", "\"Ibar\""),
        (set("grid[1, 2]", length("grid")), "grid[1, 2]", "6"),
        (set("none", ask("boat")), "none.Name", "\"Ibar\""),
    ];

    for (plan, expression, expected) in cases {
        // Act
        let answer = evaluate(&mut paused, plan);
        let read = evaluate(&mut paused, ask(expression));

        // Assert
        assert!(matches!(answer, Some(PlanAnswer::Value(_))), "{expression}: {answer:?}");
        assert_eq!(told(read.as_ref()).map(|(text, _)| text), Some(expected), "{expression}: {answer:?}");
    }
    let refused = evaluate(&mut paused, set("depth", ask("wombat")));
    let Some(PlanAnswer::Failed(failure)) = &refused else { panic!("{refused:?}") };
    assert!(!failure.sentence().contains("0x") && !failure.sentence().is_empty(), "{failure:?}");
    assert_eq!(told(evaluate(&mut paused, ask("depth")).as_ref()), Some(("9", "int")));
}

/// Covers EXPREAD-013, EXPREAD-014, VARIABLES-087 and VARIABLES-115 with the debugger that Rustide ships: what goes wrong is told as what it is, and none of
/// the debugger's codes among it. The next plan runs all the same.
#[test]
fn evaluate_plan_when_something_goes_wrong_in_a_real_program_should_say_what() {
    // Arrange
    let mut paused = PausedProgram::of(PROGRAM, PAUSE_LINE).expect("the program pauses");
    let threw = |type_name: &str, message: Option<&str>| ExpressionFailure::Threw { type_name: type_name.to_owned(), message: message.map(str::to_owned) };
    let cases = [
        ("a thrown exception", ask("boat.Refuse(\"no \\\"pears\\\"\")"), threw("System.ArgumentException", Some("no \"pears\""))),
        ("one in a step", call("Show(", ask("boat.Refuse(\"pears\")")), threw("System.ArgumentException", Some("pears"))),
        ("the length of null", length("nothing"), threw("System.NullReferenceException", None)),
        ("an object as a literal", call("Show(", ask("boat")), ExpressionFailure::NotEvaluable),
        ("a number that is shown rounded", call("Show(", ask("third")), ExpressionFailure::NotEvaluable),
        ("what the debugger has not", ask("(long)depth"), ExpressionFailure::NotEvaluable),
        ("an unknown name", ask("wombat"), ExpressionFailure::NotReadable),
        ("a property that never ends", ask("boat.Endless"), ExpressionFailure::TimedOut),
    ];

    for (case, plan, expected) in cases {
        // Act
        let answer = evaluate(&mut paused, plan);

        // Assert
        assert_eq!(answer, Some(PlanAnswer::Failed(expected)), "{case}");
    }
    assert_eq!(evaluate(&mut paused, ask("System.GC.Collect()")), Some(PlanAnswer::NoValue));
    assert_eq!(told(evaluate(&mut paused, ask("depth")).as_ref()), Some(("4", "int")));
}

/// Covers EXPREAD-013 with the debugger that Rustide ships: plans and the user's expression run in the order in which they were asked for, and when the program
/// goes on, each that is left ends once.
#[test]
fn evaluate_plan_when_several_wait_in_a_real_program_should_run_them_in_order_and_end_each_once() {
    // Arrange
    let mut paused = PausedProgram::of(PROGRAM, PAUSE_LINE).expect("the program pauses");
    let frame_id = newest_frame(&paused).expect("the program has a call");

    // Act
    begin(&mut paused, 1, ask("Count(1)")).expect("the program is paused");
    begin(&mut paused, 2, ask("calls")).expect("the program is paused");
    let typed = paused.driven.session.evaluate(7, "Count(2)".to_owned(), frame_id).expect("the program is paused");
    paused.driven.take(typed);
    begin(&mut paused, 3, ask("calls")).expect("the program is paused");
    paused.driven.drive(|driven| driven.finished_plans.len() == 3);
    let in_order: Vec<_> = paused.driven.finished_plans.drain(..).map(|finished| told(Some(&finished.answer)).map(|(text, _)| text.to_owned())).collect();
    begin(&mut paused, 4, ask("depth")).expect("the program is paused");
    begin(&mut paused, 5, ask("depth")).expect("the program is paused");
    let resumed = paused.driven.session.resume().expect("a paused program can run on");
    paused.driven.take(resumed);
    paused.driven.drive_until(|session| matches!(session.state(), DebugSessionState::Ended(_)));
    // Assert
    assert_eq!(in_order, ["1", "1", "2"].map(|text| Some(text.to_owned())));
    assert_eq!(paused.driven.finished_plans, [4, 5].map(|number| FinishedPlan { number, answer: PlanAnswer::RanOn }));
    let is_typed = |event: &DebugSessionEvent| matches!(event, DebugSessionEvent::ExpressionEvaluated { number: 7, answer: ExpressionAnswer::Value { text, .. } } if text == "2");
    assert_eq!(paused.driven.events.iter().filter(|event| is_typed(event)).count(), 1, "{:?}", paused.driven.events);
}

/// A program with values of the types that C# has no literal for, or whose digits the debugger rounds. It is paused on [`VALUES_LINE`].
const VALUES: &str = "namespace River.Gate;

internal enum Load { Empty, Half = 5, Full = -7 }

internal static class Program
{
    private static string Show(float value) { return \"float \" + value.ToString(\"R\", System.Globalization.CultureInfo.InvariantCulture); }
    private static string Show(double value) { return \"double \" + value.ToString(\"R\", System.Globalization.CultureInfo.InvariantCulture); }
    private static string Show(byte value) { return \"byte \" + value; } private static string Show(int value) { return \"int \" + value; }
    private static string Show(sbyte value) { return \"sbyte \" + value; }
    private static string Show(short value) { return \"short \" + value; }
    private static string Show(ushort value) { return \"ushort \" + value; }
    private static void Main()
    {
        int lowest = int.MinValue; float light = -0.1f;
        double tenth = 0.1;
        float zero = -0f;
        double none = -0.0;
        byte small = 200;
        sbyte smallest = -100;
        short low = -3;
        ushort high = 65000;
        Load load = Load.Full;
        System.Console.WriteLine(Show(light) + Show(tenth) + Show(zero) + Show(none) + Show(small) + Show(smallest) + Show(low) + Show(high) + load + Show(lowest));
    }
}
";

/// The line of [`VALUES`], counted from one, on which it is paused.
const VALUES_LINE: u32 = 24;

/// Covers EXPREAD-003 and EXPREAD-020 with the debugger that Rustide ships: a number without a literal arrives exactly when it is written as its bits, or as a
/// wider number, and turned back in the text.
#[test]
fn evaluate_plan_when_a_real_value_has_no_literal_should_hand_it_over_exactly() {
    // Arrange
    let mut paused = PausedProgram::of(VALUES, VALUES_LINE).expect("the program pauses");
    let text = |text: &str| EvaluationPart::Text(text.to_owned());
    let around = |before: &str, step: &str, behind: &str| EvaluationStep::Ask {
        parts: vec![text(before), EvaluationPart::Step(ask(step)), text(behind)],
        may_be_exception: false,
    };
    let back = |type_name: &str| format!("Show(System.{type_name}.CreateTruncating<int>(");
    let cases = [
        ("float", around("Show(System.BitConverter.UInt32BitsToSingle(", "System.BitConverter.SingleToUInt32Bits(light)", "))"), "\"float -0.1\""),
        ("double", around("Show(System.BitConverter.Int64BitsToDouble(", "System.BitConverter.DoubleToInt64Bits(tenth)", "))"), "\"double 0.1\""),
        ("float zero", around("Show(System.BitConverter.UInt32BitsToSingle(", "System.BitConverter.SingleToUInt32Bits(zero)", "))"), "\"float -0\""),
        ("double zero", around("Show(System.BitConverter.Int64BitsToDouble(", "System.BitConverter.DoubleToInt64Bits(none)", "))"), "\"double -0\""),
        ("constant zero", around("Show(System.BitConverter.Int64BitsToDouble(", "System.BitConverter.DoubleToInt64Bits(-0.0)", "))"), "\"double -0\""),
        ("byte", around(&back("Byte"), "small + 0", "))"), "\"byte 200\""),
        ("sbyte", around(&back("SByte"), "smallest + 0", "))"), "\"sbyte -100\""),
        ("short", around(&back("Int16"), "low + 0", "))"), "\"short -3\""),
        ("ushort", around(&back("UInt16"), "high + 0", "))"), "\"ushort 65000\""),
        ("lowest int in a sum", around("", "lowest", " + 1"), "-2147483647"),
        ("lowest int as an argument", around("Show(", "lowest", ")"), "\"int -2147483648\""),
        ("enum number", around("System.Runtime.CompilerServices.Unsafe.BitCast<int, River.Gate.Load>(", "load.value__", ").value__"), "-7"),
        ("enum text", around("System.Runtime.CompilerServices.Unsafe.BitCast<int, River.Gate.Load>(", "load.value__", ").ToString()"), "\"Full\""),
    ];

    for (case, plan, expected) in cases {
        // Act
        let answer = evaluate(&mut paused, plan);

        // Assert
        assert_eq!(told(answer.as_ref()).map(|(shown, _)| shown), Some(expected), "{case}: {answer:?}");
    }
}
