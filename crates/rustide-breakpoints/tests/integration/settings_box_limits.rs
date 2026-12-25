//! Integration tests for what agents can do with the box Breakpoint Settings and what they learn of it (BREAKPOINT-102 to BREAKPOINT-104).

use rustide_commands::CommandOutcome;
use serde_json::{Value, json};

use crate::breakpoints_shell::{BreakpointsShell, CART, draw};

/// Opens the box as it is.
const SETTINGS: &str = "debug.breakpoint-settings";
/// Opens it with a condition to edit.
const CONDITIONS: &str = "debug.breakpoint-conditions";
/// Closes it.
const CLOSE: &str = "debug.close-breakpoint-settings";
/// Chooses in its lists.
const CHOOSE: &str = "debug.choose-breakpoint-condition";

/// The permission that running code of the program needs.
const RUN_PROGRAMS: &str = "Run Programs";

/// Returns the shell with a breakpoint on line 5 of its file, and the path of the file.
fn shell_with_breakpoint() -> Result<(BreakpointsShell, String), String> {
    let shell = BreakpointsShell::new()?;
    let cart = shell.cart().to_string_lossy().into_owned();
    shell.run_at("debug.set-breakpoint", &shell.cart(), 5);
    Ok((shell, cart))
}

/// Returns the open boxes as an agent reads them.
fn boxes_for_agent(shell: &BreakpointsShell) -> Vec<Value> {
    shell.state_for_agent("debug.breakpoint-settings").get("boxes").and_then(Value::as_array).cloned().unwrap_or_default()
}

/// Covers BREAKPOINT-104: opening, reading and closing the box of a file that the agent may use needs no permission.
#[test]
fn box_when_an_agent_may_use_the_file_should_open_be_read_and_close() {
    // Arrange
    let (shell, cart) = shell_with_breakpoint().expect("the shell can be set up");

    // Act
    let opened = shell.run_as_agent(&[], CONDITIONS, &[("file", &cart), ("line", "5")]);
    let read = boxes_for_agent(&shell);
    let closed = shell.run_as_agent(&[], CLOSE, &[("file", &cart)]);

    // Assert
    assert_eq!((opened, closed), (CommandOutcome::Completed, CommandOutcome::Completed), "status: {}", shell.status());
    assert_eq!(read.first().and_then(|shown| shown.pointer("/conditions/0/isEditing")), Some(&json!(true)), "{read:?}");
    assert_eq!(boxes_for_agent(&shell), Vec::<Value>::new());
}

/// Covers BREAKPOINT-055 and BREAKPOINT-104: of the box of a file outside its folders an agent learns nothing: it is not in the state, and each command says
/// the same with it and without it.
#[test]
fn box_when_an_agent_may_not_use_the_file_should_be_unknown_to_it() {
    // Arrange
    let (shell, _) = shell_with_breakpoint().expect("the shell can be set up");
    let outside = shell.files.write("Till/Till.cs", CART);
    let till = outside.to_string_lossy().into_owned();
    let every = |shown: &BreakpointsShell| {
        let place = [("file", till.as_str()), ("line", "5")];
        let choice = [("file", till.as_str()), ("row", "expression"), ("comparison", "hasChanged")];
        let named = [(SETTINGS, &place[..]), (CONDITIONS, &place[..]), (CLOSE, &place[..1]), (CHOOSE, &choice[..])];
        let at_caret = [(CLOSE, &[][..]), (SETTINGS, &[][..])];
        named.into_iter().chain(at_caret).map(|(command, pairs)| shown.run_as_agent(&[RUN_PROGRAMS], command, pairs)).collect::<Vec<_>>()
    };
    shell.run("file.open-file", &[("path", &till)]);
    let without = every(&shell);

    // Act
    shell.run_at("debug.set-breakpoint", &outside, 5);
    shell.run_at(CONDITIONS, &outside, 5);
    let with = every(&shell);

    // Assert
    assert_eq!(with, without);
    assert!(with.iter().all(|outcome| matches!(outcome, CommandOutcome::Failed { message } if !message.contains("Till"))), "{with:?}");
    assert_eq!(boxes_for_agent(&shell), Vec::<Value>::new());
    assert_eq!(shell.state("debug.breakpoint-settings").pointer("/boxes/0/line"), Some(&json!(5)), "the box of the user stays");
}

/// Covers BREAKPOINT-089 and BREAKPOINT-104: what the breakpoint waits for is not told when it is in a file that the agent may not use, nor counted.
#[test]
fn state_when_the_awaited_breakpoint_is_hidden_should_look_like_one_that_waits_for_none() {
    // Arrange
    let (shell, cart) = shell_with_breakpoint().expect("the shell can be set up");
    shell.run_at("debug.set-breakpoint", &shell.cart(), 7);
    shell.run_at(SETTINGS, &shell.cart(), 5);
    let before = boxes_for_agent(&shell);
    let outside = shell.files.write("Till/Till.cs", CART);
    let till = outside.to_string_lossy().into_owned();
    shell.run_at("debug.set-breakpoint", &outside, 5);

    // Act
    shell.run("debug.set-breakpoint-dependency", &[("file", &cart), ("line", "5"), ("awaitedFile", &till), ("awaitedLine", "5")]);

    // Assert
    let for_the_user = shell.state("debug.breakpoint-settings");
    assert_eq!(for_the_user.pointer("/boxes/0/waitsFor/line"), Some(&json!(5)), "{for_the_user}");
    assert_eq!(for_the_user.pointer("/boxes/0/canWaitForCount"), Some(&json!(2)), "{for_the_user}");
    assert_eq!(boxes_for_agent(&shell), before);
}

/// Covers BREAKPOINT-088 and BREAKPOINT-104: choosing in the lists always needs Run Programs.
#[test]
fn choose_when_an_agent_runs_it_should_need_run_programs() {
    // Arrange
    let (shell, cart) = shell_with_breakpoint().expect("the shell can be set up");
    shell.run("debug.set-breakpoint-conditions", &[("file", &cart), ("line", "5"), ("expression", "total")]);
    shell.run_at(SETTINGS, &shell.cart(), 5);
    let choice = [("file", cart.as_str()), ("row", "expression"), ("comparison", "hasChanged")];

    // Act
    let refused = shell.run_as_agent(&[], CHOOSE, &choice);
    let between = shell.breakpoints().first().and_then(|entry| entry.get("when").cloned());
    let allowed = shell.run_as_agent(&[RUN_PROGRAMS], CHOOSE, &choice);

    // Assert
    assert!(matches!(&refused, CommandOutcome::Failed { message } if message.contains(RUN_PROGRAMS)), "{refused:?}");
    assert_eq!((between, allowed), (Some(json!("isTrue")), CommandOutcome::Completed));
    assert_eq!(shell.breakpoints().first().and_then(|entry| entry.get("when").cloned()), Some(json!("hasChanged")));
}

/// Covers BREAKPOINT-104: a box with a text that the user typed is closed by an agent only with Run Programs, since that saves the text; without it the box and
/// the text stay as they are.
#[test]
fn close_when_the_user_typed_a_text_should_need_run_programs_of_an_agent() {
    // Arrange
    let (mut shell, cart) = shell_with_breakpoint().expect("the shell can be set up");
    let mut window = shell.open_window();
    shell.run_at(CONDITIONS, &shell.cart(), 5);
    draw(&mut window);
    window.simulate_input("isFull");
    draw(&mut window);
    let before = shell.state("debug.breakpoint-settings");

    // Act
    let refused = shell.run_as_agent(&[], CLOSE, &[("file", &cart)]);
    let after = shell.state("debug.breakpoint-settings");
    let allowed = shell.run_as_agent(&[RUN_PROGRAMS], CLOSE, &[("file", &cart)]);

    // Assert
    assert!(matches!(&refused, CommandOutcome::Failed { message } if message.contains(RUN_PROGRAMS)), "{refused:?}");
    assert_eq!(after, before, "nothing marks the text of the user as wrong");
    assert_eq!(allowed, CommandOutcome::Completed);
    assert_eq!(shell.breakpoints().first().and_then(|entry| entry.get("expression").cloned()), Some(json!("isFull")));
}

/// Covers BREAKPOINT-104: no command of an agent puts a text into the box that the user would then save.
#[test]
fn text_box_when_an_agent_pastes_should_keep_the_text_of_the_user() {
    // Arrange
    let (mut shell, _) = shell_with_breakpoint().expect("the shell can be set up");
    let mut window = shell.open_window();
    shell.run_at(CONDITIONS, &shell.cart(), 5);
    draw(&mut window);
    window.simulate_input("isFull");
    draw(&mut window);

    for command in ["edit.paste", "edit.cut", "edit.undo"] {
        // Act
        let outcome = shell.run_as_agent(&[RUN_PROGRAMS], command, &[]);

        // Assert
        let text = shell.state("debug.breakpoint-settings").pointer("/boxes/0/conditions/0/text").cloned();
        assert_eq!(text, Some(json!("isFull")), "{command}: {outcome:?}");
    }
}

/// Covers BREAKPOINT-102: a choice that makes no sense is refused, and nothing changes.
#[test]
fn choose_when_the_choice_makes_no_sense_should_say_why() {
    // Arrange
    let (shell, cart) = shell_with_breakpoint().expect("the shell can be set up");
    let without_box = shell.run(CHOOSE, &[("file", &cart), ("row", "expression"), ("comparison", "isTrue")]);
    shell.run("debug.set-breakpoint-conditions", &[("file", &cart), ("line", "5"), ("expression", "total"), ("hits", "equal"), ("count", "3")]);
    shell.run_at(SETTINGS, &shell.cart(), 5);
    let before = shell.state("debug.breakpoint-settings");
    let cases: [&[(&str, &str)]; 7] = [
        &[],
        &[("row", "filter"), ("comparison", "isTrue")],
        &[("row", "expression")],
        &[("row", "expression"), ("comparison", "atLeast")],
        &[("row", "expression"), ("comparison", "sometimes")],
        &[("row", "expression"), ("kind", "filter")],
        &[("row", "expression"), ("kind", "hitCount")],
    ];

    for arguments in cases {
        // Act
        let outcome = shell.run(CHOOSE, &[&[("file", cart.as_str())], arguments].concat());

        // Assert
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{arguments:?}: {outcome:?}");
        assert_eq!(shell.state("debug.breakpoint-settings"), before, "{arguments:?}");
    }
    assert!(matches!(without_box, CommandOutcome::Failed { .. }), "{without_box:?}");
}

/// Covers BREAKPOINT-102: a box is closed once, and then there is none to close.
#[test]
fn close_when_no_box_is_open_should_say_so() {
    // Arrange
    let (shell, cart) = shell_with_breakpoint().expect("the shell can be set up");

    // Act
    let outcomes = [shell.run(CLOSE, &[]), shell.run(CLOSE, &[("file", &cart)])];

    // Assert
    assert!(outcomes.iter().all(|outcome| matches!(outcome, CommandOutcome::Failed { .. })), "{outcomes:?}");
}
