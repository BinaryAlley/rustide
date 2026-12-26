//! Integration tests for running inputs in the sheet without a window: the answers, their numbers, the history, and a program that is not paused
//! (IMMEDIATE-003 to IMMEDIATE-006, IMMEDIATE-009 to IMMEDIATE-011, IMMEDIATE-014, IMMEDIATE-020 to IMMEDIATE-022).

use rustide_commands::CommandOutcome;
use serde_json::{Value, json};

use crate::immediate_shell::{ImmediateShell, evaluated, line, member, text_in};

/// Covers IMMEDIATE-003, IMMEDIATE-004 and IMMEDIATE-005: the input and the debugger's answer stand below each other, unchanged; a value with its members, each
/// indented; a refusal with all its lines; and a question mark in front is not for the debugger.
#[test]
fn run_last_line_when_the_program_is_paused_should_write_the_answer_below_the_input() {
    // Arrange
    let (shell, program) = ImmediateShell::paused().expect("the program pauses");
    shell.fake_adapter.set_values("gates", &["Count = 3"]);
    shell.fake_adapter.set_value_members("gates", 9);
    shell.fake_adapter.set_variables(9, vec![member("[0]", "3"), member("[1]", "5"), member("[2]", "8")]);
    let cases = [
        ("depth", vec![line("depth", "input"), line("4", "answer")]),
        ("? name", vec![line("? name", "input"), line("\"Tamsel\"", "answer")]),
        ("?name", vec![line("?name", "input"), line("\"Tamsel\"", "answer")]),
        (
            "gates",
            vec![line("gates", "input"), line("Count = 3", "answer"), line("    [0]: 3", "answer"), line("    [1]: 5", "answer"), line("    [2]: 8", "answer")],
        ),
        ("nothing", vec![line("nothing", "input"), line("error: the expression has no value here", "error")]),
    ];

    for (text, expected) in cases {
        // Act
        let written = shell.enter(text);

        // Assert
        assert_eq!((written, shell.last_line()), (expected, String::new()), "{text}");
    }
    assert_eq!(evaluated(&program), ["depth", "name", "name", "gates", "nothing"]);
}

/// Covers IMMEDIATE-005: of a value with more than a hundred members the first hundred are written, and a line that says how many others there are.
#[test]
fn run_last_line_when_a_value_has_many_members_should_write_a_hundred_and_the_number_of_the_others() {
    // Arrange
    let (shell, _program) = ImmediateShell::paused().expect("the program pauses");
    shell.fake_adapter.set_values("many", &["Count = 250"]);
    shell.fake_adapter.set_value_members("many", 9);
    shell.fake_adapter.set_variables(9, (0..250).map(|index| member(&format!("[{index}]"), "0")).collect());

    // Act
    let written = shell.enter("many");

    // Assert
    assert_eq!((written.len(), written.get(101)), (103, Some(&line("    [99]: 0", "answer"))));
    assert!(matches!(written.last(), Some((text, kind)) if text.contains("150") && kind == "message"), "{:?}", written.last());
}

/// Covers IMMEDIATE-009, IMMEDIATE-021 and IMMEDIATE-022: inputs are numbered from 1 on, also those of a text of several lines, and no number is used again
/// after Clear All, which leaves the last line and the history alone.
#[test]
fn clear_when_the_sheet_has_lines_should_empty_it_and_go_on_counting() {
    // Arrange
    let (shell, _program) = ImmediateShell::paused().expect("the program pauses");
    let numbers =
        || -> Vec<Value> { shell.sheet().get("lines").and_then(Value::as_array).into_iter().flatten().filter_map(|line| line.get("input").cloned()).collect() };
    shell.enter("depth");

    // Act
    let started = shell.run("debug.evaluate-immediate", &[("text", "name\n\n  \ndepth\n")]);
    let has_run = shell.wait_for_the_answer();
    let before = numbers();
    shell.run("immediate.set-last-line", &[("text", "half")]);
    let cleared = shell.run("immediate.clear", &[]);
    let after_clearing = (shell.lines(), shell.last_line(), shell.sheet().get("removedLineCount").cloned());
    shell.run("immediate.clear-last-line", &[]);
    shell.run("immediate.previous-input", &[]);
    let newest = shell.last_line();
    shell.enter("name");

    // Assert
    assert_eq!((started, has_run), (CommandOutcome::Started { operation: 2 }, true));
    assert_eq!(before, [1, 1, 2, 2, 3, 3].map(Value::from));
    assert_eq!((cleared, after_clearing), (CommandOutcome::Completed, (Vec::new(), "half".to_owned(), Some(json!(0)))));
    assert_eq!((newest.as_str(), numbers()), ("depth", vec![json!(4), json!(4)]));
}

/// Covers IMMEDIATE-006: Up brings the input before and each further Up an older one, Down goes back to what was typed, and the ends stop both. An input that
/// is run twice in a row is there once.
#[test]
fn previous_input_when_there_is_a_history_should_go_through_it() {
    // Arrange
    let (shell, _program) = ImmediateShell::paused().expect("the program pauses");
    let without_history = (shell.run("immediate.previous-input", &[]), shell.last_line());
    for text in ["depth", "name", "name"] {
        shell.enter(text);
    }
    shell.run("immediate.set-last-line", &[("text", "half")]);

    // Act
    let commands = ["immediate.previous-input"; 3].into_iter().chain(["immediate.next-input"; 3]);
    let shown: Vec<String> = commands
        .map(|id| {
            shell.run(id, &[]);
            shell.last_line()
        })
        .collect();

    // Assert
    assert_eq!(without_history, (CommandOutcome::Completed, String::new()));
    assert_eq!(shown, ["name", "depth", "depth", "name", "half", "half"]);
}

/// Covers IMMEDIATE-010, IMMEDIATE-011 and IMMEDIATE-022: without a paused program Enter writes a sentence below the input and starts nothing, while the
/// command refuses with the state of the session and changes nothing. The text stays when the session has ended.
#[test]
fn run_last_line_when_the_program_is_not_paused_should_say_that_it_has_to_be() {
    // Arrange
    let shell = ImmediateShell::new().expect("the shell can be set up");

    // Act
    let without_a_session = shell.enter("1+1");
    let refused_without = shell.refusal("debug.evaluate-immediate", &[("text", "1+1")]);
    let starts = shell.fake_adapter.start_count();
    let program = shell.begin().expect("the program runs");
    let while_running = shell.enter("depth");
    let refused_running = shell.refusal("debug.evaluate-immediate", &[("text", "depth")]);
    program.exit(0);
    let has_ended = shell.wait_for_session("stopped");

    // Assert
    for (written, input) in [(&without_a_session, "1+1"), (&while_running, "depth")] {
        let [typed, (sentence, kind)] = written.as_slice() else { panic!("{written:?}") };
        assert_eq!((typed, kind.as_str()), (&line(input, "input"), "message"));
        assert!(sentence.contains("paused"), "{sentence}");
    }
    assert!(refused_without.contains("stopped") && refused_running.contains("running"), "{refused_without} {refused_running}");
    assert_eq!((starts, evaluated(&program), has_ended), (0, Vec::new(), true));
    assert_eq!(shell.lines(), [without_a_session, while_running].concat());
}

/// Covers IMMEDIATE-003: Enter on an empty line, or on one with nothing but white space or a question mark, runs nothing and writes nothing.
#[test]
fn run_last_line_when_there_is_nothing_to_run_should_write_nothing() {
    // Arrange
    let (shell, program) = ImmediateShell::paused().expect("the program pauses");

    for text in ["", "  \t", "?", " ? "] {
        // Act
        let written = shell.enter(text);

        // Assert
        assert_eq!((written, shell.last_line()), (Vec::new(), String::new()), "{text:?}");
    }
    assert_eq!(evaluated(&program), Vec::<String>::new());
}

/// Covers IMMEDIATE-014 and IMMEDIATE-021: the state is read in parts, with the position of the part and the number of all lines, and tells the menu.
#[test]
fn state_when_the_sheet_has_lines_should_give_the_part_that_was_asked_for() {
    // Arrange
    let (shell, _program) = ImmediateShell::paused().expect("the program pauses");
    shell.enter("depth");
    shell.enter("name");

    // Act
    let part = shell.part(1, 2);

    // Assert
    let expected = json!([
        {"text": "4", "kind": "answer", "input": 1, "isFromAgent": false},
        {"text": "name", "kind": "input", "input": 2, "isFromAgent": false},
    ]);
    assert_eq!((part.get("lines"), part.get("lineCount"), part.get("firstLine")), (Some(&expected), Some(&json!(4)), Some(&json!(1))));
    assert_eq!((part.get("isShown"), part.get("isEvaluating"), part.get("isContextMenuOpen")), (Some(&json!(false)), Some(&json!(false)), Some(&json!(false))));
    let rows = part.get("contextMenu").and_then(Value::as_array).into_iter().flatten();
    let labels: Vec<String> = rows.map(|row| text_in(row, "label")).filter(|label| !label.is_empty()).collect();
    assert_eq!(labels, ["Cut", "Copy", "Paste", "Clear All"]);
}

/// Covers IMMEDIATE-005 with AGENTS.md rule 30: a debugger that gives a hundred members and does not say how many there are leaves open whether there are more.
/// A line below them says so.
#[test]
fn run_last_line_when_the_number_of_members_is_not_known_should_say_that_there_can_be_more() {
    // Arrange
    let (shell, _program) = ImmediateShell::paused().expect("the program pauses");
    shell.fake_adapter.set_values("many", &["Count = 250"]);
    shell.fake_adapter.set_value_members("many", 9);
    let first_hundred: Vec<Value> = (0..100).map(|index| member(&format!("[{index}]"), "0")).collect();
    shell.fake_adapter.answer_set_with(9, json!({"variables": first_hundred}));

    // Act
    let written = shell.enter("many");

    // Assert
    assert_eq!(written.get(101), Some(&line("    [99]: 0", "answer")));
    assert_eq!(written.get(102).map(|(_, kind)| kind.as_str()), Some("message"), "nothing says that there can be more: {:?}", written.last());
}
