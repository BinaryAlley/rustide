//! Integration tests for when the watches are evaluated and what their rows show (VARIABLES-086 to VARIABLES-090, VARIABLES-115, VARIABLES-116, VARIABLES-120,
//! VARIABLES-125 to VARIABLES-128).

use std::time::Duration;

use gpui::MouseButton;
use rustide_commands::CommandOutcome;
use rustide_debug_adapter::AdapterRequest;
use rustide_host_protocol::ExpressionSymbol;
use rustide_user_interface::{LanguageKnowledge, PlainSyntax};
use serde_json::json;

use crate::{
    variables_shell::{frame, plain, press_on, text_in},
    watch_shell::{SECOND_WATCH, WATCH, WatchShell, count_of, evaluated},
};

/// Returns `text` as a value that is bright.
fn bright(text: &str) -> (String, bool) {
    (text.to_owned(), false)
}

/// Returns `text` as a value that is dimmed.
fn dimmed(text: &str) -> (String, bool) {
    (text.to_owned(), true)
}

/// Covers VARIABLES-086 and VARIABLES-087: at every pause the watches have their values and types, the changed one is red, and the debugger is asked for one
/// after the other from the top.
#[test]
fn pause_when_there_are_watches_should_evaluate_each_of_them() {
    // Arrange
    let watched = WatchShell::new().expect("the shell can be set up");
    watched.knows_variable("total", &["4", "4"]);
    watched.knows("basket.Label", (ExpressionSymbol::Property, "string", false), &["\"pear\"", "\"plum\""]);
    watched.add("total");
    watched.add("basket.Label");
    let program = watched.shell.begin().expect("the program runs");

    // Act
    watched.pause(&program).expect("the program pauses");
    let first = (watched.value_of("total"), watched.value_of("basket.Label"), watched.is("basket.Label", "isChanged"));
    let went_on = watched.run_on(&program);
    let while_running = watched.value_of("total");
    watched.pause(&program).expect("the program pauses");

    // Assert
    assert_eq!(first, (bright("4"), bright("\"pear\""), false));
    assert_eq!((went_on, while_running), (true, dimmed("4")));
    assert_eq!((watched.value_of("total"), watched.value_of("basket.Label")), (bright("4"), bright("\"plum\"")));
    assert_eq!((watched.is("total", "isChanged"), watched.is("basket.Label", "isChanged")), (false, true));
    assert_eq!((text_in(&watched.row("total"), "type"), text_in(&watched.row("basket.Label"), "type")), ("int".to_owned(), "string".to_owned()));
    assert_eq!(evaluated(&program), ["total", "basket.Label", "total", "basket.Label"]);
}

/// Covers VARIABLES-120: the watches of a window that is not in view are evaluated when it comes into view, but one with effects at once.
#[test]
fn pause_when_a_window_is_hidden_should_evaluate_its_watches_once_it_is_shown() {
    // Arrange
    let watched = WatchShell::new().expect("the shell can be set up");
    watched.knows_variable("total", &["4"]);
    watched.knows_call("basket.Take()", &["1"]);
    watched.shell.run("watch.add", &[("expression", "total"), ("window", "watch-2")]);
    let program = watched.shell.begin().expect("the program runs");
    watched.pause(&program).expect("the program pauses");

    // Act
    let while_hidden = evaluated(&program);
    watched.shell.run("watch.add", &[("expression", "basket.Take()"), ("window", "watch-2")]);
    let added = watched.shell.wait_until(|_| count_of(&program, "basket.Take()") == 1);
    let after_adding = count_of(&program, "total");
    watched.shell.run("view.watch-2", &[]);
    let is_settled = watched.settle();

    // Assert
    assert_eq!((while_hidden, added, after_adding), (Vec::new(), true, 0));
    let values: Vec<String> = watched.shell.rows(SECOND_WATCH).iter().map(|row| text_in(row, "value")).collect();
    assert_eq!((is_settled, values), (true, vec!["4".to_owned(), "1".to_owned()]));
}

/// Covers VARIABLES-087, VARIABLES-115 and VARIABLES-125: an expression with effects is evaluated once when it is added, and then only by its button. The
/// others are evaluated again after it, because it can have changed them.
#[test]
fn watch_when_it_has_effects_should_be_evaluated_again_only_on_request() {
    // Arrange
    let (watched, program) = WatchShell::paused().expect("the program pauses");
    watched.knows_variable("total", &["4", "5", "5", "6"]);
    watched.knows_call("basket.Take()", &["1", "2"]);
    watched.add("total");

    // Act
    watched.add("basket.Take()");
    let after_adding = (watched.value_of("total"), watched.value_of("basket.Take()"), watched.is("basket.Take()", "isOutOfDate"));
    watched.pause(&program).expect("the program pauses again");
    let at_the_next_pause = (watched.value_of("basket.Take()"), watched.is("basket.Take()", "isOutOfDate"), count_of(&program, "basket.Take()"));
    let outcome = watched.run_on_row("watch.evaluate", "basket.Take()");

    // Assert
    assert_eq!(after_adding, (bright("5"), bright("1"), false));
    assert_eq!(at_the_next_pause, (dimmed("1"), true, 1));
    assert_eq!((outcome, watched.value_of("basket.Take()"), watched.value_of("total")), (CommandOutcome::Completed, bright("2"), bright("6")));
    assert!(watched.is("basket.Take()", "hasEffects") && !watched.is("total", "hasEffects"));
    assert_eq!(count_of(&program, "basket.Take()"), 2);
}

/// Covers VARIABLES-087 and VARIABLES-125: a further watch dims the values with effects in the same window, and no others.
#[test]
fn add_when_a_watch_with_effects_is_there_should_dim_its_value() {
    // Arrange
    let (watched, _program) = WatchShell::paused().expect("the program pauses");
    watched.knows_variable("total", &["4"]);
    watched.knows_variable("weight", &["7"]);
    watched.knows_call("basket.Take()", &["1"]);
    watched.add("total");
    watched.add("basket.Take()");

    // Act
    watched.add("weight");

    // Assert
    assert_eq!(["total", "basket.Take()", "weight"].map(|name| watched.value_of(name)), [bright("4"), dimmed("1"), bright("7")]);
}

/// Covers VARIABLES-088, VARIABLES-090 and VARIABLES-116: in the next session the expressions are there, one with effects is not evaluated by itself and says
/// so, and nothing is red.
#[test]
fn pause_when_the_session_is_a_new_one_should_not_evaluate_what_has_effects() {
    // Arrange
    let (watched, program) = WatchShell::paused().expect("the program pauses");
    watched.knows_variable("total", &["4", "4", "9"]);
    watched.knows_call("basket.Take()", &["1"]);
    watched.add("total");
    watched.add("basket.Take()");
    program.exit(0);
    let has_ended = watched.shell.wait_until(|waiting| waiting.state("debug.session").get("state") == Some(&json!("stopped")));
    let without_a_session = (watched.names(), watched.value_of("total").0, watched.value_of("basket.Take()").0);

    // Act
    let next = watched.shell.begin().expect("the next session begins");
    watched.pause(&next).expect("the program pauses");

    // Assert
    assert!(has_ended);
    assert_eq!(without_a_session, (vec!["total".to_owned(), "basket.Take()".to_owned()], String::new(), String::new()));
    assert_eq!((watched.value_of("total"), watched.is("total", "isChanged")), (bright("9"), false));
    let (sentence, is_dimmed) = watched.value_of("basket.Take()");
    assert!(sentence.contains("can change the program") && !is_dimmed && !watched.is("basket.Take()", "isError"), "{sentence}");
    assert_eq!((text_in(&watched.row("basket.Take()"), "type"), count_of(&next, "basket.Take()")), (String::new(), 0));
}

/// Covers VARIABLES-115: a call without a result says that it ran, with the type `void`.
#[test]
fn add_when_a_call_has_no_result_should_say_so() {
    // Arrange
    let (watched, _program) = WatchShell::paused().expect("the program pauses");
    watched.knows("basket.Clear()", (ExpressionSymbol::Method, "void", true), &["Expression has been evaluated and has no value"]);

    // Act
    watched.add("basket.Clear()");

    // Assert
    let row = watched.row("basket.Clear()");
    assert_eq!((text_in(&row, "value").contains("no value"), text_in(&row, "type")), (true, "void".to_owned()), "{row}");
    assert!(!watched.is("basket.Clear()", "isError"));
}

/// Covers VARIABLES-086 and VARIABLES-087: a wrong expression shows the compiler's message with its number. Without a call it is tried again at the next pause,
/// and with one only on request.
#[test]
fn watch_when_the_expression_is_wrong_should_show_the_message() {
    // Arrange
    let (watched, program) = WatchShell::paused().expect("the program pauses");
    watched.reader.set_syntax("basket", PlainSyntax::Name);
    for name in ["basket", "basket.Take()"] {
        watched.finds_wrong(name);
        watched.add(name);
    }
    let wrong = watched.row("basket");

    // Act
    watched.knows_variable("basket", &["3"]);
    watched.knows_call("basket.Take()", &["1"]);
    watched.pause(&program).expect("the program pauses again");
    let at_the_next_pause = (watched.value_of("basket"), watched.value_of("basket.Take()"));
    watched.run_on_row("watch.evaluate", "basket.Take()");

    // Assert
    assert_eq!((text_in(&wrong, "value"), text_in(&wrong, "type")), ("error CS0103: The name 'basket' is unknown here".to_owned(), String::new()));
    assert_eq!((wrong.get("isError"), wrong.get("isDimmed")), (Some(&json!(true)), Some(&json!(false))));
    assert_eq!(at_the_next_pause, (bright("3"), dimmed("error CS0103: The name 'basket.Take()' is unknown here")));
    assert_eq!((watched.value_of("basket.Take()"), watched.is("basket.Take()", "isError")), (bright("1"), false));
}

/// Covers VARIABLES-087 and VARIABLES-125: an expression whose variable is gone keeps its last value, dimmed, and has its new one when the variable is back.
/// The button shows the message.
#[test]
fn watch_when_its_variable_is_gone_should_keep_the_last_value() {
    // Arrange
    let (watched, program) = WatchShell::paused().expect("the program pauses");
    watched.reader.set_syntax("weight * 2", PlainSyntax::Compound);
    watched.knows_variable("weight * 2", &["14"]);
    watched.add("weight * 2");

    // Act
    watched.finds_wrong("weight * 2");
    watched.pause(&program).expect("the program pauses again");
    let gone = (watched.value_of("weight * 2"), watched.is("weight * 2", "isOutOfDate"), watched.is("weight * 2", "isError"));
    watched.knows_variable("weight * 2", &["16"]);
    watched.pause(&program).expect("the program pauses again");
    let back = watched.value_of("weight * 2");
    watched.finds_wrong("weight * 2");
    watched.run_on_row("watch.evaluate", "weight * 2");

    // Assert
    assert_eq!((gone, back), ((dimmed("14"), true, false), bright("16")));
    assert!(watched.is("weight * 2", "isError"), "{}", watched.row("weight * 2"));
}

/// Covers VARIABLES-087: what took longer than the debugger allows is evaluated again only on request.
#[test]
fn watch_when_it_took_too_long_should_wait_for_its_button() {
    // Arrange
    let (watched, program) = WatchShell::paused().expect("the program pauses");
    watched.knows("basket.Slow", (ExpressionSymbol::Property, "int", false), &["1"]);
    watched.shell.fake_adapter.refuse("evaluate", "Evaluation timed out.");
    watched.add("basket.Slow");
    let first = (watched.value_of("basket.Slow").1, watched.is("basket.Slow", "isError"));

    // Act
    watched.pause(&program).expect("the program pauses again");
    let at_the_next_pause = (watched.value_of("basket.Slow").1, count_of(&program, "basket.Slow"));
    watched.run_on_row("watch.evaluate", "basket.Slow");

    // Assert
    assert_eq!((first, at_the_next_pause), ((false, true), (true, 1)));
    assert_eq!(count_of(&program, "basket.Slow"), 2);
}

/// Covers VARIABLES-087 and VARIABLES-063: another current frame evaluates the watches again, and none is red then.
#[test]
fn watch_when_another_frame_is_chosen_should_have_its_value_there() {
    // Arrange
    let (watched, program) = WatchShell::paused().expect("the program pauses");
    watched.knows_variable("total", &["4", "8"]);
    watched.add("total");

    // Act
    watched.shell.choose_frame(1).expect("the frame can be chosen");
    let is_settled = watched.settle();

    // Assert
    assert_eq!((is_settled, watched.value_of("total"), watched.is("total", "isChanged")), (true, bright("8"), false));
    let frames: Vec<bool> = program.requests().iter().filter_map(|request| match_frame(request, 2)).collect();
    assert_eq!(frames, [false, true]);
}

/// Returns whether `request` evaluates something in the frame `id`, or `None` when it evaluates nothing.
fn match_frame(request: &AdapterRequest, id: u32) -> Option<bool> {
    if let AdapterRequest::Evaluate { frame_id, .. } = request { Some(json!(frame_id) == json!(id)) } else { None }
}

/// Covers VARIABLES-125: an answer that comes for a watch that was changed or removed meanwhile is dropped.
#[test]
fn answer_when_the_watch_was_changed_or_removed_should_be_dropped() {
    for command in ["watch.change", "watch.remove"] {
        // Arrange
        let (watched, program) = WatchShell::paused().expect("the program pauses");
        watched.knows_variable("total", &["4"]);
        watched.knows_variable("weight", &["7"]);
        watched.shell.fake_adapter.hold_next_value("total", "99");
        watched.shell.run("watch.add", &[("expression", "total"), ("window", "watch-1")]);
        let was_asked = watched.shell.wait_until(|_| count_of(&program, "total") == 1);

        // Act
        let id = watched.id_of("total");
        let of_row = [("row", id.as_str()), ("window", "watch-1"), ("expression", "weight")];
        // Removing takes no expression.
        let outcome = watched.shell.run(command, if command == "watch.change" { &of_row } else { &of_row[..2] });
        program.answer_late();
        let is_settled = watched.settle();

        // Assert
        assert_eq!((was_asked, outcome, is_settled), (true, CommandOutcome::Completed, true), "{command}");
        let expected: Vec<String> = if command == "watch.change" { vec!["7".to_owned()] } else { Vec::new() };
        let values: Vec<String> = watched.shell.rows(WATCH).iter().map(|row| text_in(row, "value")).collect();
        assert_eq!(values, expected, "{command}");
    }
}

/// Covers VARIABLES-120 and VARIABLES-125: Continue in the middle ends what is evaluated. At the next pause a watch without effects has its value, and one that
/// was only added has none, because it is evaluated only on request then.
#[test]
fn run_on_when_a_watch_is_being_evaluated_should_end_it() {
    // Arrange
    let (watched, program) = WatchShell::paused().expect("the program pauses");
    watched.knows_variable("total", &["5"]);
    watched.knows_call("basket.Take()", &["1"]);
    watched.shell.fake_adapter.hold_next_value("total", "99");
    for expression in ["total", "basket.Take()"] {
        watched.shell.run("watch.add", &[("expression", expression), ("window", "watch-1")]);
    }
    let was_asked = watched.shell.wait_until(|_| count_of(&program, "total") == 1);

    // Act
    let went_on = watched.run_on(&program);
    let is_dimmed = watched.shell.rows(WATCH).iter().all(|row| row.get("isDimmed") == Some(&json!(true)));
    program.answer_late();
    watched.pause(&program).expect("the program pauses again");

    // Assert
    assert_eq!((was_asked, went_on, is_dimmed), (true, true, true));
    assert_eq!(watched.value_of("total"), bright("5"));
    assert!(watched.value_of("basket.Take()").0.contains("can change the program"), "{}", watched.row("basket.Take()"));
    assert_eq!(count_of(&program, "basket.Take()"), 0);
}

/// Covers VARIABLES-126: a watch without a value says at once that it is being evaluated, and one with a value after a while.
#[test]
fn watch_when_its_evaluation_takes_long_should_say_so() {
    // Arrange
    let (watched, program) = WatchShell::paused().expect("the program pauses");
    watched.knows_variable("total", &["4"]);
    watched.shell.fake_adapter.hold_next_value("total", "4");
    watched.shell.run("watch.add", &[("expression", "total"), ("window", "watch-1")]);
    let at_first = watched.value_of("total");
    watched.shell.wait_until(|_| count_of(&program, "total") == 1);
    program.answer_late();
    let has_value = watched.settle() && watched.value_of("total") == bright("4");
    watched.shell.fake_adapter.hold_next_value("total", "5");

    // Act
    watched.shell.run("watch.evaluate", &[("row", &watched.id_of("total")), ("window", "watch-1")]);
    let soon = watched.value_of("total").0;
    watched.shell.context.executor().advance_clock(Duration::from_millis(400));
    watched.shell.context.run_until_parked();
    let later = watched.value_of("total");
    let refusal = watched.shell.refusal("watch.evaluate", &[("row", &watched.id_of("total")), ("window", "watch-1")]);
    watched.shell.wait_until(|_| count_of(&program, "total") == 2);
    program.answer_late();
    watched.settle();

    // Assert
    assert_eq!((at_first, has_value, soon), (dimmed("Evaluating..."), true, "4".to_owned()));
    assert_eq!(later, dimmed("Evaluating..."));
    assert!(refusal.contains("being evaluated"), "{refusal}");
    assert_eq!(watched.value_of("total"), bright("5"));
}

/// Covers VARIABLES-127: what needs the language service says so, and is evaluated once it answers, with its effects because it was just added.
#[test]
fn watch_when_the_language_service_does_not_answer_should_wait_for_it() {
    // Arrange
    let (watched, program) = WatchShell::paused().expect("the program pauses");
    watched.shell.context.update(|app| LanguageKnowledge::set_loading(app, true));
    watched.knows_call("basket.Take()", &["1"]);

    // Act
    watched.add("basket.Take()");
    let without = (watched.value_of("basket.Take()").0, count_of(&program, "basket.Take()"));
    watched.shell.context.update(|app| LanguageKnowledge::set_loading(app, false));
    let is_evaluated = watched.shell.wait_until(|_| watched.value_of("basket.Take()") == bright("1"));

    // Assert
    assert!(without.0.contains("language service") && without.1 == 0, "{without:?}");
    assert_eq!((is_evaluated, count_of(&program, "basket.Take()")), (true, 1));
}

/// Covers VARIABLES-088 and VARIABLES-128: members come below an open watch, stay open from pause to pause, and a changed one is red. Below a dimmed watch
/// nothing new can be fetched.
#[test]
fn toggle_when_a_watch_has_members_should_show_them_from_pause_to_pause() {
    // Arrange
    let (watched, program) = WatchShell::paused().expect("the program pauses");
    let adapter = &watched.shell.fake_adapter;
    watched.knows("basket", (ExpressionSymbol::Variable, "Basket", false), &["{Basket}"]);
    watched.knows_call("basket.Copy()", &["{Basket}"]);
    adapter.set_value_members("basket", 7);
    adapter.set_value_members("basket.Copy()", 8);
    adapter.set_variables(7, vec![plain("Count", "1", "int"), plain("Label", "\"pear\"", "string")]);
    watched.add("basket");
    watched.add("basket.Copy()");

    // Act
    let opened = watched.run_on_row("variables.toggle-row", "basket");
    let first = watched.names();
    adapter.set_variables(7, vec![plain("Count", "2", "int"), plain("Label", "\"pear\"", "string")]);
    watched.pause(&program).expect("the program pauses again");
    let refusal = watched.shell.refusal("variables.toggle-row", &[("row", &watched.id_of("basket.Copy()")), ("window", "watch-1")]);

    // Assert
    assert_eq!((opened, first), (CommandOutcome::Completed, ["basket", "Count", "Label", "basket.Copy()"].map(str::to_owned).to_vec()));
    assert_eq!(watched.names(), ["basket", "Count", "Label", "basket.Copy()"]);
    assert_eq!((watched.value_of("Count"), watched.is("Count", "isChanged"), watched.is("Label", "isChanged")), (bright("2"), true, false));
    assert!(refusal.contains("earlier moment"), "{refusal}");
    let on_a_member = watched.shell.refusal("watch.remove", &[("row", &watched.id_of("Count")), ("window", "watch-1")]);
    assert!(on_a_member.contains("Only a watch"), "{on_a_member}");
}

/// Covers VARIABLES-128: the open rows close when the program is in another method.
#[test]
fn pause_when_the_method_is_another_one_should_close_the_watches() {
    // Arrange
    let (watched, program) = WatchShell::paused().expect("the program pauses");
    watched.knows("basket", (ExpressionSymbol::Variable, "Basket", false), &["{Basket}"]);
    watched.shell.fake_adapter.set_value_members("basket", 7);
    watched.shell.fake_adapter.set_variables(7, vec![plain("Count", "1", "int")]);
    watched.add("basket");
    watched.run_on_row("variables.toggle-row", "basket");
    let while_open = watched.names();

    // Act
    watched.shell.fake_adapter.set_frames(vec![frame(3, "Remove")]);
    watched.pause(&program).expect("the program pauses again");

    // Assert
    assert_eq!((while_open.len(), watched.names()), (2, vec!["basket".to_owned()]));
}

/// Covers VARIABLES-120: a full window is evaluated one watch after the other, while everything else goes on: a command in the middle works, and Continue ends
/// it.
#[test]
fn pause_when_there_are_a_thousand_watches_should_ask_for_one_at_a_time() {
    // Arrange
    let watched = WatchShell::new().expect("the shell can be set up");
    let names: Vec<String> = (0..1_000).map(|number| format!("value{number}")).collect();
    for name in &names {
        watched.knows_variable(name, &["1"]);
        watched.shell.run("watch.add", &[("expression", name), ("window", "watch-1")]);
    }
    watched.shell.fake_adapter.hold_next_value("value3", "3");
    let program = watched.shell.begin().expect("the program runs");
    watched.shell.pause(&program).expect("the program pauses");

    // Act
    let is_at_the_held_one = watched.shell.wait_until(|_| count_of(&program, "value3") == 1);
    let while_held = evaluated(&program).len();
    let selected = watched.run_on_row_at_once("variables.select-row", "value3");
    program.answer_late();
    let is_settled = watched.settle();

    // Assert
    assert_eq!((is_at_the_held_one, while_held, selected), (true, 4, CommandOutcome::Completed));
    assert_eq!((is_settled, evaluated(&program)), (true, names));
}

/// Covers VARIABLES-086 and VARIABLES-087: each kind has its icon, and only a watch that is out of date or wrong has the button, which evaluates it again.
#[test]
fn rows_when_drawn_should_have_their_icons_and_buttons() {
    // Arrange
    let (mut watched, program) = WatchShell::paused().expect("the program pauses");
    watched.knows("basket.Label", (ExpressionSymbol::Property, "string", false), &["\"pear\""]);
    watched.knows_call("basket.Take()", &["1", "2"]);
    watched.finds_wrong("abc");
    for expression in ["basket.Label", "basket.Take()", "abc"] {
        watched.add(expression);
    }
    let mut window = watched.shell.open_window();
    watched.shell.run("view.watch-1", &[]);
    watched.pause(&program).expect("the program pauses again");
    window.run_until_parked();

    // Act
    let icons = ["icon-wrench", "icon-completion-method", "icon-error"].map(|icon| window.debug_bounds(icon).is_some());
    let has_button = ["watch-1-row-0-value-button", "watch-1-row-1-value-button", "watch-1-row-2-value-button"].map(|name| window.debug_bounds(name).is_some());
    press_on(&mut window, "watch-1-row-1-value-button", MouseButton::Left, 1);
    watched.settle();
    window.run_until_parked();

    // Assert
    assert_eq!((icons, has_button), ([true; 3], [false, true, true]));
    assert_eq!((watched.value_of("basket.Take()"), window.debug_bounds("watch-1-row-1-value-button")), (bright("2"), None));
    let value = window.debug_bounds("watch-1-row-2-value").expect("the value is drawn");
    let button = window.debug_bounds("watch-1-row-2-value-button").expect("the button is drawn");
    assert!(button.right() <= value.right() && button.left() > value.center().x, "value {value:?}, button {button:?}");
}
