//! Integration tests for the commands that say what a breakpoint does (BREAKPOINT-087), for what agents need to switch such a breakpoint on (BREAKPOINT-088),
//! and for what the state tells of it (BREAKPOINT-089).

use std::collections::BTreeSet;

use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, StateRegistry};
use serde_json::{Map, Value, json};

use crate::breakpoints_shell::{BreakpointsShell, CART};

/// Sets or clears the conditions.
const CONDITIONS: &str = "debug.set-breakpoint-conditions";
/// Sets or clears the message.
const ACTION: &str = "debug.set-breakpoint-action";
/// Says whether the breakpoint is switched off once hit.
const ONCE_HIT: &str = "debug.set-breakpoint-once-hit";
/// Says which breakpoint has to be hit before.
const DEPENDENCY: &str = "debug.set-breakpoint-dependency";

/// The agent of the tests.
const AGENT: CommandOrigin = CommandOrigin::Agent(None);

/// A command with the arguments that a test gives it besides the place, and what the test expects of it.
type Case<'pairs, Expected> = (&'static str, &'pairs [(&'pairs str, &'pairs str)], Expected);

/// Returns the shell with breakpoints on the lines 4, 5 and 7 of its file.
fn shell_with_breakpoints() -> Result<BreakpointsShell, String> {
    let shell = BreakpointsShell::new()?;
    for line in [4, 5, 7] {
        shell.run_at("debug.set-breakpoint", &shell.cart(), line);
    }
    Ok(shell)
}

/// Runs the command `id` for `line` of the file of `shell`, with the arguments `pairs` besides.
fn run_on(shell: &BreakpointsShell, id: &'static str, line: u32, pairs: &[(&str, &str)]) -> CommandOutcome {
    let (file, line_text) = (shell.cart().to_string_lossy().into_owned(), line.to_string());
    let mut arguments = vec![("file", file.as_str()), ("line", line_text.as_str())];
    arguments.extend_from_slice(pairs);
    shell.run(id, &arguments)
}

/// Returns what the state tells of the settings of the breakpoint on `line`, without what it tells of every breakpoint.
fn settings_on(shell: &BreakpointsShell, line: u32) -> Map<String, Value> {
    settings_of(shell, |entry| entry.get("line") == Some(&json!(line)))
}

/// Returns the same for the breakpoint that begins at `character` of line 5.
fn settings_at(shell: &BreakpointsShell, character: u32) -> Map<String, Value> {
    settings_of(shell, |entry| (entry.get("line"), entry.get("character")) == (Some(&json!(5)), Some(&json!(character))))
}

/// Returns the same for the first breakpoint whose entry `is_wanted`.
fn settings_of(shell: &BreakpointsShell, is_wanted: impl Fn(&Value) -> bool) -> Map<String, Value> {
    let entry = shell.breakpoints().into_iter().find(is_wanted);
    let mut fields = entry.as_ref().and_then(Value::as_object).cloned().unwrap_or_default();
    fields.retain(|name, _| !["file", "line", "character", "isEnabled", "binding", "hits"].contains(&name.as_str()));
    fields
}

/// Covers BREAKPOINT-032, BREAKPOINT-034, BREAKPOINT-085, BREAKPOINT-087 and BREAKPOINT-089: each command sets all that it is about and nothing else, and
/// without its arguments clears it.
#[test]
fn commands_when_their_arguments_make_sense_should_set_and_clear_what_they_are_about() {
    // Arrange
    let shell = shell_with_breakpoints().expect("the shell can be set up");
    let cart = shell.cart().to_string_lossy().into_owned();
    let cases: [Case<'_, Value>; 9] = [
        (CONDITIONS, &[("expression", "total == 3")], json!({ "expression": "total == 3", "when": "isTrue" })),
        (CONDITIONS, &[("expression", "total"), ("when", "hasChanged")], json!({ "expression": "total", "when": "hasChanged" })),
        (CONDITIONS, &[("hits", "equal"), ("count", "3")], json!({ "hitCondition": { "hits": "equal", "count": 3 } })),
        (CONDITIONS, &[("hits", "multiple"), ("count", "2")], json!({ "hitCondition": { "hits": "multiple", "count": 2 } })),
        (
            CONDITIONS,
            &[("expression", "isFull"), ("when", "isTrue"), ("hits", "atLeast"), ("count", "2")],
            json!({ "expression": "isFull", "when": "isTrue", "hitCondition": { "hits": "atLeast", "count": 2 } }),
        ),
        (ACTION, &[("message", "total {total}")], json!({ "message": "total {total}", "continue": true })),
        (ACTION, &[("message", "in $FUNCTION"), ("continue", "false")], json!({ "message": "in $FUNCTION", "continue": false })),
        (ONCE_HIT, &[("on", "true")], json!({ "isDisabledOnceHit": true })),
        (DEPENDENCY, &[("awaitedFile", &cart), ("awaitedLine", "7")], json!({ "waitsFor": { "file": cart, "line": 7 } })),
    ];

    for (command, arguments, expected) in cases {
        // Act
        let outcome = run_on(&shell, command, 5, arguments);
        let set = settings_on(&shell, 5);
        let cleared = run_on(&shell, command, 5, &[]);

        // Assert
        assert_eq!((outcome, cleared), (CommandOutcome::Completed, CommandOutcome::Completed), "{command} {arguments:?}, status: {}", shell.status());
        assert_eq!(Value::Object(set), expected, "{command} {arguments:?}");
        assert_eq!((settings_on(&shell, 5), settings_on(&shell, 7)), (Map::new(), Map::new()), "{command} {arguments:?}");
    }
}

/// Covers BREAKPOINT-080 and BREAKPOINT-087: a command leaves what the others are about as it is.
#[test]
fn commands_when_a_breakpoint_has_other_settings_should_leave_them() {
    // Arrange
    let shell = shell_with_breakpoints().expect("the shell can be set up");
    run_on(&shell, CONDITIONS, 5, &[("expression", "isFull")]);

    // Act
    run_on(&shell, ACTION, 5, &[("message", "full")]);
    run_on(&shell, ONCE_HIT, 5, &[("on", "true")]);
    run_on(&shell, CONDITIONS, 5, &[]);

    // Assert
    assert_eq!(Value::Object(settings_on(&shell, 5)), json!({ "message": "full", "continue": true, "isDisabledOnceHit": true }));
}

/// Covers BREAKPOINT-080, BREAKPOINT-084, BREAKPOINT-086 and BREAKPOINT-087: what makes no sense is refused with a reason that repeats nothing of it, and
/// nothing changes.
#[test]
fn commands_when_their_arguments_make_no_sense_should_say_why_and_change_nothing() {
    // Arrange
    let shell = shell_with_breakpoints().expect("the shell can be set up");
    let cart = shell.cart().to_string_lossy().into_owned();
    run_on(&shell, DEPENDENCY, 7, &[("awaitedFile", &cart), ("awaitedLine", "5")]);
    let long = "x".repeat(4_097);
    let cases: [Case<'_, &str>; 19] = [
        (CONDITIONS, &[("expression", " ")], "empty"),
        (CONDITIONS, &[("expression", &long)], "4,096"),
        (CONDITIONS, &[("expression", "secret\nvalue")], "control character"),
        (CONDITIONS, &[("expression", "secret"), ("when", "sometimes")], "isTrue or hasChanged"),
        (CONDITIONS, &[("when", "isTrue")], "without an expression"),
        (CONDITIONS, &[("hits", "equal")], "go together"),
        (CONDITIONS, &[("count", "3")], "go together"),
        (CONDITIONS, &[("hits", "secret"), ("count", "3")], "equal, multiple or atLeast"),
        (CONDITIONS, &[("hits", "equal"), ("count", "0")], "1 or more"),
        (CONDITIONS, &[("hits", "equal"), ("count", "secret")], "whole number"),
        (ACTION, &[("message", "{secret")], "brace"),
        (ACTION, &[("message", "secret {}")], "brace"),
        (ACTION, &[("message", "at $ADDRESS")], "$ADDRESS"),
        (ACTION, &[("continue", "false")], "without a message"),
        (ACTION, &[("message", "secret"), ("continue", "maybe")], "true or false"),
        (ONCE_HIT, &[("on", "secret")], "true or false"),
        (DEPENDENCY, &[("awaitedFile", &cart)], "go together"),
        (DEPENDENCY, &[("awaitedFile", &cart), ("awaitedLine", "1")], "No breakpoint begins on line 1"),
        (DEPENDENCY, &[("awaitedFile", &cart), ("awaitedLine", "7")], "wait for itself"),
    ];

    for (command, arguments, reason) in cases {
        // Act
        let outcome = run_on(&shell, command, 5, arguments);

        // Assert
        let CommandOutcome::Failed { message } = outcome else { panic!("{command} {arguments:?}: {outcome:?}") };
        assert!(message.contains(reason), "{command} {arguments:?}: {message}");
        assert!(!message.contains("secret") && !message.contains("Cart"), "{command} {arguments:?}: {message}");
        assert_eq!(settings_on(&shell, 5), Map::new(), "{command} {arguments:?}");
    }
}

/// Covers BREAKPOINT-053 and BREAKPOINT-087: a line without a breakpoint is refused, and a breakpoint that is deleted sets the one free that waits for it.
#[test]
fn commands_when_a_breakpoint_is_gone_should_refuse_its_line_and_free_what_waits_for_it() {
    // Arrange
    let shell = shell_with_breakpoints().expect("the shell can be set up");
    let cart = shell.cart().to_string_lossy().into_owned();
    run_on(&shell, DEPENDENCY, 5, &[("awaitedFile", &cart), ("awaitedLine", "7")]);

    // Act
    shell.run_at("debug.remove-breakpoint", &shell.cart(), 7);
    let outcomes = [CONDITIONS, ACTION, ONCE_HIT, DEPENDENCY].map(|command| run_on(&shell, command, 7, &[]));

    // Assert
    assert_eq!(settings_on(&shell, 5), Map::new());
    let is_refused = |outcome: &CommandOutcome| matches!(outcome, CommandOutcome::Failed { message } if message.contains("No breakpoint begins on line 7"));
    assert!(outcomes.iter().all(is_refused), "outcomes: {outcomes:?}");
}

/// Covers BREAKPOINT-052 and BREAKPOINT-088: an agent needs Run Programs to switch a breakpoint on that evaluates or writes something, with either command,
/// and nothing to switch it off or for one that does neither.
#[test]
fn enable_and_switch_when_a_breakpoint_runs_code_should_need_run_programs_of_an_agent() {
    // Arrange
    let shell = shell_with_breakpoints().expect("the shell can be set up");
    run_on(&shell, CONDITIONS, 4, &[("expression", "isFull")]);
    run_on(&shell, ACTION, 5, &[("message", "here")]);
    run_on(&shell, CONDITIONS, 7, &[("hits", "equal"), ("count", "3")]);

    for command in ["debug.enable-breakpoint", "debug.switch-breakpoint"] {
        for (line, runs_code) in [(4, true), (5, true), (7, false)] {
            // Act
            let switched_off = run_as_agent(&shell, "debug.disable-breakpoint", line, &[]);
            let without = run_as_agent(&shell, command, line, &[]);
            let is_on_without = shell.lines().contains(&(u64::from(line), true));
            shell.run_at("debug.disable-breakpoint", &shell.cart(), line);
            let with = run_as_agent(&shell, command, line, &["Run Programs"]);

            // Assert
            assert_eq!((switched_off, with), (CommandOutcome::Completed, CommandOutcome::Completed), "{command}, line {line}");
            assert_eq!(is_on_without, !runs_code, "{command}, line {line}: {without:?}");
            let is_refused = matches!(&without, CommandOutcome::Failed { message } if message.contains("Run Programs"));
            assert_eq!(is_refused, runs_code, "{command}, line {line}: {without:?}");
            assert!(shell.lines().contains(&(u64::from(line), true)), "{command}, line {line}");
        }
    }
}

/// Covers BREAKPOINT-088: Ctrl+F9 for a breakpoint that is on switches it off, which needs nothing.
#[test]
fn switch_when_a_breakpoint_that_runs_code_is_on_should_need_nothing_of_an_agent() {
    // Arrange
    let shell = shell_with_breakpoints().expect("the shell can be set up");
    run_on(&shell, ACTION, 5, &[("message", "here")]);

    // Act
    let outcome = run_as_agent(&shell, "debug.switch-breakpoint", 5, &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(shell.lines(), [(4, true), (5, false), (7, true)]);
}

/// Covers BREAKPOINT-089: when an agent may not use the file of the breakpoint that another one waits for, the state does not tell it that there is one.
#[test]
fn state_when_the_awaited_breakpoint_is_in_another_folder_should_not_name_it_to_an_agent() {
    // Arrange
    let shell = shell_with_breakpoints().expect("the shell can be set up");
    let outside = shell.files.write("Till/Till.cs", CART);
    shell.run_at("debug.set-breakpoint", &outside, 5);
    let awaited = outside.to_string_lossy().into_owned();
    run_on(&shell, DEPENDENCY, 5, &[("awaitedFile", &awaited), ("awaitedLine", "5")]);

    // Act
    let read = |origin| {
        let state = shell.context.update(|app| CommandDispatcher::run_for(app, origin, |run_app| StateRegistry::read(run_app, "debug.breakpoints")));
        state.map_or_default(|state| state.to_string())
    };

    // Assert
    let (for_the_user, for_the_agent) = (read(CommandOrigin::User), read(AGENT));
    assert!(for_the_user.contains("waitsFor"), "state: {for_the_user}");
    assert!(for_the_agent.contains("Cart.cs") && !for_the_agent.contains("waitsFor") && !for_the_agent.contains("Till"), "state: {for_the_agent}");
}

/// Covers BREAKPOINT-105: with the character each command acts on the breakpoint that begins there alone, and without it on all of the line.
#[test]
fn commands_when_the_character_is_given_should_change_that_breakpoint_alone() {
    // Arrange
    let shell = shell_with_breakpoints().expect("the shell can be set up");
    shell.set_on_part(5, 12, 14);
    let cart = shell.cart().to_string_lossy().into_owned();
    let cases: [Case<'_, ()>; 4] = [
        (CONDITIONS, &[("expression", "isFull")], ()),
        (ACTION, &[("message", "here")], ()),
        (ONCE_HIT, &[("on", "true")], ()),
        (DEPENDENCY, &[("awaitedFile", &cart), ("awaitedLine", "7")], ()),
    ];
    let are_plain = || (settings_at(&shell, 9).is_empty(), settings_at(&shell, 12).is_empty());

    for (command, arguments, ()) in cases {
        // Act
        let outcome = run_on(&shell, command, 5, &[arguments, &[("character", "12")]].concat());
        let after_one = are_plain();
        run_on(&shell, command, 5, arguments);
        let after_all = are_plain();
        run_on(&shell, command, 5, &[]);

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "{command}, status: {}", shell.status());
        assert_eq!((after_one, after_all, are_plain()), ((true, false), (false, false), (true, true)), "{command}");
    }
}

/// Covers BREAKPOINT-105: a character at which no breakpoint begins, or that is no number from one on, is refused, and nothing changes.
#[test]
fn commands_when_no_breakpoint_begins_at_the_character_should_refuse_it() {
    // Arrange
    let shell = shell_with_breakpoints().expect("the shell can be set up");

    for character in ["10", "0", "somewhere"] {
        // Act
        let outcome = run_on(&shell, ONCE_HIT, 5, &[("on", "true"), ("character", character)]);

        // Assert
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains("character")), "character {character}: {outcome:?}");
        assert_eq!(settings_on(&shell, 5), Map::new(), "character {character}");
    }
}

/// Covers BREAKPOINT-105: a character without a file and a line names nothing.
#[test]
fn commands_when_the_character_stands_alone_should_refuse_it() {
    // Arrange
    let shell = shell_with_breakpoints().expect("the shell can be set up");
    shell.open_cart();
    shell.put_caret("count");

    // Act
    let outcome = shell.run(ONCE_HIT, &[("on", "true"), ("character", "9")]);

    // Assert
    assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains("character")), "outcome: {outcome:?}");
    assert_eq!(settings_on(&shell, 5), Map::new());
}

/// Covers BREAKPOINT-105: the breakpoint that another one waits for can be named with its character. That it is this one and not the first of the line shows in
/// that the first may wait for line 7 then, which would be a circle otherwise.
#[test]
fn set_dependency_when_the_awaited_character_is_given_should_wait_for_that_breakpoint() {
    // Arrange
    let shell = shell_with_breakpoints().expect("the shell can be set up");
    shell.set_on_part(5, 12, 14);
    let cart = shell.cart().to_string_lossy().into_owned();
    let wait_for = |character| run_on(&shell, DEPENDENCY, 7, &[("awaitedFile", &cart), ("awaitedLine", "5"), ("awaitedCharacter", character)]);

    // Act
    let refused = wait_for("11");
    let outcome = wait_for("12");
    let first = run_on(&shell, DEPENDENCY, 5, &[("character", "9"), ("awaitedFile", &cart), ("awaitedLine", "7")]);
    let alone = run_on(&shell, DEPENDENCY, 7, &[("awaitedCharacter", "12")]);

    // Assert
    assert!(matches!(refused, CommandOutcome::Failed { .. }), "outcome: {refused:?}");
    assert_eq!((outcome, first), (CommandOutcome::Completed, CommandOutcome::Completed), "status: {}", shell.status());
    assert!(matches!(alone, CommandOutcome::Failed { .. }), "outcome: {alone:?}");
    assert!(settings_on(&shell, 7).contains_key("waitsFor") && settings_at(&shell, 9).contains_key("waitsFor"));
}

/// Runs the command `id` for `line` of the file of `shell` for an agent, to which the user has given exactly the permissions called `names_on`.
fn run_as_agent(shell: &BreakpointsShell, id: &'static str, line: u32, names_on: &[&'static str]) -> CommandOutcome {
    let arguments = CommandArguments::default().with("file", shell.cart().to_string_lossy()).with("line", line.to_string());
    let given: BTreeSet<&'static str> = names_on.iter().copied().collect();
    let run = |app: &mut gpui::App| CommandDispatcher::run(CommandId::new(id), &arguments, app);
    let outcome = shell.context.update(|app| CommandDispatcher::run_with_permissions(app, AGENT, given, run));
    shell.context.run_until_parked();
    outcome
}
