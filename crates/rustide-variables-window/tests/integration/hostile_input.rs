//! Hostile-input tests for the commands of the variables windows that `rustide_variables_window` registers: rows, windows and expressions that no well-behaved
//! caller sends (VARIABLES-069, VARIABLES-113, VARIABLES-119, VARIABLES-124, VARIABLES-130, DEBUGRUN-151).

use gpui::ClipboardItem;
use rustide_commands::CommandOutcome;
use rustide_debug_adapter::{AdapterRequest, fixtures::FakeDebuggedProgram};
use rustide_user_interface::{READ_PROGRAM_OUTPUT, READ_THE_CLIPBOARD, RUN_PROGRAMS, StatusMessage};
use serde_json::{Value, json};

use crate::{
    variables_shell::{LOCALS, failure},
    watch_shell::{WATCH, WatchShell, evaluated, question, set_in},
};

/// Every permission that the windows need.
const ALL: [&str; 3] = [READ_PROGRAM_OUTPUT.name, RUN_PROGRAMS.name, READ_THE_CLIPBOARD.name];

/// The argument for Watch 1.
const IN_WATCH: (&str, &str) = ("window", "watch-1");

/// A command with its arguments but for the row, and whether it refuses the empty last row.
type RowCommand<'text> = (&'static str, &'text [(&'text str, &'text str)], bool);

/// Pauses a program with the settable watch `total` in Watch 1, whose text box an agent with every permission has open.
///
/// # Errors
///
/// Returns what could not be set up.
fn prepared() -> Result<(WatchShell, FakeDebuggedProgram), String> {
    let (watched, program) = WatchShell::paused()?;
    watched.knows_settable("total", "int", &["4"]);
    watched.add("total");
    watched.shell.connect_agent(&ALL);
    watched.shell.context.write_to_clipboard(ClipboardItem::new_string("pasted".to_owned()));
    let opened = watched.shell.run_for_agent("watch.edit", &[("row", &watched.id_of("total")), ("text", "typed"), IN_WATCH]);
    if watched.settle() && failure(&opened).is_empty() { Ok((watched, program)) } else { Err(failure(&opened)) }
}

/// Returns `count` lines that are watches of their own.
fn lines(count: usize) -> String {
    vec!["row"; count].join("\n")
}

/// Returns the number of watches in Watch 1.
fn row_count(watched: &WatchShell) -> Option<u64> {
    watched.shell.state(WATCH).get("rowCount").and_then(Value::as_u64)
}

/// Covers VARIABLES-069 and VARIABLES-124: a window that is none is refused by every command, and nothing happens in another one instead.
#[test]
fn commands_when_the_window_is_none_should_change_nothing() {
    // Arrange
    let (watched, program) = prepared().expect("the program is paused");
    let row = watched.id_of("total");
    let long = "watch-1".repeat(10_000);
    let before = (watched.window_states(), program.requests().len(), watched.shell.clipboard());
    let commands: [(&'static str, &[(&str, &str)]); 17] = [
        ("watch.add", &[("expression", "one")]),
        ("watch.change", &[("row", &row), ("expression", "one")]),
        ("watch.evaluate", &[("row", &row)]),
        ("watch.move", &[("row", &row)]),
        ("watch.remove", &[("row", &row)]),
        ("watch.add-text", &[("text", "one")]),
        ("watch.paste", &[]),
        ("watch.edit", &[("row", "new")]),
        ("watch.apply-edit", &[]),
        ("watch.cancel-edit", &[]),
        ("watch.clear", &[]),
        ("variables.select-row", &[("row", &row)]),
        ("variables.toggle-row", &[("row", &row)]),
        ("variables.select-all", &[]),
        ("variables.copy", &[]),
        ("variables.edit-value", &[("row", &row)]),
        ("variables.add-watch", &[("row", &row)]),
    ];

    for (command, pairs) in commands {
        for window in ["", " ", "watch-0", "watch-5", "watch-11", "WATCH-1", "watch-1 ", "watch-1\0", "\u{202E}watch-1", "debug.watch-1", &long] {
            let with_window: Vec<(&str, &str)> = pairs.iter().copied().chain([("window", window)]).collect();

            // Act
            let outcome = watched.shell.run_for_agent(command, &with_window);
            watched.settle();

            // Assert
            assert!(!failure(&outcome).is_empty(), "{command} {:?}: {outcome:?}", window.get(..20).unwrap_or(window));
            assert_eq!((watched.window_states(), program.requests().len(), watched.shell.clipboard()), before, "{command}");
        }
    }
}

/// Covers VARIABLES-069 and VARIABLES-124: a row that is none is refused by every command, also an empty one, which is not the same as none given. The empty
/// last row can neither be changed, evaluated, moved nor removed.
#[test]
fn commands_when_the_row_is_none_should_change_nothing() {
    // Arrange
    let (watched, program) = prepared().expect("the program is paused");
    let long = "1".repeat(100_000);
    let before = (watched.window_states(), program.requests().len());
    let commands: [RowCommand<'_>; 9] = [
        ("watch.change", &[("expression", "one"), IN_WATCH], true),
        ("watch.evaluate", &[IN_WATCH], true),
        ("watch.move", &[IN_WATCH], true),
        ("watch.remove", &[IN_WATCH], true),
        ("watch.edit", &[IN_WATCH], false),
        ("variables.select-row", &[IN_WATCH], false),
        ("variables.toggle-row", &[IN_WATCH], true),
        ("variables.edit-value", &[IN_WATCH], false),
        ("variables.add-watch", &[IN_WATCH], true),
    ];

    for (command, pairs, is_new_refused) in commands {
        let new = is_new_refused.then_some("new");
        for row in ["", " ", "-1", "0.5", "18446744073709551616", "424242", "NEW", "new\0", "\u{202E}1", &long].into_iter().chain(new) {
            let with_row: Vec<(&str, &str)> = pairs.iter().copied().chain([("row", row)]).collect();

            // Act
            let outcome = watched.shell.run_for_agent(command, &with_row);
            watched.settle();

            // Assert
            assert!(!failure(&outcome).is_empty(), "{command} {:?}: {outcome:?}", row.get(..20).unwrap_or(row));
            assert_eq!((watched.window_states(), program.requests().len()), before, "{command} {:?}", row.get(..20).unwrap_or(row));
        }
    }
}

/// Covers VARIABLES-113, VARIABLES-119 and VARIABLES-124: a window takes 1,000 watches and not one more, whichever way it comes.
#[test]
fn commands_when_the_window_is_full_should_add_nothing() {
    // Arrange
    let watched = WatchShell::new().expect("the shell can be set up");
    watched.shell.connect_agent(&ALL);
    let filled: Vec<CommandOutcome> =
        [100; 9].into_iter().chain([99]).map(|count| watched.shell.run_for_agent("watch.add-text", &[("text", &lines(count)), IN_WATCH])).collect();
    watched.shell.context.write_to_clipboard(ClipboardItem::new_string(lines(2)));

    // Act
    let two = ["watch.add-text", "watch.paste"].map(|command| {
        let pairs = if command == "watch.paste" { vec![IN_WATCH] } else { vec![("text", "one\ntwo"), IN_WATCH] };
        failure(&watched.shell.run_for_agent(command, &pairs))
    });
    let before_last = row_count(&watched);
    let last = watched.shell.run_for_agent("watch.add", &[("expression", "last"), IN_WATCH]);
    watched.shell.run_for_agent("watch.edit", &[("row", "new"), ("text", "more"), IN_WATCH]);
    let more = [
        failure(&watched.shell.run_for_agent("watch.add", &[("expression", "more"), IN_WATCH])),
        failure(&watched.shell.run_for_agent("watch.add", &[("expression", "more"), ("before", &watched.id_of("row")), IN_WATCH])),
        failure(&watched.shell.run_for_agent("watch.add-text", &[("text", "more"), IN_WATCH])),
        failure(&watched.shell.run_for_agent("watch.apply-edit", &[IN_WATCH])),
    ];

    // Assert
    assert!(filled.iter().all(|outcome| *outcome == CommandOutcome::Completed), "{filled:?}");
    assert_eq!((before_last, last), (Some(999), CommandOutcome::Completed));
    assert!(two.iter().chain(&more).all(|refusal| refusal.contains("1,000")), "{two:?}, {more:?}");
    assert_eq!(row_count(&watched), Some(1_000));
}

/// Covers VARIABLES-119 and VARIABLES-130: an expression has at most 4,096 characters, counted in UTF-16 units, so that an emoji counts twice, whichever way
/// it comes.
#[test]
fn commands_when_the_expression_is_too_long_should_refuse_it() {
    let (longest, too_long) = ("\u{1F600}".repeat(2_048), format!("{}x", "\u{1F600}".repeat(2_048)));
    for (text, is_taken) in [(&longest, true), (&too_long, false)] {
        for way in ["watch.add", "watch.change", "watch.add-text", "watch.paste", "watch.apply-edit"] {
            // Arrange
            let watched = WatchShell::new().expect("the shell can be set up");
            watched.add("one");
            watched.shell.connect_agent(&ALL);
            watched.shell.context.write_to_clipboard(ClipboardItem::new_string(text.clone()));
            let row = watched.id_of("one");
            watched.shell.run_for_agent("watch.edit", &[("row", &row), ("text", text), IN_WATCH]);
            let before = watched.window_states();
            let pairs: &[(&str, &str)] = match way {
                "watch.add" => &[("expression", text), IN_WATCH],
                "watch.change" => &[("row", &row), ("expression", text), IN_WATCH],
                "watch.add-text" => &[("text", text), IN_WATCH],
                _ => &[IN_WATCH],
            };

            // Act
            let outcome = watched.shell.run_for_agent(way, pairs);

            // Assert
            assert_eq!(failure(&outcome).contains("4,096"), !is_taken, "{way}: {outcome:?}");
            assert_eq!(watched.window_states() == before, !is_taken, "{way}");
        }
    }
}

/// Covers VARIABLES-113: 100 lines are added, empty ones between them do not count, and with one line more nothing is.
#[test]
fn add_text_when_there_are_a_hundred_lines_should_add_them_and_not_one_more() {
    for command in ["watch.add-text", "watch.paste"] {
        for (count, expected) in [(100, 100), (101, 0)] {
            // Arrange
            let watched = WatchShell::new().expect("the shell can be set up");
            watched.shell.connect_agent(&ALL);
            let text = format!("\n \n{}\r\n\t\r\n", lines(count).replace('\n', "\r\n\n"));
            watched.shell.context.write_to_clipboard(ClipboardItem::new_string(text.clone()));
            let pairs = if command == "watch.paste" { vec![IN_WATCH] } else { vec![("text", text.as_str()), IN_WATCH] };

            // Act
            let outcome = watched.shell.run_for_agent(command, &pairs);

            // Assert
            assert_eq!(failure(&outcome).contains("100"), expected == 0, "{command} {count}: {outcome:?}");
            assert_eq!(row_count(&watched), Some(expected), "{command} {count}");
        }
    }
}

/// Covers VARIABLES-067, VARIABLES-119 and VARIABLES-130: control characters and marks that turn the direction of writing do not reach the names that are
/// shown, so that no expression looks like another one or like several rows.
#[test]
fn add_when_the_expression_has_control_and_direction_characters_should_show_none() {
    // Arrange
    let watched = WatchShell::new().expect("the shell can be set up");
    watched.shell.connect_agent(&ALL);
    let marks = ['\u{202A}', '\u{202B}', '\u{202C}', '\u{202D}', '\u{202E}', '\u{2066}', '\u{2067}', '\u{2068}', '\u{2069}', '\u{200E}', '\u{200F}'];
    let controls = ['\0', '\u{7}', '\u{1B}', '\u{7F}', '\u{85}', '\r', '\n', '\t'];

    for character in marks.into_iter().chain(controls) {
        // Act
        let outcome = watched.shell.run_for_agent("watch.add", &[("expression", &format!("to{character}tal")), IN_WATCH]);

        // Assert
        let names = watched.names();
        let name = names.last().cloned().unwrap_or_default();
        assert_eq!(outcome, CommandOutcome::Completed, "{character:?}");
        assert_eq!(name, if marks.contains(&character) { "total" } else { "to tal" }, "{character:?}");
    }
}

/// Returns texts that would end the debugger, or that it would misread, with what each has (DEBUGRUN-151).
fn deadly() -> Vec<(&'static str, String)> {
    vec![
        ("an emoji outside of a text", "total + \u{1F600}".to_owned()),
        ("half an emoji", r#""\ud83d""#.to_owned()),
        ("the other half", r#""\ude00""#.to_owned()),
        ("101 brackets", format!("{}1{}", "(".repeat(101), ")".repeat(101))),
        ("101 open brackets", "[".repeat(101)),
        ("501 parts", format!("1{}", "+1".repeat(250))),
        ("a text with a dollar sign", r#"$"{total}""#.to_owned()),
        ("a directive", "#line 1".to_owned()),
    ]
}

/// Covers DEBUGRUN-151 and VARIABLES-121: a watch that would end the debugger is never sent, whatever plan the language makes of it. Its row says why, without
/// the text.
#[test]
fn add_when_the_text_would_end_the_debugger_should_not_send_it() {
    for (case, text) in deadly() {
        // Arrange
        let (watched, program) = WatchShell::paused().expect("the program is paused");
        watched.shell.connect_agent(&ALL);
        watched.knows_variable(&text, &["1"]);

        // Act
        let outcome = watched.shell.run_for_agent("watch.add", &[("expression", &text), IN_WATCH]);
        watched.settle();

        // Assert
        let row = watched.shell.rows(WATCH).first().cloned().unwrap_or_default();
        let value = row.get("value").and_then(Value::as_str).unwrap_or_default();
        assert_eq!((outcome, evaluated(&program)), (CommandOutcome::Completed, Vec::new()), "{case}");
        assert_eq!(row.get("isError"), Some(&json!(true)), "{case}: {row}");
        assert!(!value.is_empty() && !value.contains(&text), "{case}: {value}");
    }
}

/// Covers DEBUGRUN-151, VARIABLES-092 and VARIABLES-121: neither is a new value, nor is anything set. Why is told without the text.
#[test]
fn apply_when_the_value_would_end_the_debugger_should_not_send_it() {
    for (case, text) in deadly() {
        // Arrange
        let (watched, program) = WatchShell::paused().expect("the program is paused");
        watched.shell.connect_agent(&ALL);
        watched.knows_settable("total", "int", &["4"]);
        watched.takes("total", &text);
        let row = watched.shell.id_of("total");
        let opened = watched.shell.run_for_agent("variables.edit-value", &[("row", &row), ("text", &text), ("window", "locals")]);

        // Act
        watched.shell.run_for_agent("watch.apply-edit", &[("window", "locals")]);
        watched.settle();

        // Assert
        let told = format!("{} {}", question(&watched).unwrap_or_default(), watched.shell.context.read(StatusMessage::text));
        let is_sent = |request: &AdapterRequest| format!("{request:?}").contains(&format!("{text:?}"));
        assert_eq!((opened, set_in(&program)), (CommandOutcome::Completed, Vec::new()), "{case}");
        assert!(!program.requests().iter().any(is_sent), "{case}");
        assert!(told.trim().len() > 1 && !told.contains(&text), "{case}: {told}");
        assert_eq!(watched.shell.rows(LOCALS).len(), 1, "{case}");
    }
}

/// Covers DEBUGRUN-151: what is just within the limits, or harmless where it stands, is sent as it was typed.
#[test]
fn add_when_the_text_is_within_the_limits_should_send_it() {
    let (nested, parts) = (format!("{}1{}", "(".repeat(100), ")".repeat(100)), format!("1{}", "+1".repeat(249)));
    for text in [nested.as_str(), &parts, "\"\u{1F600}\"", r#""\ud83d\ude00""#] {
        // Arrange
        let (watched, program) = WatchShell::paused().expect("the program is paused");
        watched.shell.connect_agent(&ALL);
        watched.knows_variable(text, &["1"]);

        // Act
        watched.shell.run_for_agent("watch.add", &[("expression", text), IN_WATCH]);
        watched.settle();

        // Assert
        assert_eq!(evaluated(&program), [text]);
    }
}

/// Covers DEBUGRUN-151 and VARIABLES-119: the character NUL, at which the debugger stops reading, never reaches it.
#[test]
fn add_when_the_expression_has_a_nul_should_not_send_that() {
    // Arrange
    let (watched, program) = WatchShell::paused().expect("the program is paused");
    watched.shell.connect_agent(&ALL);
    for text in ["to\0tal", "to tal", "total"] {
        watched.knows_variable(text, &["1"]);
    }

    // Act
    watched.shell.run_for_agent("watch.add", &[("expression", "to\0tal"), IN_WATCH]);
    watched.settle();

    // Assert
    assert_eq!(watched.names().len(), 1);
    assert!(!evaluated(&program).iter().any(|expression| expression.contains('\0')), "{:?}", evaluated(&program));
}
