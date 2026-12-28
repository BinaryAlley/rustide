//! Hostile-input tests for what an agent does to the box in which a person renames, and a person to that of an agent (specs/editor/rename.md: RENAME-018,
//! RENAME-023, RENAME-034 and RENAME-035).

use std::slice::from_ref;

use rustide_automation::RunOutcome;
use serde_json::{Value, json};

use crate::{
    mcp_shell::text,
    previewed_changes_shell::is_refused,
    quick_action_shell::{ActionShell, CART, OPERATIONS, Standing, Way, has_failed_with_a_reason, leaks_in, vault_change},
    rename_shell::{APPLY, BOX, CANCEL, CLOSED_FILES, RENAME, RenameBox as _, Renames as _, SET_NAME, changing, conflict_in, start_renaming},
};

/// What an agent tries, as a description, a command and its arguments.
type Try = (&'static str, &'static str, &'static [(&'static str, &'static str)]);

/// Covers RENAME-034 and RENAME-035: whatever an agent is refused while a person has the box open, the box stays with its name, nothing changes, and the keys
/// of the person still go into the field and to Enter.
#[test]
fn commands_when_the_agent_is_refused_should_leave_the_box_and_the_keyboard_of_the_person() {
    let cases: [Try; 4] = [
        ("without the permission", APPLY, &[]),
        ("an empty name", RENAME, &[("newName", "")]),
        ("a document that is not open", RENAME, &[("path", "Absent.cs"), ("newName", "Crate")]),
        ("without a name", SET_NAME, &[]),
    ];
    for (case, id, arguments) in cases {
        // Arrange
        let shell = start_renaming(&[]).expect("the app starts");
        shell.open_answered_box(false, &[shell.shelf_change()], Vec::new()).expect("the box opens");
        let (before, names) = (shell.now(), shell.names_in_box());

        // Act
        let outcome = shell.run_for(true, id, arguments);
        shell.let_end();

        // Assert
        assert!(has_failed_with_a_reason(&shell.ending(outcome.as_ref())), "{case}: {outcome:?}");
        assert_eq!((shell.now(), shell.names_in_box()), (before, names), "{case}");
        shell.press("end s");
        assert_eq!(shell.names_in_box()[1], json!("Hampers"), "{case}: the keyboard is in the field");
        assert_eq!(shell.now().document("Cart.cs"), Some((CART, false)), "{case}");
    }
}

/// Covers RENAME-023, RENAME-034 and MCPOPTIONS-054: an agent that tries to rename in a document of a closed folder is refused, and the box that a person has
/// open elsewhere stays.
#[test]
fn rename_when_the_agent_is_refused_for_a_closed_document_should_leave_the_box_of_the_person() {
    for way in [Way::InGitsFolder, Way::InTheSettingsFolder] {
        for new_name in [None, Some("Crate")] {
            // Arrange
            let shell = start_renaming(&[CLOSED_FILES]).expect("the app starts");
            let path = shell.vault(way).expect("the file can be named").to_string_lossy().into_owned();
            shell.open_answered_box(false, &[], Vec::new()).expect("the box opens");
            let names = shell.names_in_box();
            let arguments: Vec<(&str, &str)> = [("path", path.as_str())].into_iter().chain(new_name.map(|name| ("newName", name))).collect();

            // Act
            let outcome = shell.run_for(true, RENAME, &arguments);

            // Assert
            assert!(is_refused(outcome.as_ref()), "{way:?}, {new_name:?}: {outcome:?}");
            assert_eq!(shell.names_in_box(), names, "{way:?}, {new_name:?}");
        }
    }
}

/// Covers RENAME-035: an agent may type into the box of a person and give it up. Neither takes the keyboard from the person, nor changes any text.
#[test]
fn set_new_name_when_a_person_has_the_box_should_leave_the_keyboard_there() {
    // Arrange
    let shell = start_renaming(&[]).expect("the app starts");
    shell.open_answered_box(false, &[shell.shelf_change()], Vec::new()).expect("the box opens");
    let before = shell.now();

    // Act
    let typed = shell.run_for(true, SET_NAME, &[("name", "Crate")]);
    let after_typing = shell.names_in_box();
    shell.press("end s");
    let after_the_key = shell.names_in_box();
    let cancelled = shell.run_for(true, CANCEL, &[]);

    // Assert
    assert_eq!((&after_typing[1], &after_the_key[1]), (&json!("Crate"), &json!("Crates")), "{typed:?}");
    assert_eq!((shell.open_rename(), shell.now()), (Value::Null, before), "{cancelled:?}");
}

/// Covers RENAME-035, "A box that an agent opens does not take the keyboard": what a person types while the agent opens a box, types into it and is refused
/// goes into the text, and gives the rename up as any change of it does (RENAME-018).
#[test]
fn rename_when_the_agent_opens_the_box_should_leave_the_keyboard_in_the_text() {
    // Arrange
    let shell = start_renaming(&[]).expect("the app starts");
    shell.press("ctrl-home");
    shell.shell.run("editor.set-selection", &[("anchor", "7"), ("head", "7")]);
    shell.open_answered_box(true, &[shell.shelf_change()], Vec::new()).expect("the box opens");
    let outcome = shell.apply_box(true);
    let is_open = !shell.open_rename().is_null();

    // Act
    shell.press("x");

    // Assert
    assert!(is_open, "{outcome:?}");
    assert_eq!(shell.now().document("Cart.cs"), Some((CART.replace("Cart", "Cxart").as_str(), true)));
    assert_eq!(shell.open_rename(), Value::Null);
}

/// Opens the box as the agent in an app in which a person has added a space to `Cart.cs`, as an earlier step, and has the caret in the name of its class. With
/// `is_waiting` the Enter of the agent waits for the answer about the edits, and otherwise that answer is there and nobody has pressed Enter.
///
/// # Panics
///
/// Panics when the app or the box does not open, which makes the test fail.
#[expect(clippy::expect_used, reason = "an app that does not start must fail the test that needs it")]
fn with_box_of_the_agent(is_waiting: bool) -> (ActionShell, Option<RunOutcome>) {
    let shell = start_renaming(&[CLOSED_FILES]).expect("the app starts");
    shell.shell.run("editor.set-selection", &[("anchor", "14"), ("head", "14")]);
    shell.shell.run("editor.insert-text", &[("text", " ")]);
    shell.shell.run("editor.set-selection", &[("anchor", "7"), ("head", "7")]);
    shell.open_box_with(true, &[shell.shelf_change()]).expect("the box opens");
    if is_waiting {
        let outcome = shell.run_for(true, APPLY, &[]);
        return (shell, outcome);
    }
    shell.answer_box(&[shell.shelf_change()], Vec::new());
    (shell, None)
}

/// Covers RENAME-018 and RENAME-035, "Esc and Undo give it up as they do one's own": the key of a person gives up the rename of an agent, also when its Enter
/// waits. The text and the earlier steps stay, a late answer changes nothing, and only the next Undo takes the earlier step back.
#[test]
fn rename_when_a_person_presses_escape_or_undo_should_give_up_that_of_the_agent_alone() {
    for key in ["escape", "ctrl-z"] {
        for is_waiting in [false, true] {
            // Arrange
            let (shell, waiting) = with_box_of_the_agent(is_waiting);
            let answer = changing(vec![shell.cart_rename(), shell.shelf_change()]);
            let (before, steps) = (shell.now(), shell.shell.state("shell.undo-steps"));

            // Act
            shell.press(key);
            let after_the_key = shell.open_rename();
            if is_waiting {
                shell.answer_rename(answer);
            }

            // Assert
            let case = format!("{key}, the agent waits: {is_waiting}");
            assert_eq!(before.document("Cart.cs"), Some((CART.replace("}\n", "} \n").as_str(), true)), "{case}: there is an earlier step");
            assert_eq!(after_the_key, Value::Null, "{case}");
            assert_eq!((shell.now(), shell.shell.state("shell.undo-steps")), (before, steps), "{case}");
            assert!(!is_waiting || has_failed_with_a_reason(&shell.ending(waiting.as_ref())), "{case}: {waiting:?}");
            shell.press("ctrl-z");
            assert_eq!(shell.now().document("Cart.cs"), Some((CART, false)), "{case}: the next Undo");
        }
    }
}

/// Covers RENAME-018 and RENAME-035, "Enter in the text is a line break then, which gives the rename up": the Enter of a person renames nothing while the box
/// of an agent is open, also when that of the agent waits. One Undo takes the line break back.
#[test]
fn rename_when_a_person_presses_enter_in_the_text_should_break_the_line_and_give_up_that_of_the_agent() {
    for is_waiting in [false, true] {
        // Arrange
        let (shell, waiting) = with_box_of_the_agent(is_waiting);
        let answer = changing(vec![shell.cart_rename(), shell.shelf_change()]);
        let before = shell.now();

        // Act
        shell.press("enter");
        let after_the_key = shell.open_rename();
        if is_waiting {
            shell.answer_rename(answer);
        }

        // Assert
        let after = shell.now();
        let shown = |standing: &Standing| standing.document("Cart.cs").map_or_else(String::new, |(content, _)| content.to_owned());
        let without_space = |content: &str| content.split_whitespace().collect::<String>();
        assert_eq!(after_the_key, Value::Null, "the agent waits: {is_waiting}");
        assert_eq!(shown(&after).lines().count(), shown(&before).lines().count() + 1, "the agent waits: {is_waiting}: {:?}", shown(&after));
        assert_eq!(without_space(&shown(&after)), without_space(&shown(&before)), "the agent waits: {is_waiting}");
        assert_eq!(after.on_disk, before.on_disk, "the agent waits: {is_waiting}");
        assert!(!is_waiting || has_failed_with_a_reason(&shell.ending(waiting.as_ref())), "{waiting:?}");
        shell.press("ctrl-z");
        assert_eq!(shell.now(), before, "the agent waits: {is_waiting}: one Undo");
    }
}

/// Covers RENAME-034 and RENAME-035, "An Enter that still waits for an answer is dropped by the next key": when a person has pressed Enter and the agent types
/// another name before the answer is there, neither name is given with the rights of the person.
#[test]
fn set_new_name_when_the_enter_of_a_person_waits_should_not_use_its_rights() {
    for way in [None, Some(Way::Outside), Some(Way::InGitsFolder)] {
        // Arrange
        let shell = start_renaming(&[]).expect("the app starts");
        let other = way.map_or_else(|| shell.shelf_change(), |closed| vault_change(shell.vault(closed).expect("the file can be named")));
        shell.open_box_with(false, from_ref(&other)).expect("the box opens");
        let before = shell.now();
        shell.shell.run(APPLY, &[]);

        // Act
        let typed = shell.run_for(true, SET_NAME, &[("name", "Crate")]);
        for call in 0..shell.service.rename_calls().len() {
            shell.service.answer_rename_with(call, Ok(changing(vec![shell.cart_rename(), other.clone()])));
        }
        shell.let_end();

        // Assert
        assert_eq!(shell.now(), before, "{way:?}: {typed:?}");
        assert_eq!(shell.names_in_box()[1], json!("Crate"), "{way:?}: {typed:?}");
    }
}

/// Covers RENAME-034 and RENAME-035: an Enter of the agent that waits is dropped when a person types, so that the agent does not give the name of the person.
/// The agent reads that its command has failed.
#[test]
fn apply_rename_when_a_person_types_before_the_answer_should_be_dropped() {
    // Arrange
    let shell = start_renaming(&[CLOSED_FILES]).expect("the app starts");
    shell.open_box_with(false, &[shell.shelf_change()]).expect("the box opens");
    let before = shell.now();
    let outcome = shell.run_for(true, APPLY, &[]);

    // Act
    shell.press("end s");
    for call in 0..shell.service.rename_calls().len() {
        shell.service.answer_rename_with(call, Ok(changing(vec![shell.cart_rename(), shell.shelf_change()])));
    }
    shell.let_end();

    // Assert
    assert!(matches!(outcome, Some(RunOutcome::Started { .. })), "{outcome:?}");
    assert!(has_failed_with_a_reason(&shell.ending(outcome.as_ref())), "{}", shell.ending(outcome.as_ref()));
    assert_eq!((shell.now(), shell.names_in_box()[1].clone()), (before, json!("Hampers")));
}

/// Covers RENAME-034 and RENAME-035: Enter of a person renames with the rights of the person, also in the box of an agent and with the name that it typed.
#[test]
fn apply_rename_when_a_person_uses_the_box_of_the_agent_should_not_be_limited() {
    for way in [Way::Outside, Way::InGitsFolder] {
        // Arrange
        let shell = start_renaming(&[]).expect("the app starts");
        let closed = shell.vault(way).expect("the file can be named");
        shell.open_answered_box(true, &[vault_change(closed.clone())], vec![conflict_in(&closed)]).expect("the box opens");

        // Act
        shell.apply_box(false);
        shell.shell.wait_until(|_| shell.is_renamed().0);

        // Assert
        let after = shell.now();
        let written = after.on_disk.iter().find(|(path, _)| *path == closed).map(|(_, content)| content.starts_with("// New."));
        assert_eq!((shell.is_renamed().0, written), (true, Some(true)), "{way:?}: {}", shell.shell.state("shell.status-bar"));
        assert_eq!(leaks_in(&shell.everything_read()), [], "{way:?}");
    }
}

/// Covers RENAME-034: another agent has its own limits in the box that the first one has opened, and reads nothing of the refusal of the first one.
#[test]
fn apply_rename_when_an_agent_was_refused_should_tell_only_this_agent() {
    // Arrange
    let shell = start_renaming(&[]).expect("the app starts");
    let other = shell.shell.attach().expect("another agent is attached");
    shell.open_answered_box(true, &[shell.shelf_change()], Vec::new()).expect("the box opens");

    // Act
    let outcome = shell.apply_box(true);

    // Assert
    let own = shell.ending(outcome.as_ref());
    assert!(text(&own, "message").contains(CLOSED_FILES), "{own}");
    assert_eq!(shell.read_as(&other, OPERATIONS).get("operations"), Some(&json!([])));
    assert!(!shell.read_as(&other, "shell.status-bar").to_string().contains(CLOSED_FILES));
    assert_eq!(text(&shell.read_as(&other, BOX), "newName"), "Hamper");
}
