//! Integration tests for the order in which Quick Find goes through the documents of a wider place, and for what goes along (QUICKFIND-035).
//!
//! When the step that leaves a document has also passed its end, the spec does not say whether the status bar tells that, so no test looks at it there.

use std::ops::Range;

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

/// Puts the caret of the file `name` at `offset`, as the user does, and makes it the active one.
fn place_caret(shell: &PlacesShell, name: &str, offset: usize) {
    shell.open(name);
    let place = offset.to_string();
    shell.run("editor.set-selection", &[("anchor", &place), ("head", &place)]);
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
