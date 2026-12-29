//! Integration tests for changing values in Watch, Locals and Autos (VARIABLES-030, VARIABLES-091 to VARIABLES-093, VARIABLES-112, VARIABLES-118,
//! VARIABLES-133, VARIABLES-139), with a made-up language and a made-up debugger.

use gpui::{MouseButton, VisualTestContext};
use rustide_commands::CommandOutcome;
use rustide_debug_adapter::fixtures::FakeDebuggedProgram;
use rustide_host_protocol::{EvaluationPart, EvaluationStep, ExpressionSymbol, ReadExpressionOutcome};
use rustide_user_interface::{READ_PROGRAM_OUTPUT, RUN_PROGRAMS, StatusMessage};
use serde_json::{Value, json};

use crate::{
    variables_shell::{LOCALS, VariablesShell, plain, press_on, with_members},
    watch_shell::{WATCH, WatchShell, box_in, count_of, press_keys, question, run_as_agent, set_in, type_text},
};

/// Returns `texts` as what was set.
fn pairs(texts: &[(&str, &str)]) -> Vec<(String, String)> {
    texts.iter().map(|(expression, value)| ((*expression).to_owned(), (*value).to_owned())).collect()
}

/// Returns the text of the status bar.
fn status(watched: &WatchShell) -> String {
    watched.shell.context.read(StatusMessage::text).to_string()
}

/// Has the box of the value of the row `name` of Locals opened by the command, and returns what came of the command.
fn edit(watched: &WatchShell, name: &str) -> CommandOutcome {
    watched.shell.run("variables.edit-value", &[("row", &watched.shell.id_of(name)), ("window", "locals")])
}

/// Has the box of the value of the row `name` of Locals opened with `text`, and applies it.
fn set(watched: &WatchShell, name: &str, text: &str) -> CommandOutcome {
    watched.shell.run("variables.edit-value", &[("row", &watched.shell.id_of(name)), ("window", "locals"), ("text", text)]);
    let outcome = watched.shell.run("watch.apply-edit", &[("window", "locals")]);
    watched.settle();
    outcome
}

/// Returns the shell whose program is paused with the settable variable `total`, which is 4, and the program.
///
/// # Errors
///
/// Returns what could not be set up.
fn with_total() -> Result<(WatchShell, FakeDebuggedProgram), String> {
    let (watched, program) = WatchShell::paused()?;
    watched.knows_settable("total", "int", &["4"]);
    Ok((watched, program))
}

/// Opens the window of `watched` with Locals in view, and selects its first row.
fn show_locals(watched: &mut WatchShell) -> VisualTestContext {
    let mut window = watched.shell.open_window();
    press_on(&mut window, "locals-row-0", MouseButton::Left, 1);
    window
}

/// Gives `answer` to the open question.
fn answer(watched: &WatchShell, answer: &str) -> CommandOutcome {
    let id = watched.shell.state("shell.question").get("id").map_or_default(ToString::to_string);
    watched.shell.run("window.answer-question", &[("question", id.trim_matches('"')), ("answer", answer)])
}

/// Covers VARIABLES-091, VARIABLES-112 and VARIABLES-133: F2 and a double click open the box with the whole value selected, so that typing replaces it, and
/// Enter sets it. The row is red then, although the program has paused only once.
#[test]
fn edit_value_when_enter_is_pressed_should_set_the_value() {
    for keys in ["f2", ""] {
        // Arrange
        let (mut watched, program) = with_total().expect("the program is paused");
        watched.takes("total", "9");
        let mut window = show_locals(&mut watched);

        // Act
        if keys.is_empty() {
            press_on(&mut window, "locals-row-0-value-text", MouseButton::Left, 2);
        } else {
            press_keys(&mut window, keys);
        }
        let in_box = box_in(&watched, LOCALS);
        type_text(&mut window, "9");
        watched.shell.fake_adapter.set_variables(1, vec![plain("total", "9", "int")]);
        press_keys(&mut window, "enter");
        let is_set = watched.shell.wait_until(|shell| shell.value_of("total") == "9");
        watched.settle();

        // Assert
        assert_eq!((in_box.as_deref(), is_set), (Some("4"), true), "{keys}");
        assert_eq!((set_in(&program), box_in(&watched, LOCALS)), (pairs(&[("total", "9")]), None), "{keys}");
        assert_eq!(watched.shell.names_with("isChanged"), ["total"], "{keys}");
        press_keys(&mut window, "f2");
        assert_eq!(box_in(&watched, LOCALS).as_deref(), Some("9"), "{keys}: the list has the keyboard again");
    }
}

/// Covers VARIABLES-087 and VARIABLES-091: after a value was set in Watch the other rows are evaluated again, but for those with effects, which are dimmed. The
/// row is red in every window until the next pause.
#[test]
fn edit_value_when_it_is_set_in_a_watch_should_evaluate_the_others_again() {
    // Arrange
    let (watched, program) = with_total().expect("the program is paused");
    watched.takes("total", "9");
    watched.knows_variable("total * 2", &["8", "18"]);
    watched.knows_call("Count()", &["1", "2"]);
    for expression in ["Count()", "total * 2", "total"] {
        watched.add(expression);
    }
    watched.shell.fake_adapter.set_values("total * 2", &["18"]);
    let calls = count_of(&program, "Count()");
    let id = watched.id_of("total");

    // Act
    watched.shell.run("variables.edit-value", &[("row", &id), ("text", "9"), ("window", "watch-1")]);
    watched.shell.fake_adapter.set_variables(1, vec![plain("total", "9", "int")]);
    let applied = watched.shell.run("watch.apply-edit", &[("window", "watch-1")]);
    watched.shell.wait_until(|_| watched.value_of("total * 2").0 == "18");
    watched.settle();
    let red = [watched.is("total", "isChanged"), watched.is("total * 2", "isChanged"), !watched.shell.names_with("isChanged").is_empty()];
    watched.pause(&program).expect("the program pauses");

    // Assert
    assert_eq!((applied, red), (CommandOutcome::Completed, [true, false, true]));
    assert_eq!((watched.value_of("Count()"), count_of(&program, "Count()")), (("1".to_owned(), true), calls));
    assert_eq!((watched.value_of("total"), watched.is("total", "isChanged")), (("9".to_owned(), false), false));
}

/// Covers VARIABLES-091 and VARIABLES-112: a member at any depth is set by its whole expression, in Locals and below a watch, where F2 edits its value.
#[test]
fn edit_value_when_the_row_is_a_member_should_use_its_whole_expression() {
    // Arrange
    let (mut watched, program) = WatchShell::paused().expect("the program is paused");
    let line = json!({"name": "Count", "value": "1", "type": "int", "evaluateName": "basket.Lines[0].Count", "variablesReference": 0});
    let mut first = with_members("[0]", "Line", 8, 1);
    first["evaluateName"] = json!("basket.Lines[0]");
    watched.shell.fake_adapter.set_variables(7, vec![first]);
    watched.shell.fake_adapter.set_variables(8, vec![line]);
    watched.knows_variable("basket", &["{Basket}"]);
    watched.shell.fake_adapter.set_value_members("basket", 7);
    watched.knows_settable("basket.Lines[0].Count", "int", &["1"]);
    watched.takes("basket.Lines[0].Count", "5");
    watched.add("basket");
    let mut window = watched.shell.open_window();
    watched.shell.run("view.watch-1", &[]);
    window.run_until_parked();
    press_on(&mut window, "watch-1-row-0", MouseButton::Left, 1);

    // Act
    press_keys(&mut window, "right");
    watched.settle();
    press_keys(&mut window, "down right");
    watched.settle();
    press_keys(&mut window, "down f2");
    let in_box = box_in(&watched, WATCH);
    type_text(&mut window, "5");
    press_keys(&mut window, "enter");
    let is_set = watched.shell.wait_until(|_| box_in(&watched, WATCH).is_none() && !set_in(&program).is_empty());

    // Assert
    assert_eq!((in_box.as_deref(), is_set), (Some("1"), true));
    assert_eq!(set_in(&program), pairs(&[("basket.Lines[0].Count", "5")]));
}

/// Covers VARIABLES-091 and VARIABLES-133: Esc leaves the value, and Enter with the value as it was sets nothing. The list has the keyboard then.
#[test]
fn edit_value_when_nothing_is_changed_should_set_nothing() {
    for keys in ["7 escape", "enter"] {
        // Arrange
        let (mut watched, program) = with_total().expect("the program is paused");
        let mut window = show_locals(&mut watched);

        // Act
        press_keys(&mut window, "f2");
        let in_box = box_in(&watched, LOCALS);
        press_keys(&mut window, keys);

        // Assert
        assert_eq!((in_box.as_deref(), box_in(&watched, LOCALS)), (Some("4"), None), "{keys}");
        assert_eq!((set_in(&program), watched.shell.value_of("total")), (Vec::new(), "4".to_owned()), "{keys}");
        press_keys(&mut window, "f2");
        assert!(box_in(&watched, LOCALS).is_some(), "{keys}");
    }
}

/// Covers VARIABLES-030 and VARIABLES-093: for something that cannot be set no box opens. The row is selected, and the status bar says why.
#[test]
fn edit_value_when_it_cannot_be_set_should_only_select_the_row() {
    // Arrange
    let (watched, program) = WatchShell::paused().expect("the program is paused");
    watched.knows("Label", (ExpressionSymbol::Property, "string", false), &["\"a\""]);
    watched.finds_wrong("gone");
    let unnamed = json!({"name": "Static members", "value": "", "type": "", "evaluateName": "", "variablesReference": 0});
    watched.reader.set_unsettable("sum");
    let variables = vec![plain("Label", "\"a\"", "string"), plain("gone", "1", "int"), unnamed, plain("sum", "4", "int")];
    watched.shell.fake_adapter.set_variables(1, variables);
    watched.pause(&program).expect("the program pauses");

    for (name, expected) in [("Label", "cannot be set"), ("gone", "CS0103"), ("Static members", "expression"), ("sum", "cannot be set")] {
        // Act
        edit(&watched, name);

        // Assert
        assert_eq!((box_in(&watched, LOCALS), watched.shell.names_with("isSelected")), (None, vec![name.to_owned()]), "{name}");
        assert!(status(&watched).contains(expected), "{name}: {}", status(&watched));
    }
}

/// Covers VARIABLES-133: the box has the whole value although the list cuts it off, and a value that does not fit opens no box.
#[test]
fn edit_value_when_the_value_is_long_should_have_all_of_it_or_say_why_not() {
    // Arrange
    let (watched, program) = WatchShell::paused().expect("the program is paused");
    let (long, too_long) = (format!("\"{}end\"", "a".repeat(3_000)), format!("\"{}\"", "a".repeat(4_096)));
    let variables = vec![plain("long", &long, "string"), plain("tooLong", &too_long, "string"), plain("lines", "\"a\nb\"", "string")];
    watched.shell.fake_adapter.set_variables(1, variables);
    for name in ["long", "tooLong", "lines"] {
        watched.knows_settable(name, "string", &["\"a\""]);
    }
    watched.pause(&program).expect("the program pauses");

    // Act
    edit(&watched, "long");
    let in_box = box_in(&watched, LOCALS);
    watched.shell.run("watch.cancel-edit", &[("window", "locals")]);
    let refused = ["tooLong", "lines"].map(|name| {
        edit(&watched, name);
        (box_in(&watched, LOCALS), status(&watched))
    });

    // Assert
    assert_eq!(in_box, Some(long));
    assert!(refused[0].0.is_none() && refused[0].1.contains("4,096"), "{refused:?}");
    assert!(refused[1].0.is_none() && refused[1].1.contains("control characters"), "{refused:?}");
}

/// Covers VARIABLES-092 and VARIABLES-133: a wrong value is told in a question with the words of the compiler, and Edit Again opens the box with the old value.
#[test]
fn apply_when_the_value_is_wrong_should_ask_and_open_the_box_again() {
    // Arrange
    let (mut watched, program) = with_total().expect("the program is paused");
    watched.finds_value_wrong("total", "The name 'abc' is unknown here");
    let mut window = show_locals(&mut watched);

    // Act
    press_keys(&mut window, "f2");
    type_text(&mut window, "abc");
    press_keys(&mut window, "enter");
    let (asked, while_asked) = (question(&watched), box_in(&watched, LOCALS));
    // The dialog is a window of its own, which a test has not.
    let answered = answer(&watched, "edit-again");
    let again = box_in(&watched, LOCALS);
    type_text(&mut window, "x");
    let replaced = box_in(&watched, LOCALS);
    press_keys(&mut window, "escape");

    // Assert
    assert_eq!((asked.as_deref(), answered), (Some("error CS0103: The name 'abc' is unknown here"), CommandOutcome::Completed));
    assert_eq!((while_asked, again.as_deref(), replaced.as_deref()), (None, Some("4"), Some("x")), "the old value is selected and the box has the focus");
    assert_eq!((box_in(&watched, LOCALS), question(&watched), set_in(&program)), (None, None, Vec::new()));
}

/// Covers VARIABLES-092 and VARIABLES-133: Keep Old Value and Esc open no box again.
#[test]
fn apply_when_the_question_is_left_should_keep_the_value() {
    // Arrange
    let (watched, _program) = with_total().expect("the program is paused");
    watched.finds_value_wrong("total", "The name 'abc' is unknown here");
    set(&watched, "total", "abc");

    // Act
    let answered = answer(&watched, "keep");

    // Assert
    assert_eq!((answered, question(&watched), box_in(&watched, LOCALS)), (CommandOutcome::Completed, None, None));
    assert_eq!((watched.shell.value_of("total"), watched.shell.names_with("isChanged")), ("4".to_owned(), Vec::new()));
}

/// Covers VARIABLES-092: why the value of an agent was not set stays in the status bar when the question ends, also when the agent has gone before it was
/// asked.
#[test]
fn apply_when_an_agent_leaves_the_question_should_keep_the_reason_in_the_status_bar() {
    // Arrange
    let (watched, _program) = with_total().expect("the program is paused");
    watched.finds_value_wrong("total", "The name 'abc' is unknown here");
    let permissions = [READ_PROGRAM_OUTPUT.name, RUN_PROGRAMS.name];
    let row = watched.shell.id_of("total");
    run_as_agent(&watched, &permissions, "variables.edit-value", &[("row", &row), ("window", "locals"), ("text", "abc")]);
    run_as_agent(&watched, &permissions, "watch.apply-edit", &[("window", "locals")]);
    watched.settle();
    let asked = question(&watched);

    // Act
    let answered = answer(&watched, "keep");

    // Assert
    assert!(asked.is_some(), "{asked:?}");
    assert_eq!((answered, box_in(&watched, LOCALS)), (CommandOutcome::Completed, None));
    assert!(status(&watched).contains("CS0103"), "{}", status(&watched));
}

/// Covers VARIABLES-092 and VARIABLES-093: what the debugger refuses is told, and so is a value that the program did not take.
#[test]
fn apply_when_nothing_was_set_should_say_so() {
    // Arrange
    let (watched, _program) = with_total().expect("the program is paused");
    watched.knows_variable("9", &["9"]);

    // Act
    watched.takes("total", "4");
    set(&watched, "total", "9");
    let is_asked = watched.shell.wait_until(|_| question(&watched).is_some());
    let not_taken = question(&watched);
    answer(&watched, "keep");
    watched.shell.fake_adapter.refuse("setExpression", "the setter was not called");
    set(&watched, "total", "9");
    watched.shell.wait_until(|_| question(&watched).is_some());

    // Assert
    assert!(is_asked && not_taken.as_ref().is_some_and(|text| text.contains("not set")), "{not_taken:?}");
    assert_eq!(question(&watched).as_deref(), Some("the setter was not called"));
}

/// Covers VARIABLES-133: a second Enter while the value is being set is refused, and an empty box is, too.
#[test]
fn apply_when_it_is_pressed_twice_should_set_the_value_once() {
    // Arrange
    let (watched, program) = with_total().expect("the program is paused");
    watched.takes("total", "9");
    let id = watched.shell.id_of("total");
    watched.shell.run("variables.edit-value", &[("row", &id), ("window", "locals"), ("text", " ")]);
    let empty = watched.shell.refusal("watch.apply-edit", &[("window", "locals")]);

    // Act
    watched.shell.run("variables.edit-value", &[("row", &id), ("window", "locals"), ("text", "9")]);
    let outcomes = watched.shell.run_together("watch.apply-edit", &[("window", "locals")], 2);
    watched.shell.wait_until(|_| box_in(&watched, LOCALS).is_none());
    watched.settle();

    // Assert
    assert!(empty.contains("value"), "{empty}");
    assert!(matches!(outcomes.as_slice(), [CommandOutcome::Completed, CommandOutcome::Failed { message }] if message.contains("being set")), "{outcomes:?}");
    assert_eq!(set_in(&program), pairs(&[("total", "9")]));
}

/// Covers VARIABLES-133: the box and the question go when the program runs on, and none opens while it runs.
#[test]
fn box_and_question_when_the_program_runs_on_should_go() {
    // Arrange
    let (watched, program) = with_total().expect("the program is paused");
    watched.finds_value_wrong("total", "The name 'abc' is unknown here");
    edit(&watched, "total");
    let opened = box_in(&watched, LOCALS);

    // Act
    watched.run_on(&program);
    let while_running = box_in(&watched, LOCALS);
    let refusal = watched.shell.refusal("variables.edit-value", &[("row", &watched.shell.id_of("total")), ("window", "locals")]);
    watched.pause(&program).expect("the program pauses");
    set(&watched, "total", "abc");
    let asked = question(&watched);
    watched.run_on(&program);

    // Assert
    assert_eq!((opened.as_deref(), while_running), (Some("4"), None));
    assert!(refusal.contains("paused") && asked.is_some(), "{refusal}, {asked:?}");
    assert_eq!((question(&watched), box_in(&watched, LOCALS)), (None, None));
}

/// Covers VARIABLES-133: the box and the question go with the session.
#[test]
fn box_and_question_when_the_session_ends_should_go() {
    for is_asked in [false, true] {
        // Arrange
        let (watched, program) = with_total().expect("the program is paused");
        watched.finds_value_wrong("total", "The name 'abc' is unknown here");
        if is_asked {
            set(&watched, "total", "abc");
        } else {
            edit(&watched, "total");
        }
        let before = (question(&watched).is_some(), box_in(&watched, LOCALS).is_some());

        // Act
        program.report("terminated", json!({}));
        watched.shell.wait_until(|shell| shell.state("debug.session").get("state") != Some(&json!("paused")));

        // Assert
        assert_eq!(before, (is_asked, !is_asked));
        assert_eq!((question(&watched), box_in(&watched, LOCALS)), (None, None), "{is_asked}");
    }
}

/// Covers VARIABLES-133 and AGENTS.md rule 25: with another call the box closes, and an answer that comes after it opens none.
#[test]
fn box_when_another_call_is_chosen_should_close() {
    // Arrange
    let (watched, _program) = with_total().expect("the program is paused");
    watched.shell.fake_adapter.set_variables(1, vec![plain("total", "4", "int"), plain("late", "1", "int")]);
    watched.shell.choose_frame(1).expect("the call is there");
    watched.settle();
    watched.shell.choose_frame(0).expect("the call is there");
    watched.settle();
    edit(&watched, "total");
    let opened = box_in(&watched, LOCALS);

    // Act
    watched.shell.choose_frame(1).expect("the call is there");
    let after_choosing = box_in(&watched, LOCALS);
    watched.shell.choose_frame(0).expect("the call is there");
    watched.settle();
    edit(&watched, "late");
    watched.shell.choose_frame(1).expect("the call is there");
    let was_wanted = watched.reader.answer_waiting("late", Ok(WatchShell::settable("late", "int")));
    watched.settle();

    // Assert
    assert_eq!((opened.as_deref(), after_choosing), (Some("4"), None));
    assert_eq!((was_wanted, box_in(&watched, LOCALS)), (false, None));
}

/// Covers VARIABLES-121 and VARIABLES-131: an agent needs both permissions, can set a value without a person, and leaves the box of a person alone.
#[test]
fn edit_value_when_an_agent_runs_it_should_not_reach_into_the_box_of_a_person() {
    // Arrange
    let (watched, program) = with_total().expect("the program is paused");
    watched.takes("total", "9");
    let id = watched.shell.id_of("total");
    let arguments = [("row", id.as_str()), ("text", "9"), ("window", "locals")];
    let (reading, running) = (READ_PROGRAM_OUTPUT.name, RUN_PROGRAMS.name);
    let is_done = |names: &[&'static str], command, given: &[(&'static str, &str)]| run_as_agent(&watched, names, command, given) == CommandOutcome::Completed;

    // Act
    let too_few = [reading, running].map(|name| is_done(&[name], "variables.edit-value", &arguments));
    edit(&watched, "total");
    let into_box_of_person = [
        is_done(&[reading, running], "variables.edit-value", &arguments),
        is_done(&[running], "watch.apply-edit", &arguments[2..]),
        is_done(&[reading], "watch.cancel-edit", &arguments[2..]),
    ];
    let box_of_person = box_in(&watched, LOCALS);
    watched.shell.run("watch.cancel-edit", &[("window", "locals")]);
    let by_agent = [is_done(&[reading, running], "variables.edit-value", &arguments), is_done(&[running], "watch.apply-edit", &arguments[2..])];
    watched.shell.wait_until(|_| box_in(&watched, LOCALS).is_none());

    // Assert
    assert_eq!((too_few, into_box_of_person, box_of_person.as_deref()), ([false; 2], [false; 3], Some("4")));
    assert_eq!((by_agent, set_in(&program)), ([true; 2], pairs(&[("total", "9")])));
}

/// Covers VARIABLES-066 and VARIABLES-133: the box has the value as it is shown, and Enter with it sets nothing.
#[test]
fn edit_value_when_numbers_are_hexadecimal_should_show_it_so() {
    // Arrange
    let (watched, program) = with_total().expect("the program is paused");
    watched.shell.run("variables.toggle-hexadecimal", &[]);

    // Act
    edit(&watched, "total");
    let in_box = box_in(&watched, LOCALS);
    watched.shell.run("watch.apply-edit", &[("window", "locals")]);

    // Assert
    assert_eq!((in_box.as_deref(), box_in(&watched, LOCALS), set_in(&program)), (Some("0x00000004"), None, Vec::new()));
}

/// Covers VARIABLES-070 and VARIABLES-133: without a session there is no value to edit.
#[test]
fn edit_value_when_there_is_no_session_should_be_refused() {
    // Arrange
    let shell = VariablesShell::new().expect("the shell can be set up");

    // Act
    let refusal = shell.refusal("variables.edit-value", &[]);

    // Assert
    assert!(refusal.contains("paused"), "{refusal}");
    assert_eq!(shell.state(LOCALS).get("textBox"), Some(&Value::Null));
}

/// Covers VARIABLES-139: the box of a value that is still being opened in one window goes on when another is opened in a second window.
#[test]
fn edit_value_when_a_box_is_still_opening_in_another_window_should_open_both() {
    // Arrange
    let (watched, _program) = with_total().expect("the program is paused");
    watched.knows_variable("weight", &["7"]);
    watched.add("weight");
    let id = watched.id_of("weight");
    let settable = |expression: &str| ReadExpressionOutcome::Readable {
        symbol: ExpressionSymbol::Variable,
        type_name: Some("int".to_owned()),
        has_effects: false,
        can_be_set: true,
        plan: EvaluationStep::Ask { parts: vec![EvaluationPart::Text(expression.to_owned())], may_be_exception: false },
    };
    watched.reader.forget_answers();
    watched.reader.set_version(Some(1_000));

    // Act
    let first = edit(&watched, "total");
    let second = watched.shell.run("variables.edit-value", &[("row", &id), ("window", "watch-1")]);
    let answered = ["total", "weight"].map(|expression| watched.reader.answer_waiting(expression, Ok(settable(expression))));
    watched.shell.context.run_until_parked();

    // Assert
    assert_eq!((first, second, answered), (CommandOutcome::Completed, CommandOutcome::Completed, [true, true]));
    assert_eq!((box_in(&watched, LOCALS).as_deref(), box_in(&watched, WATCH).as_deref()), (Some("4"), Some("7")));
}
