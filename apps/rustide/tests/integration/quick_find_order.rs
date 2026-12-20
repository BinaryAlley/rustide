//! Integration tests for the order in which Quick Find goes through the documents of a wider place, and for what goes along (QUICKFIND-035).
//!
//! When the step that leaves a document has also passed its end, the spec does not say whether the status bar tells that, so no test looks at it there.

use std::{error::Error, ops::Range};

use rustide_commands::CommandOutcome;
use rustide_user_interface::{Setting, SettingsRegistry};
use serde_json::{Value, json};

use crate::quick_find_places::PlacesShell;

/// The file with two carts, at 0 and 9.
const CART: &str = "Shop/App/Cart.cs";

/// The file with one cart, at 2.
const PRICE: &str = "Shop/App/Price.cs";

/// The file with one cart, at 5.
const OPEN: &str = "Shop/Library/Open.txt";

/// What the status bar says after a step: nothing new, something, or what no test looks at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Message {
    /// It is as before.
    None,
    /// It says that the search passed the end of the document.
    End,
    /// It says that there are no more matches.
    NoMore,
    /// The step has gone to another document.
    Any,
}

/// The step of a search: the file that is active after it, what is selected there, and what the status bar says.
type Step = (&'static str, Range<u64>, Message);

/// An edit of the file [`CART`] after the first step of a round, and where the round goes then.
struct Edit {
    /// What it does.
    does: &'static str,
    /// The key that goes to the next match.
    key: &'static str,
    /// Where the round begins, before the edit.
    caret: usize,
    /// The bytes that are replaced.
    range: Range<usize>,
    /// What takes their place.
    text: &'static str,
    /// Where the match is afterwards to which the first step went.
    last: Range<usize>,
    /// The matches that the round has not visited there, in their order.
    left: &'static [(u64, u64)],
}

/// Puts the caret of the file `name` at `offset`, as the user does, and makes it the active one.
fn place_caret(shell: &PlacesShell, name: &str, offset: usize) {
    shell.open(name);
    let place = offset.to_string();
    shell.run("editor.set-selection", &[("anchor", &place), ("head", &place)]);
}

/// Puts the caret of the file [`CART`] at `caret` and opens its box for `cart` in `place`, so that a round begins there. The focus is in the box.
fn begin_round(shell: &PlacesShell, caret: usize, place: &str) {
    place_caret(shell, CART, caret);
    shell.run("edit.quick-find", &[]);
    for (choice, value) in [("text", "cart"), ("matchCase", "true"), ("place", place)] {
        shell.choose(choice, value);
    }
}

/// Opens the file [`CART`] alone and begins a round between its two carts, as [`begin_round`] does.
fn round_from_the_middle(place: &str) -> Result<PlacesShell, Box<dyn Error>> {
    let shell = PlacesShell::new(&[CART])?;
    begin_round(&shell, 5, place);
    Ok(shell)
}

/// Returns what is selected in the document `name`, whether it is active or not, from its anchor to its head.
fn selected_in(shell: &PlacesShell, name: &str) -> [Value; 2] {
    let path = shell.files.path(name).to_string_lossy().into_owned();
    let documents = shell.shell.state("shell.documents");
    let entry = documents.get("documents").and_then(Value::as_array).into_iter().flatten().find(|document| document.get("path") == Some(&json!(path)));
    ["/state/selection/anchor", "/state/selection/head"].map(|end| entry.and_then(|document| document.pointer(end)).cloned().unwrap_or_default())
}

/// Presses `key` once for each of `steps` and compares what comes of it.
///
/// # Panics
///
/// Panics at the first step that leads elsewhere, which makes the test fail.
fn go(shell: &mut PlacesShell, key: &str, steps: &[Step]) {
    let (mut ends, mut no_more) = (Vec::new(), Vec::new());
    for (number, (name, selected, message)) in steps.iter().enumerate() {
        shell.clear_status();
        let untouched = shell.status();
        shell.press(key);
        assert_eq!(shell.at(), (*name, selected.clone()), "{key}, step {number}: {}", shell.status());
        assert_eq!(shell.open_boxes(), [*name], "{key}, step {number}");
        let said = shell.status();
        match message {
            Message::None => assert_eq!(said, untouched, "{key}, step {number}"),
            Message::End => ends.push(said),
            Message::NoMore => no_more.push(said),
            Message::Any => {}
        }
    }
    assert!(ends.iter().chain(&no_more).all(|said| said != "untouched" && !said.is_empty()), "{ends:?}, {no_more:?}");
    assert!(no_more.iter().all(|said| !ends.contains(said)), "both say the same: {no_more:?}");
}

/// Makes `edit` in `shell` after the first step of a round through the project, and compares the steps that follow, to the end of the round. The caret is at
/// the match again after the edit, as if somebody else had made it.
///
/// # Panics
///
/// Panics when the steps lead elsewhere, which makes the test fail.
fn check_edited(shell: &mut PlacesShell, edit: &Edit) {
    let Edit { does, key, caret, range, text, last, left } = edit;
    begin_round(shell, *caret, "current-project");
    let first = if *key == "enter" { 9..13 } else { 0..4 };
    go(shell, key, &[(CART, first, Message::None)]);
    shell.run("editor.set-selection", &[("anchor", &range.start.to_string()), ("head", &range.end.to_string())]);
    let outcome = shell.run("editor.insert-text", &[("text", text)]);
    shell.run("editor.set-selection", &[("anchor", &last.start.to_string()), ("head", &last.end.to_string())]);
    assert_eq!(outcome, CommandOutcome::Completed, "{does}");
    let in_the_document = left.iter().map(|(start, end)| (CART, *start..*end, json!("found")));
    let expected: Vec<_> = in_the_document.chain([(PRICE, 2..6, json!("found")), (PRICE, 2..6, json!("not-found"))]).collect();
    let visited: Vec<_> = expected
        .iter()
        .map(|_| {
            shell.press(key);
            let (name, selected) = shell.at();
            let [last_step] = shell.shown(name, ["lastStep"]);
            (name, selected, last_step.get("status").cloned().unwrap_or_default())
        })
        .collect();
    assert_eq!(visited, expected, "{key}, after an edit that {does}");
}

/// Covers QUICKFIND-035: each open document is searched from its caret round to its caret, also one that comes later, and a file that was closed from its
/// start. After the last match nothing is selected anew, and the next step begins a new round in the document that is active.
#[test]
fn enter_when_the_carets_are_in_the_middle_should_visit_each_match_once() {
    // Arrange
    let mut shell = PlacesShell::new(&[PRICE, CART]).expect("the workbench opens");
    place_caret(&shell, PRICE, 8);
    place_caret(&shell, CART, 5);
    shell.run("edit.quick-find", &[]);
    for (choice, value) in [("text", "cart"), ("matchCase", "true"), ("place", "entire-solution")] {
        shell.choose(choice, value);
    }

    // Act and assert
    go(
        &mut shell,
        "enter",
        &[
            (CART, 9..13, Message::None),
            (CART, 0..4, Message::End),
            (PRICE, 2..6, Message::Any),
            (OPEN, 5..9, Message::Any),
            (OPEN, 5..9, Message::NoMore),
            (OPEN, 5..9, Message::End),
            (CART, 9..13, Message::Any),
            (CART, 0..4, Message::End),
        ],
    );
}

/// Covers QUICKFIND-035: backwards it goes round the same way, and says the same.
#[test]
fn shift_enter_when_the_caret_is_in_the_middle_should_visit_each_match_once() {
    // Arrange
    let mut shell = PlacesShell::new(&[CART]).expect("the workbench opens");
    place_caret(&shell, CART, 5);
    shell.run("edit.quick-find", &[]);
    for (choice, value) in [("text", "cart"), ("matchCase", "true"), ("place", "current-project")] {
        shell.choose(choice, value);
    }

    // Act and assert
    go(
        &mut shell,
        "shift-enter",
        &[(CART, 0..4, Message::None), (CART, 9..13, Message::End), (PRICE, 2..6, Message::Any), (PRICE, 2..6, Message::NoMore), (PRICE, 2..6, Message::End)],
    );
}

/// Covers QUICKFIND-035: another text begins a new round at once, without the step that says that there are no more matches.
#[test]
fn enter_when_the_text_changes_should_begin_a_new_round() {
    // Arrange
    let mut shell = PlacesShell::with_box(&[CART], "two", "current-project").expect("the workbench opens");
    go(&mut shell, "enter", &[(CART, 14..17, Message::None)]);

    // Act
    shell.choose("text", "cart");

    // Assert
    go(&mut shell, "enter", &[(CART, 0..4, Message::End), (CART, 9..13, Message::None), (PRICE, 2..6, Message::Any)]);
}

/// Covers QUICKFIND-035: a caret at the end of the last match with nothing selected is no longer at the match, so a new round begins.
#[test]
fn enter_when_the_match_is_not_selected_any_more_should_begin_a_new_round() {
    // Arrange: the round began before the second cart, so it has only the first one left in this document.
    let mut shell = PlacesShell::new(&[CART]).expect("the workbench opens");
    place_caret(&shell, CART, 5);
    shell.run("edit.quick-find", &[]);
    for (choice, value) in [("text", "cart"), ("matchCase", "true"), ("place", "current-project")] {
        shell.choose(choice, value);
    }
    go(&mut shell, "enter", &[(CART, 9..13, Message::None)]);

    // Act
    shell.run("editor.set-selection", &[("anchor", "13"), ("head", "13")]);

    // Assert
    let round = [(CART, 0..4, Message::End), (CART, 9..13, Message::None), (PRICE, 2..6, Message::Any), (PRICE, 2..6, Message::NoMore)];
    go(&mut shell, "enter", &round);
}

/// Covers QUICKFIND-035: the box that moved along has the focus and its text is selected, so that typing takes its place. In the document that it has left
/// the last match stays selected.
#[test]
fn box_when_it_goes_to_another_document_should_have_its_text_selected() {
    // Arrange
    let mut shell = PlacesShell::with_box(&[CART], "cart", "entire-solution").expect("the workbench opens");

    // Act
    shell.press("enter enter enter");
    let found = shell.at();
    shell.shell.window.simulate_input("dear");
    shell.settle();

    // Assert
    assert_eq!(found, (PRICE, 2..6));
    assert_eq!(shell.shown(PRICE, ["text", "isOpen"]), [json!("dear"), json!(true)]);
    assert_eq!(selected_in(&shell, CART), [json!(9), json!(13)]);
}

/// Covers QUICKFIND-035: an option, the place or a caret that the user puts elsewhere begins a new round at once, in which each match is visited again.
#[test]
fn enter_when_an_option_the_place_or_the_caret_changes_should_begin_a_new_round() {
    let choices: [(&str, &str, &str); 4] = [
        ("current-project", "matchCase", "false"),
        ("current-project", "matchWholeWord", "true"),
        ("current-project", "useRegularExpressions", "true"),
        ("all-open-documents", "place", "current-project"),
    ];
    let carets = [("14", "14"), ("10", "12")];
    let of_a_choice = choices.map(|(place, choice, value)| (place, "quick-find.set-choice", [("choice", choice), ("value", value)]));
    let of_a_caret = carets.map(|(anchor, head)| ("current-project", "editor.set-selection", [("anchor", anchor), ("head", head)]));
    for (place, command, arguments) in of_a_choice.into_iter().chain(of_a_caret) {
        // Arrange: the round began before the second cart, so it has only the first one left in this document.
        let mut shell = round_from_the_middle(place).expect("the workbench opens");
        go(&mut shell, "enter", &[(CART, 9..13, Message::None)]);

        // Act
        let outcome = shell.run(command, &arguments);

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "{arguments:?}");
        let round = [(CART, 0..4, Message::End), (CART, 9..13, Message::None), (PRICE, 2..6, Message::Any), (PRICE, 2..6, Message::NoMore)];
        go(&mut shell, "enter", &round);
    }
}

/// Covers QUICKFIND-035: the other direction begins a new round at once too, each time that it changes.
#[test]
fn shift_enter_when_a_round_goes_forward_should_begin_a_new_round() {
    // Arrange: the round has visited both carts.
    let mut shell = round_from_the_middle("current-project").expect("the workbench opens");
    go(&mut shell, "enter", &[(CART, 9..13, Message::None), (CART, 0..4, Message::End)]);

    // Act and assert
    go(&mut shell, "shift-enter", &[(CART, 9..13, Message::End), (CART, 0..4, Message::None)]);
    go(&mut shell, "enter", &[(CART, 9..13, Message::None), (CART, 0..4, Message::End), (PRICE, 2..6, Message::Any), (PRICE, 2..6, Message::NoMore)]);
}

/// Covers QUICKFIND-035: when the text is edited, the place where the round began moves along, so that each match that is left is visited once, also a new one,
/// and the round ends where it began. The match at which the round is stays where it is in its line.
#[test]
fn enter_when_the_text_is_edited_should_end_the_round_where_it_began() {
    for edit in [
        Edit { does: "puts text before the beginning", key: "enter", caret: 5, range: 0..0, text: "new text ", last: 18..22, left: &[(9, 13)] },
        Edit { does: "puts a cart behind the beginning", key: "enter", caret: 5, range: 18..18, text: "cart more\n", last: 9..13, left: &[(18, 22), (0, 4)] },
        Edit {
            does: "puts a cart behind the beginning",
            key: "shift-enter",
            caret: 5,
            range: 18..18,
            text: "cart more\n",
            last: 0..4,
            left: &[(18, 22), (9, 13)],
        },
    ] {
        let mut shell = PlacesShell::new(&[CART]).expect("the workbench opens");
        check_edited(&mut shell, &edit);
    }
}

/// Covers QUICKFIND-035: the same when the edit moves the match at which the round is to another line, or to another place in its line. The caret is still at
/// that match, so no new round begins.
#[test]
fn enter_when_an_edit_moves_the_match_at_the_caret_should_go_on_with_the_round() {
    for edit in [
        Edit {
            does: "puts a line with a cart before the beginning",
            key: "enter",
            caret: 5,
            range: 0..0,
            text: "cart zero\n",
            last: 19..23,
            left: &[(0, 4), (10, 14)],
        },
        Edit { does: "deletes the line before the beginning", key: "enter", caret: 9, range: 0..9, text: "", last: 0..4, left: &[] },
        Edit { does: "puts text before the match in its line", key: "shift-enter", caret: 5, range: 0..0, text: "new text ", last: 9..13, left: &[(18, 22)] },
    ] {
        let mut shell = PlacesShell::new(&[CART]).expect("the workbench opens");
        check_edited(&mut shell, &edit);
    }
}

/// Covers QUICKFIND-020 and QUICKFIND-035: Replace Next goes on with the round that Enter began, so the cart that Enter has been at is not visited again.
#[test]
fn alt_r_when_a_round_is_under_way_should_go_on_with_it() {
    for new_text in ["bag", "a cart and a cart"] {
        // Arrange: both carts of the document have been visited.
        let mut shell = round_from_the_middle("current-project").expect("the workbench opens");
        for (choice, value) in [("isReplaceShown", "true"), ("newText", new_text)] {
            shell.choose(choice, value);
        }
        go(&mut shell, "enter", &[(CART, 9..13, Message::None), (CART, 0..4, Message::End)]);

        // Act
        go(&mut shell, "alt-r", &[(PRICE, 2..6, Message::Any)]);

        // Assert
        go(&mut shell, "enter", &[(PRICE, 2..6, Message::NoMore)]);
        shell.open(CART);
        assert_eq!(shell.shell.text(), format!("{new_text} one\ncart two\n"));
    }
}

/// Covers QUICKFIND-020 and QUICKFIND-035: a round that begins with Replace Next ends before the new text, so nothing is replaced twice, also when the new text
/// has what is searched in it.
#[test]
fn alt_r_when_a_round_begins_with_it_should_end_before_the_new_text() {
    for new_text in ["bag", "cart", "cartwheel", "a cart and a cart"] {
        // Arrange: the second cart is selected, by the user and not by a step.
        let mut shell = PlacesShell::with_box(&[CART], "cart", "current-project").expect("the workbench opens");
        for (choice, value) in [("isReplaceShown", "true"), ("newText", new_text)] {
            shell.choose(choice, value);
        }
        shell.run("editor.set-selection", &[("anchor", "9"), ("head", "13")]);

        // Act
        let steps = [(); 3].map(|()| {
            shell.press("alt-r");
            (shell.at().0, shell.shell.text())
        });

        // Assert
        let second = format!("cart one\n{new_text} two\n");
        let price = format!("a {new_text} dear\n");
        assert_eq!(steps, [(CART, second), (PRICE, "a cart dear\n".to_owned()), (PRICE, price)], "{new_text}");
        let [last_step] = shell.shown(PRICE, ["lastStep"]);
        assert_eq!(last_step.get("status"), Some(&json!("not-found")), "{new_text}: {last_step}");
        shell.open(CART);
        assert_eq!(shell.shell.text(), format!("{new_text} one\n{new_text} two\n"));
    }
}

/// Covers QUICKFIND-035 and QUICKFIND-040: without the informational messages the status bar says neither that the end of a document was passed nor that there
/// are no more matches. The steps lead to the same places, the last one ends the same way, and then a new round begins.
#[test]
fn enter_when_informational_messages_are_off_should_end_the_round_without_one() {
    let mut ends = Vec::new();
    for shows_messages in [true, false] {
        // Arrange
        let mut shell = round_from_the_middle("current-project").expect("the workbench opens");
        let setting: Setting<bool> = Setting { name: "find.show-informational-messages", default: true, description: "" };
        shell.shell.context.update(|app| SettingsRegistry::set(app, &setting, shows_messages));
        shell.settle();
        let said = |message: Message| if shows_messages { message } else { Message::None };

        // Act
        let of_the_round = [(CART, 9..13, Message::None), (CART, 0..4, said(Message::End)), (PRICE, 2..6, Message::Any), (PRICE, 2..6, said(Message::NoMore))];
        go(&mut shell, "enter", &of_the_round);
        let [last_step] = shell.shown(PRICE, ["lastStep"]);

        // Assert
        ends.push(["status", "message"].map(|field| last_step.get(field).cloned().unwrap_or_default()));
        go(&mut shell, "enter", &[(PRICE, 2..6, said(Message::End))]);
    }
    let [with_messages, without] = [ends.first(), ends.get(1)];
    assert_eq!(with_messages, without);
    assert_eq!(with_messages.and_then(|[status, _]| status.as_str()), Some("not-found"));
}
