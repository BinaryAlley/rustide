//! Integration tests for the text boxes of a person that an agent has to leave alone (VARIABLES-121, VARIABLES-131, VARIABLES-133).

use gpui::MouseButton;
use rustide_commands::CommandOutcome;
use rustide_user_interface::{READ_PROGRAM_OUTPUT, READ_THE_CLIPBOARD, RUN_PROGRAMS};
use serde_json::Value;

use crate::{
    variables_shell::{LOCALS, failure, plain, press_on},
    watch_shell::{WatchShell, box_in, press_keys, set_in},
};

/// Every permission that the windows need.
const ALL: [&str; 3] = [READ_PROGRAM_OUTPUT.name, RUN_PROGRAMS.name, READ_THE_CLIPBOARD.name];

/// Covers VARIABLES-121, VARIABLES-131 and VARIABLES-133: whatever is permitted, an agent can neither open another box in a window where a person has one open,
/// nor apply or cancel that, whether it names the window or means the one used last.
#[test]
fn box_of_a_person_when_an_agent_has_every_permission_should_stay_as_it_is() {
    for (window, state) in [("watch-1", "debug.watch-1"), ("watch-2", "debug.watch-2"), ("watch-4", "debug.watch-4"), ("locals", LOCALS)] {
        // Arrange
        let (watched, program) = WatchShell::paused().expect("the program is paused");
        let shell = &watched.shell;
        shell.connect_agent(&ALL);
        watched.knows_settable("total", "int", &["4"]);
        shell.run("watch.add", &[("expression", "total"), ("window", "watch-1")]);
        shell.run("watch.add", &[("expression", "total"), ("window", "watch-2")]);
        shell.run("watch.add", &[("expression", "total"), ("window", "watch-4")]);
        watched.settle();
        let row = shell.rows(state).first().and_then(|row| row.get("id")?.as_str().map(str::to_owned)).expect("the row is there");
        let edit = if window == "locals" { "variables.edit-value" } else { "watch.edit" };
        shell.run(edit, &[("row", &row), ("text", "mine"), ("window", window)]);
        let (before, asked) = (shell.state(state), program.requests().len());

        for (command, pairs) in [
            ("variables.edit-value", &[("row", row.as_str()), ("text", "theirs"), ("window", window)][..]),
            (edit, &[("row", &row), ("text", "theirs"), ("window", window)]),
            ("watch.apply-edit", &[("window", window)]),
            ("watch.cancel-edit", &[("window", window)]),
            ("watch.apply-edit", &[]),
            ("watch.cancel-edit", &[]),
        ] {
            // Act
            let outcome = shell.run_for_agent(command, pairs);
            watched.settle();

            // Assert
            assert!(!failure(&outcome).is_empty(), "{window}: {command}: {outcome:?}");
            assert_eq!((shell.state(state), program.requests().len()), (before.clone(), asked), "{window}: {command}");
        }
        assert!(before.get("textBox").is_some_and(Value::is_object), "{window}: {before}");
    }
}

/// Covers VARIABLES-131 and VARIABLES-133: the box of an agent opens a moment after its command. When a person has opened one in that window by then, theirs
/// stays.
#[test]
fn box_of_a_person_when_an_agent_asked_for_one_before_should_stay() {
    // Arrange
    let (watched, program) = WatchShell::paused().expect("the program is paused");
    let shell = &watched.shell;
    shell.connect_agent(&ALL);
    shell.fake_adapter.set_variables(1, vec![plain("total", "4", "int"), plain("weight", "7", "int")]);
    watched.pause(&program).expect("the program pauses");
    watched.knows_settable("total", "int", &["4"]);
    let [total, weight] = ["total", "weight"].map(|name| shell.id_of(name));
    let begun = shell.run_for_agent("variables.edit-value", &[("row", &weight), ("text", "theirs"), ("window", "locals")]);

    // Act
    shell.run("variables.edit-value", &[("row", &total), ("text", "mine"), ("window", "locals")]);
    let of_person = box_in(&watched, LOCALS);
    watched.reader.answer_waiting("weight", Ok(WatchShell::settable("weight", "int")));
    watched.settle();

    // Assert
    assert_eq!((failure(&begun), of_person.as_deref()), (String::new(), Some("mine")));
    assert_eq!(box_in(&watched, LOCALS).as_deref(), Some("mine"));
}

/// Covers VARIABLES-131 and VARIABLES-133: the box of a value that an agent opened belongs to the person who gives it the focus. The agent can then neither
/// apply nor cancel it, nor open another one, and the person can.
#[test]
fn value_box_of_an_agent_when_a_person_takes_it_over_should_be_closed_to_the_agent() {
    // Arrange
    let (mut watched, program) = WatchShell::paused().expect("the program is paused");
    watched.shell.connect_agent(&ALL);
    watched.knows_settable("total", "int", &["4"]);
    watched.takes("total", "9");
    let mut window = watched.shell.open_window();
    let row = watched.shell.id_of("total");
    let edit = [("row", row.as_str()), ("text", "9"), ("window", "locals")];
    let opened = watched.shell.run_for_agent("variables.edit-value", &edit);
    window.run_until_parked();

    // Act
    press_on(&mut window, "locals-row-0-value", MouseButton::Left, 1);
    let refused = [("watch.apply-edit", &edit[2..]), ("watch.cancel-edit", &edit[2..]), ("variables.edit-value", &edit[..])]
        .map(|(command, pairs)| !failure(&watched.shell.run_for_agent(command, pairs)).is_empty());
    let left = (box_in(&watched, LOCALS), set_in(&program));
    press_keys(&mut window, "escape");

    // Assert
    assert_eq!((opened, refused), (CommandOutcome::Completed, [true; 3]));
    assert_eq!((left, box_in(&watched, LOCALS)), ((Some("9".to_owned()), Vec::new()), None));
}
