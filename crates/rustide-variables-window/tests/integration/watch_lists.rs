//! Integration tests for the lists of Watch 1 to Watch 4 and the commands that change them (VARIABLES-110, VARIABLES-111, VARIABLES-119, VARIABLES-124).

use std::collections::BTreeSet;

use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, StateRegistry};
use serde_json::{Value, json};

use crate::{
    variables_shell::{LOCALS, VariablesShell, text_in},
    watch_shell::{SECOND_WATCH, WATCH, WatchShell},
};

/// A command with its arguments and what its refusal says.
type RefusedCall<'call> = (&'static str, &'call [(&'call str, &'call str)], &'call str);

/// Returns a shell without a session whose Watch 1 has `expressions`.
///
/// # Errors
///
/// Returns what could not be set up or added.
fn with_watches(expressions: &[&str]) -> Result<WatchShell, String> {
    let watched = WatchShell::new()?;
    for expression in expressions {
        let outcome = watched.add(expression);
        if outcome != CommandOutcome::Completed {
            return Err(format!("{expression} is not added: {outcome:?}"));
        }
    }
    Ok(watched)
}

/// Returns the names of the selected rows of Watch 1.
fn selected(watched: &WatchShell) -> Vec<String> {
    watched.shell.rows(WATCH).iter().filter(|row| row.get("isSelected") == Some(&json!(true))).map(|row| text_in(row, "name")).collect()
}

/// Covers VARIABLES-001 and VARIABLES-110: each of the four windows opens with its shortcut and has the columns and the toolbar of Locals.
#[test]
fn windows_when_opened_by_their_shortcuts_should_be_built_like_locals() {
    // Arrange
    let mut shell = VariablesShell::new().expect("the shell can be set up");
    let mut window = shell.open_window();
    let locals = shell.state(LOCALS);
    let field = |state: &Value, name: &str| state.get(name).cloned();

    for (keys, state) in
        [("ctrl-d w", "debug.watch-1"), ("ctrl-alt-w 2", "debug.watch-2"), ("ctrl-alt-w 3", "debug.watch-3"), ("ctrl-alt-w 4", "debug.watch-4")]
    {
        // Act
        let before = field(&shell.state(state), "isShown");
        window.simulate_keystrokes(keys);
        window.run_until_parked();

        // Assert
        let opened = shell.state(state);
        assert_eq!((before, field(&opened, "isShown")), (Some(json!(false)), Some(json!(true))), "{keys}");
        for shared in ["columns", "toolbar"] {
            assert_eq!(field(&opened, shared), field(&locals, shared), "{state}: {shared}");
        }
    }
}

/// Covers VARIABLES-111 and VARIABLES-085: without a session watches are kept in the order in which they were added, the same one twice, without a value.
#[test]
fn add_when_there_is_no_session_should_keep_the_watches_without_values() {
    // Arrange
    let watched = with_watches(&["total", "basket.Label", "total"]).expect("the watches can be added");

    // Act
    let rows = watched.shell.rows(WATCH);

    // Assert
    assert_eq!(watched.names(), ["total", "basket.Label", "total"]);
    assert!(rows.iter().all(|row| text_in(row, "value").is_empty() && text_in(row, "type").is_empty()), "{rows:?}");
    assert!(rows.iter().all(|row| row.get("isError") == Some(&json!(false)) && row.get("isOutOfDate") == Some(&json!(false))), "{rows:?}");
    assert_eq!(selected(&watched), ["total"]);
    assert_eq!(rows.last().and_then(|row| row.get("isSelected")), Some(&json!(true)));
}

/// Covers VARIABLES-110 and VARIABLES-124: each window has watches of its own. Without a window the commands take the Watch that was used last.
#[test]
fn add_when_a_window_is_named_should_add_to_that_one_and_then_go_on_there() {
    // Arrange
    let watched = with_watches(&[]).expect("the watches can be added");

    // Act
    watched.shell.run("watch.add", &[("expression", "first")]);
    watched.shell.run("watch.add", &[("expression", "second"), ("window", "watch-2")]);
    watched.shell.run("watch.add", &[("expression", "third")]);

    // Assert
    assert_eq!((watched.names(), watched.shell.names(SECOND_WATCH)), (vec!["first".to_owned()], vec!["second".to_owned(), "third".to_owned()]));
}

/// Covers VARIABLES-124: a watch can be added before another one.
#[test]
fn add_when_a_row_is_named_should_add_the_watch_before_it() {
    // Arrange
    let watched = with_watches(&["one", "two"]).expect("the watches can be added");

    // Act
    let outcome = watched.shell.run("watch.add", &[("expression", "between"), ("before", &watched.id_of("two")), ("window", "watch-1")]);

    // Assert
    assert_eq!((outcome, watched.names()), (CommandOutcome::Completed, ["one", "between", "two"].map(str::to_owned).to_vec()));
    assert_eq!(selected(&watched), ["between"]);
}

/// Covers VARIABLES-083, VARIABLES-124 and VARIABLES-125: another expression makes another watch at the same place, and an empty one removes it.
#[test]
fn change_when_there_is_another_expression_should_keep_the_place() {
    // Arrange
    let watched = with_watches(&["one", "two", "three"]).expect("the watches can be added");
    let id = watched.id_of("two");

    // Act
    let changed = watched.shell.run("watch.change", &[("row", &id), ("expression", " four "), ("window", "watch-1")]);
    let (after, new_id) = (watched.names(), watched.id_of("four"));
    let removed = watched.shell.run("watch.change", &[("row", &new_id), ("expression", "  "), ("window", "watch-1")]);

    // Assert
    assert_eq!((changed, after), (CommandOutcome::Completed, ["one", "four", "three"].map(str::to_owned).to_vec()));
    assert_ne!(new_id, id);
    assert_eq!((removed, watched.names()), (CommandOutcome::Completed, ["one", "three"].map(str::to_owned).to_vec()));
}

/// Covers VARIABLES-085 and VARIABLES-124: a watch moves before another one, or to the end, and stays the same one.
#[test]
fn move_when_a_place_is_named_should_put_the_watch_there() {
    // Arrange
    let watched = with_watches(&["one", "two", "three"]).expect("the watches can be added");
    let [one, three] = ["one", "three"].map(|name| watched.id_of(name));

    // Act
    let to_front = watched.shell.run("watch.move", &[("row", &three), ("before", &one), ("window", "watch-1")]);
    let in_front = watched.names();
    let to_end = watched.shell.run("watch.move", &[("row", &one), ("window", "watch-1")]);
    let at_end = watched.names();
    let to_itself = watched.shell.run("watch.move", &[("row", &one), ("before", &one), ("window", "watch-1")]);

    // Assert
    assert_eq!([to_front, to_end, to_itself], [CommandOutcome::Completed, CommandOutcome::Completed, CommandOutcome::Completed]);
    assert_eq!(in_front, ["three", "one", "two"]);
    assert_eq!((at_end, watched.id_of("one")), (["three", "two", "one"].map(str::to_owned).to_vec(), one));
    assert_eq!(watched.names(), ["three", "two", "one"]);
}

/// Covers VARIABLES-084: the row that takes the place of a removed one is selected, or else the last one. Without a row all selected ones go.
#[test]
fn remove_when_watches_are_removed_should_select_what_takes_their_place() {
    // Arrange
    let watched = with_watches(&["one", "two", "three", "four"]).expect("the watches can be added");

    // Act
    watched.run_on_row("watch.remove", "two");
    let after_one = selected(&watched);
    watched.run_on_row("watch.remove", "four");
    let after_the_last = selected(&watched);
    watched.shell.run("variables.select-all", &[("window", "watch-1")]);
    let removed = watched.shell.run("watch.remove", &[("window", "watch-1")]);

    // Assert
    assert_eq!((after_one, after_the_last), (vec!["three".to_owned()], vec!["three".to_owned()]));
    assert_eq!((removed, watched.names()), (CommandOutcome::Completed, Vec::<String>::new()));
}

/// Covers VARIABLES-119 and VARIABLES-130: an expression is one line without spaces around it.
#[test]
fn add_when_the_text_has_lines_and_spaces_should_make_one_line() {
    // Arrange
    let watched = with_watches(&[]).expect("the watches can be added");

    // Act
    watched.add("  weight\r\n*\t2 \n");

    // Assert
    assert_eq!(watched.names(), ["weight * 2"]);
}

/// Covers VARIABLES-119 and VARIABLES-124: what cannot be done is refused with a reason of its own, and changes nothing.
#[test]
fn commands_when_something_is_wrong_should_say_what() {
    // Arrange
    let watched = with_watches(&["one"]).expect("the watches can be added");
    let id = watched.id_of("one");
    let (longest, too_long) = ("ü".repeat(4_096), "ü".repeat(4_097));
    let before = watched.shell.rows(WATCH);
    let cases: [RefusedCall<'_>; 14] = [
        ("watch.add", &[], "expression"),
        ("watch.add", &[("expression", " \n ")], "empty"),
        ("watch.add", &[("expression", &too_long)], "4,096"),
        ("watch.add", &[("expression", "two"), ("window", "locals")], "watch-1"),
        ("watch.add", &[("expression", "two"), ("before", "424242")], "424242"),
        ("watch.change", &[("expression", "two")], "row"),
        ("watch.change", &[("row", &id)], "expression"),
        ("watch.change", &[("row", &id), ("expression", &too_long)], "4,096"),
        ("watch.change", &[("row", "../?"), ("expression", "two")], "../?"),
        ("watch.move", &[], "row"),
        ("watch.move", &[("row", &id), ("before", "frame-note")], "frame-note"),
        ("watch.remove", &[("row", "424242")], "424242"),
        ("watch.evaluate", &[], "row"),
        ("watch.evaluate", &[("row", &id)], "paused"),
    ];

    for (command, arguments, expected) in cases {
        // Act
        let refusal = watched.shell.refusal(command, arguments);

        // Assert
        assert!(refusal.contains(expected), "{command} {expected}: {refusal}");
        assert_eq!(watched.shell.rows(WATCH), before, "{command} {expected}");
    }
    assert_eq!(watched.add(&longest), CommandOutcome::Completed);
}

/// Covers VARIABLES-119: a window has room for 1,000 watches, and another window for its own.
#[test]
fn add_when_a_window_is_full_should_refuse_further_ones() {
    // Arrange
    let watched = with_watches(&[]).expect("the watches can be added");
    for number in 0..1_000 {
        watched.shell.run("watch.add", &[("expression", &number.to_string()), ("window", "watch-1")]);
    }

    // Act
    let refusal = watched.shell.refusal("watch.add", &[("expression", "more"), ("window", "watch-1")]);
    let elsewhere = watched.shell.run("watch.add", &[("expression", "more"), ("window", "watch-2")]);

    // Assert
    assert!(refusal.contains("1,000"), "{refusal}");
    assert_eq!((watched.shell.state(WATCH).get("rowCount"), elsewhere), (Some(&json!(1_000)), CommandOutcome::Completed));
}

/// Covers VARIABLES-089 and VARIABLES-124: while the program runs nothing can be added, changed, moved, removed or evaluated.
#[test]
fn commands_when_the_program_runs_should_be_refused() {
    // Arrange
    let watched = with_watches(&["one", "two"]).expect("the watches can be added");
    let _program = watched.shell.begin().expect("the program runs");
    let [one, two] = ["one", "two"].map(|name| watched.id_of(name));
    let cases: [(&'static str, &[(&str, &str)]); 5] = [
        ("watch.add", &[("expression", "three")]),
        ("watch.change", &[("row", &one), ("expression", "three")]),
        ("watch.move", &[("row", &two), ("before", &one)]),
        ("watch.remove", &[("row", &one)]),
        ("watch.evaluate", &[("row", &one)]),
    ];

    for (command, arguments) in cases {
        // Act
        let refusal = watched.shell.refusal(command, arguments);

        // Assert
        assert!(refusal.contains("paused"), "{command}: {refusal}");
    }
    assert_eq!(watched.names(), ["one", "two"]);
}

/// Covers VARIABLES-095 and VARIABLES-121: an agent without a permission reads only that the watches are withheld, and each command needs what the spec says.
#[test]
fn state_when_an_agent_reads_it_should_need_the_permission() {
    // Arrange
    let watched = with_watches(&["one"]).expect("the watches can be added");
    let id = watched.id_of("one");
    let as_agent = |names: &[&'static str], work: &dyn Fn(&mut gpui::App) -> Value| {
        let names: BTreeSet<&'static str> = names.iter().copied().collect();
        watched.shell.context.update(|app| CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), names, work))
    };
    let read = |app: &mut gpui::App| StateRegistry::read(app, WATCH).unwrap_or_default();
    let run = |command: &'static str, app: &mut gpui::App| {
        let arguments = CommandArguments::default().with("row", id.as_str()).with("expression", "two").with("window", "watch-1");
        json!(matches!(CommandDispatcher::run(CommandId::new(command), &arguments, app), CommandOutcome::Completed))
    };

    // Act
    let withheld = as_agent(&[], &read);
    let is_done: Vec<Value> = ["watch.add", "watch.change", "watch.evaluate", "watch.move", "watch.remove"]
        .into_iter()
        .map(|command| as_agent(&[], &|app: &mut gpui::App| run(command, app)))
        .collect();

    // Assert
    assert!(withheld.get("withheld").is_some_and(Value::is_string) && withheld.get("rows").is_none() && withheld.get("rowCount").is_none(), "{withheld}");
    assert_eq!(is_done, vec![json!(false); 5]);
    assert_eq!(watched.names(), ["one"]);
}
