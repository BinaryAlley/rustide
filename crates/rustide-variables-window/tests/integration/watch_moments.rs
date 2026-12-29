//! Integration tests for the moment and the call that watches are evaluated in (VARIABLES-087, VARIABLES-115, VARIABLES-126, VARIABLES-138, EXPREAD-005,
//! EXPREAD-010, EXPREAD-027).

use std::sync::Arc;

use rustide_commands::CommandOutcome;
use rustide_host_protocol::ReadExpressionOutcome;
use rustide_user_interface::{ExpressionReaders, PlainSyntax, fixtures::FakeExpressionReader};
use serde_json::json;

use crate::{
    value_shell::{CART, ValueShell},
    variables_shell::{AUTOS, VariablesShell, frame, plain, text_in},
    watch_shell::{SECOND_WATCH, WATCH, WatchShell, count_of, evaluated},
};

/// Covers VARIABLES-087 and VARIABLES-115: a call that is added while the program is paused is evaluated once, also when the debugger has not
/// listed the calls yet.
#[test]
fn add_when_the_calls_are_not_listed_yet_should_evaluate_the_call_once() {
    // Arrange
    let watched = WatchShell::new().expect("the shell can be set up");
    watched.knows_call("basket.Take()", &["1"]);
    watched.shell.fake_adapter.hold_next_frames(json!({"stackFrames": [frame(1, "Add")], "totalFrames": 1}));
    let program = watched.shell.begin().expect("the program runs");
    program.pause("breakpoint");
    let is_paused = watched.shell.wait_until(|waiting| waiting.state("debug.session").get("state") == Some(&json!("paused")));

    // Act
    let added = watched.shell.run("watch.add", &[("expression", "basket.Take()"), ("window", "watch-1")]);
    program.answer_late();
    watched.shell.wait_until(|waiting| waiting.is_settled() && !text_in(&watched.row("basket.Take()"), "value").is_empty());
    watched.settle();

    // Assert
    assert!(is_paused, "the program is paused: {added:?}");
    assert_eq!((watched.value_of("basket.Take()"), count_of(&program, "basket.Take()")), (("1".to_owned(), false), 1));
}

/// Covers EXPREAD-005 and EXPREAD-010: an expression is read as if it stood before the current statement. The debugger tells its line in the text that the
/// file had at the pause, so after a line was typed above, the statement is one line further down in the text that the language service has.
#[test]
fn add_when_a_line_was_typed_above_the_statement_should_read_it_at_the_statement() {
    // Arrange
    let paused = ValueShell::paused_with(vec![plain("count", "4", "int")]).expect("the program is paused");
    let reader = FakeExpressionReader::default();
    let registered = reader.clone();
    paused.shell.context.update(|app| ExpressionReaders::register(app, Arc::new(registered)));
    let read = ReadExpressionOutcome::UnknownPlace {};
    for expression in ["before", "after"] {
        reader.set_answer(expression, Ok(read.clone()));
    }
    let shown_when = |expression: &'static str| move |waiting: &VariablesShell| waiting.names(WATCH).iter().any(|name| name == expression);
    reader.set_version(Some(1));
    paused.shell.run("view.watch-1", &[]);
    paused.shell.run("watch.add", &[("expression", "before"), ("window", "watch-1")]);
    paused.shell.wait_until(shown_when("before"));

    // Act
    paused.shell.run("editor.set-selection", &[("anchor", "0"), ("head", "0")]);
    paused.shell.run("editor.insert-text", &[("text", "// new\n")]);
    reader.set_version(Some(2));
    paused.shell.run("watch.add", &[("expression", "after"), ("window", "watch-1")]);
    paused.shell.wait_until(shown_when("after"));

    // Assert
    let asked = reader.asked();
    let line_of = |expression: &str| asked.iter().rev().find(|asked| asked.expression == expression).map(|asked| (asked.version, asked.line));
    let before = line_of("before");
    assert!(before.is_some(), "{asked:?}");
    assert_eq!(line_of("after"), before.map(|(_, line)| (Some(2), line + 1)));
}

/// Covers VARIABLES-126: what the user asked for goes before what is evaluated by itself, also when its window is hidden.
#[test]
fn evaluate_when_others_wait_should_go_first() {
    // Arrange
    let (watched, program) = WatchShell::paused().expect("the program is paused");
    for name in ["first", "second", "third"] {
        watched.knows_variable(name, &["1"]);
        watched.add(name);
    }
    watched.knows_call("basket.Take()", &["1"]);
    watched.shell.run("watch.add", &[("expression", "basket.Take()"), ("window", "watch-2")]);
    watched.settle();
    let hidden = watched.shell.rows(SECOND_WATCH).first().map_or_default(|row| text_in(row, "id"));
    watched.shell.fake_adapter.hold_next_value("first", "2");
    let before = evaluated(&program).len();
    watched.shell.pause(&program).expect("the program pauses again");
    let is_held = watched.shell.wait_until(|_| evaluated(&program).len() > before);

    // Act
    let asked = watched.shell.run("watch.evaluate", &[("row", &hidden), ("window", "watch-2")]);
    program.answer_late();
    watched.settle();

    // Assert
    let order: Vec<String> = evaluated(&program).into_iter().skip(before).take(2).collect();
    assert_eq!((is_held, asked), (true, CommandOutcome::Completed));
    assert_eq!(order, ["first", "basket.Take()"]);
}

/// Covers EXPREAD-027: an expression that is being read when a line is typed above the statement is read once more where the statement is then.
#[test]
fn add_when_a_line_is_typed_while_it_is_read_should_read_it_again_at_the_statement() {
    // Arrange
    let paused = ValueShell::paused_with(vec![plain("count", "4", "int")]).expect("the program is paused");
    let reader = FakeExpressionReader::default();
    let registered = reader.clone();
    paused.shell.context.update(|app| ExpressionReaders::register(app, Arc::new(registered)));
    reader.set_version(Some(1));
    paused.shell.run("view.watch-1", &[]);
    paused.shell.run("watch.add", &[("expression", "slow"), ("window", "watch-1")]);
    paused.shell.context.run_until_parked();

    // Act
    paused.shell.run("editor.set-selection", &[("anchor", "0"), ("head", "0")]);
    paused.shell.run("editor.insert-text", &[("text", "// new\n")]);
    reader.set_version(Some(2));
    let is_awaited = reader.answer_waiting("slow", Ok(ReadExpressionOutcome::Cancelled {}));
    paused.shell.context.run_until_parked();

    // Assert
    let asked: Vec<_> = reader.asked().into_iter().filter(|asked| asked.expression == "slow").map(|asked| (asked.version, asked.line)).collect();
    let first = asked.first().map_or_default(|(_, line)| *line);
    assert!(is_awaited, "{asked:?}");
    assert_eq!(asked, [(Some(1), first), (Some(2), first + 1)]);
}

/// Covers EXPREAD-027: when the statement was deleted, no other place is guessed. The row says so, and what the debugger can evaluate without the language
/// service still has its value.
#[test]
fn add_when_the_statement_was_deleted_should_read_nothing_and_say_so() {
    // Arrange
    let paused = ValueShell::paused_with(vec![plain("count", "4", "int")]).expect("the program is paused");
    let reader = FakeExpressionReader::default();
    let registered = reader.clone();
    paused.shell.context.update(|app| ExpressionReaders::register(app, Arc::new(registered)));
    reader.set_syntax("count", PlainSyntax::Name);
    paused.shell.fake_adapter.set_values("count", &["4"]);
    paused.shell.run("view.watch-1", &[]);
    let line = CART.find("        count;").map_or_default(|start| (start.to_string(), (start + "        count;".len()).to_string()));

    // Act
    paused.shell.run("editor.set-selection", &[("anchor", &line.0), ("head", &line.1)]);
    let deleted = paused.shell.run("editor.insert-text", &[("text", "// gone")]);
    for expression in ["Take()", "count"] {
        paused.shell.run("watch.add", &[("expression", expression), ("window", "watch-1")]);
    }
    paused.shell.context.run_until_parked();
    let has_value = |waiting: &VariablesShell| waiting.rows(WATCH).iter().any(|row| text_in(row, "value") == "4");
    let is_there = paused.shell.wait_until(has_value);

    // Assert
    let words = paused.shell.rows(WATCH).first().map_or_default(|row| text_in(row, "value"));
    assert_eq!((deleted, is_there), (CommandOutcome::Completed, true));
    assert!(words.contains("not in the text any more"), "{words}");
    assert!(reader.asked().iter().all(|asked| !["Take()", "count"].contains(&asked.expression.as_str())), "{:?}", reader.asked());
}

/// Covers VARIABLES-138: what the user asked for belongs to the call that was the current one then. When another is chosen before it runs, a call of a method
/// does not run there and has its button again, and what changes nothing is evaluated for the new call.
#[test]
fn choose_frame_when_what_was_asked_for_has_not_run_should_run_nothing_with_effects_in_the_other_call() {
    // Arrange
    let (watched, program) = WatchShell::paused().expect("the program is paused");
    for expression in ["basket.Take()", "basket.Count()", "weight"] {
        watched.shell.run("watch.add", &[("expression", expression), ("window", "watch-1")]);
    }
    watched.shell.context.run_until_parked();
    let is_read = watched.reader.asked().iter().any(|asked| asked.expression == "basket.Take()");
    watched.knows_call("basket.Take()", &["1"]);
    watched.knows_call("basket.Count()", &["1"]);
    watched.knows_variable("weight", &["7"]);

    // Act
    watched.shell.choose_frame(1).expect("there is a second call");
    watched.reader.answer_waiting("basket.Take()", Ok(WatchShell::call("basket.Take()")));
    watched.settle();

    // Assert
    assert!(is_read, "the first one was being read");
    assert_eq!((evaluated(&program), watched.value_of("weight")), (vec!["weight".to_owned()], ("7".to_owned(), false)));
    for call in ["basket.Take()", "basket.Count()"] {
        assert!(watched.value_of(call).0.contains("can change the program"), "{call}: {:?}", watched.value_of(call));
    }
}

/// Covers VARIABLES-064: Autos finds the statement of a call after a line was typed above it in the pause, and names nothing of another statement when it was
/// deleted.
#[test]
fn autos_when_the_text_was_changed_in_the_pause_should_follow_the_statement() {
    let below = CART.find("        basket").expect("the line is there").to_string();
    let start = CART.find("        count").expect("the line is there").to_string();
    let cases = [("a line above", "0".to_owned(), "0".to_owned(), "// new\n", vec!["count"]), ("deleted", start, below, "", Vec::new())];
    for (change, anchor, head, typed, expected) in cases {
        // Arrange
        let variables = vec![plain("count", "4", "int"), plain("basket", "5", "int")];
        let paused = ValueShell::paused_with(variables).expect("the program is paused");
        let has_names = paused.shell.wait_until(|waiting| waiting.names(AUTOS) == ["count"]);

        // Act
        paused.shell.run("editor.set-selection", &[("anchor", &anchor), ("head", &head)]);
        paused.shell.run("editor.insert-text", &[("text", typed)]);
        let chosen = [1, 0].map(|index| paused.shell.choose_frame(index));
        let is_settled = paused.shell.wait_until(VariablesShell::is_settled);

        // Assert
        assert_eq!((has_names, chosen, is_settled), (true, [Ok(()), Ok(())], true), "{change}");
        assert_eq!(paused.shell.names(AUTOS), expected, "{change}");
    }
}
