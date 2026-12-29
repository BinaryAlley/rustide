//! Integration tests for the permissions that an agent needs for each command of the variables windows (VARIABLES-052, VARIABLES-069, VARIABLES-095,
//! VARIABLES-121, VARIABLES-124, MCPOPTIONS-040, MCPOPTIONS-043).

use gpui::ClipboardItem;
use rustide_commands::CommandOutcome;
use rustide_debug_adapter::{AdapterRequest, fixtures::FakeDebuggedProgram};
use rustide_user_interface::{READ_PROGRAM_OUTPUT, READ_THE_CLIPBOARD, RUN_PROGRAMS};
use serde_json::{Value, json};

use crate::{
    variables_shell::{AUTOS, LOCALS, failure, plain, with_members},
    watch_shell::{SECOND_WATCH, WATCH, WatchShell},
};

/// The permission to read what a program holds.
const READ: &str = READ_PROGRAM_OUTPUT.name;

/// The permission to run code of a program.
const RUN: &str = RUN_PROGRAMS.name;

/// The permission to read the clipboard.
const CLIPBOARD: &str = READ_THE_CLIPBOARD.name;

/// A command with its arguments and the names of the permissions that the spec says an agent needs. `{one}` stands for the row of the watch `one`, and
/// `{basket}` for the row of the variable `basket` in Locals.
type Need = (&'static str, &'static [(&'static str, &'static str)], &'static [&'static str]);

/// The window argument for Watch 1.
const IN_WATCH: (&str, &str) = ("window", "watch-1");

/// The window argument for Locals.
const IN_LOCALS: (&str, &str) = ("window", "locals");

/// The commands that need a permission (VARIABLES-069, VARIABLES-124).
const NEEDS: [Need; 19] = [
    ("watch.add", &[("expression", "three"), IN_WATCH], &[RUN]),
    ("watch.change", &[("row", "{one}"), ("expression", "three"), IN_WATCH], &[RUN]),
    ("watch.evaluate", &[("row", "{one}"), IN_WATCH], &[RUN]),
    ("watch.move", &[("row", "{one}"), IN_WATCH], &[READ]),
    ("watch.remove", &[("row", "{one}"), IN_WATCH], &[READ]),
    ("watch.add-text", &[("text", "three\nfour"), IN_WATCH], &[RUN]),
    ("watch.paste", &[IN_WATCH], &[RUN, CLIPBOARD]),
    ("watch.edit", &[("row", "new"), ("text", "four"), IN_WATCH], &[RUN, READ]),
    ("watch.apply-edit", &[IN_WATCH], &[RUN]),
    ("watch.cancel-edit", &[IN_WATCH], &[READ]),
    ("watch.clear", &[IN_WATCH], &[READ]),
    ("variables.select-row", &[("row", "{basket}"), IN_LOCALS], &[READ]),
    ("variables.toggle-row", &[("row", "{basket}"), IN_LOCALS], &[READ, RUN]),
    ("variables.select-all", &[IN_LOCALS], &[READ]),
    ("variables.collapse-parent", &[IN_LOCALS], &[READ]),
    ("variables.copy", &[IN_LOCALS], &[READ]),
    ("variables.copy-value", &[IN_LOCALS], &[READ]),
    ("variables.edit-value", &[("row", "{total}"), IN_LOCALS], &[READ, RUN]),
    ("variables.add-watch", &[("row", "{basket}"), IN_LOCALS], &[READ, RUN]),
];

/// The commands that need none.
const HARMLESS: [Need; 5] = [
    ("view.watch-2", &[], &[]),
    ("view.autos", &[], &[]),
    ("variables.toggle-hexadecimal", &[], &[]),
    ("variables.move-column", &[("column", "type"), ("before", "value")], &[]),
    ("variables.set-column-width", &[("column", "name"), ("width", "300")], &[]),
];

/// Pauses a program with two watches in Watch 1, of which the first has the open text box of an agent, and with an open row in Locals whose member is
/// selected. An agent is connected that has no permission.
///
/// # Errors
///
/// Returns what could not be set up.
fn prepared() -> Result<(WatchShell, FakeDebuggedProgram), String> {
    let (watched, program) = WatchShell::paused()?;
    let shell = &watched.shell;
    for name in ["one", "two", "three", "four", "pasted", "basket"] {
        watched.knows_variable(name, &["1"]);
    }
    watched.knows_settable("total", "int", &["4"]);
    shell.fake_adapter.set_variables(7, vec![plain("Label", "\"pear\"", "string")]);
    shell.fake_adapter.set_variables(1, vec![plain("total", "4", "int"), with_members("basket", "Basket", 7, 1)]);
    watched.pause(&program)?;
    watched.add("one");
    watched.add("two");
    shell.toggle("basket");
    shell.run("variables.select-row", &[("row", &shell.id_of("Label")), ("window", "locals")]);
    shell.context.write_to_clipboard(ClipboardItem::new_string("pasted".to_owned()));
    shell.connect_agent(&[READ, RUN]);
    let opened = shell.run_for_agent("watch.edit", &[("row", &watched.id_of("one")), ("text", "three"), ("window", "watch-1")]);
    shell.permit(&[]);
    if opened == CommandOutcome::Completed && watched.settle() { Ok((watched, program)) } else { Err(format!("no text box opens: {opened:?}")) }
}

/// Runs the command of `need` as the agent.
fn run(watched: &WatchShell, (command, arguments, _): Need) -> CommandOutcome {
    let row = |value: &str| match value {
        "{one}" => watched.id_of("one"),
        "{basket}" => watched.shell.id_of("basket"),
        "{total}" => watched.shell.id_of("total"),
        other => other.to_owned(),
    };
    let values: Vec<(&str, String)> = arguments.iter().map(|(name, value)| (*name, row(value))).collect();
    let pairs: Vec<(&str, &str)> = values.iter().map(|(name, value)| (*name, value.as_str())).collect();
    watched.shell.run_for_agent(command, &pairs)
}

/// Everything that a command could change: the windows, the question, what the language and the debugger were asked, and the clipboard.
type Everything = (Vec<Value>, usize, Vec<AdapterRequest>, String);

/// Returns [`Everything`] as a person sees it.
fn everything(watched: &WatchShell, program: &FakeDebuggedProgram) -> Everything {
    let mut states = watched.window_states();
    states.push(watched.shell.state("shell.question"));
    (states, watched.reader.asked().len(), program.requests(), watched.shell.clipboard())
}

/// Returns every choice of `needs` that is not all of them.
fn incomplete(needs: &[&'static str]) -> Vec<Vec<&'static str>> {
    let mut choices = vec![Vec::new()];
    if needs.len() > 1 {
        choices.extend(needs.iter().map(|name| vec![*name]));
    }
    choices
}

/// Covers VARIABLES-121, VARIABLES-124 and MCPOPTIONS-043: without one of its permissions a command is refused, the refusal names those that are missing and
/// no other, and nothing changes, nor is anything asked of the language or the debugger. Permissions that the command does not need do not help.
#[test]
fn commands_when_a_permission_is_missing_should_name_it_and_change_nothing() {
    // Arrange
    let (watched, program) = prepared().expect("the program is paused");
    let before = everything(&watched, &program);

    for need in NEEDS {
        let (command, _, needs) = need;
        for given in incomplete(needs) {
            let useless = [READ, RUN, CLIPBOARD].into_iter().filter(|name| !needs.contains(name));
            let on: Vec<&str> = given.iter().copied().chain(useless).collect();
            watched.shell.permit(&on);

            // Act
            let outcome = run(&watched, need);
            watched.settle();

            // Assert
            let message = failure(&outcome);
            for name in [READ, RUN, CLIPBOARD] {
                assert_eq!(message.contains(name), !on.contains(&name), "{command} with {on:?}: {message}");
            }
            assert_eq!(everything(&watched, &program), before, "{command} with {on:?}");
        }
    }
}

/// Covers MCPOPTIONS-040: the permission is looked at before anything else, so that the refusal is the same for a row or a window that is not there.
#[test]
fn commands_when_a_permission_is_missing_should_not_tell_whether_the_arguments_are_right() {
    // Arrange
    let (watched, _program) = prepared().expect("the program is paused");

    for need in NEEDS {
        let (command, _, _) = need;

        // Act
        let right = run(&watched, need);
        let wrong = [&[("row", "424242"), ("window", "watch-1")][..], &[("window", "nowhere")], &[]].map(|pairs| watched.shell.run_for_agent(command, pairs));

        // Assert
        assert_eq!(wrong, [right.clone(), right.clone(), right], "{command}");
    }
}

/// Covers VARIABLES-069, VARIABLES-121 and VARIABLES-124: with exactly the permissions that the spec names each command does its work for an agent.
#[test]
fn commands_when_exactly_their_permissions_are_on_should_do_their_work() {
    for need in NEEDS.into_iter().chain(HARMLESS) {
        // Arrange
        let (command, _, needs) = need;
        let (watched, program) = prepared().expect("the program is paused");
        watched.shell.permit(needs);
        let before = everything(&watched, &program);

        // Act
        let outcome = run(&watched, need);
        watched.settle();

        // Assert
        assert!(matches!(outcome, CommandOutcome::Completed | CommandOutcome::Started { .. }), "{command}: {outcome:?}");
        assert_ne!(everything(&watched, &program), before, "{command}");
    }
}

/// Covers VARIABLES-070 and VARIABLES-121: each of the six states has `withheld` in place of all that the program holds, and all of it with the permission.
#[test]
fn states_when_an_agent_reads_them_should_need_only_the_permission_to_read() {
    // Arrange
    let (watched, _program) = prepared().expect("the program is paused");
    let kept = ["rows", "rowCount", "firstRow", "message", "isFetching", "contextMenu", "isContextMenuOpen", "textBox", "emptyRow"];
    let open = ["isShown", "toolbar", "columns", "columnWidths", "areHeadingsDimmed", "isHexadecimal"];

    for state in [WATCH, SECOND_WATCH, "debug.watch-3", "debug.watch-4", LOCALS, AUTOS] {
        // Act
        watched.shell.permit(&[RUN, CLIPBOARD]);
        let without = watched.shell.state_for_agent(state);
        watched.shell.permit(&[READ]);
        let with = watched.shell.state_for_agent(state);

        // Assert
        assert!(without.get("withheld").and_then(Value::as_str).is_some_and(|text| text.contains(READ)), "{state}: {without}");
        assert!(kept.iter().all(|field| without.get(field).is_none()), "{state}: {without}");
        assert!(open.iter().all(|field| without.get(field).is_some_and(|value| *value != Value::Null)), "{state}: {without}");
        assert_eq!((with.get("withheld"), with.get("rows").is_some_and(Value::is_array)), (None, true), "{state}: {with}");
    }
    let rows = watched.shell.state_for_agent(WATCH).get("rowCount").cloned();
    assert_eq!(rows, Some(json!(2)));
}
