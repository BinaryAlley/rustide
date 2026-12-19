//! Integration tests for searches that are still running: typing goes on, and nothing that is out of date is shown (QUICKFIND-013, QUICKFIND-016; AGENTS.md
//! rules 24 and 25). What runs in the background goes on only when a test lets it, so none of them looks at a clock.

use rustide_commands::CommandOutcome;
use serde_json::{Value, json};

use crate::quick_find_shell::{CLOSE, FIND_NEXT, FIND_PREVIOUS, QUICK_FIND, QuickFindShell, SET_CHOICE, lines_with, places_of};

/// The most matches that are counted.
const MAXIMUM_COUNT: usize = 1_000_000;

/// Covers QUICKFIND-013 and QUICKFIND-016: the box takes the letter at once and does not wait for the search, not even in a long document.
#[test]
fn set_choice_when_the_document_is_long_should_take_the_text_before_the_matches_are_counted() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    shell.open("Long.txt", &lines_with(100_000, "hay", &[(10, "needle"), (99_990, "needle")])).expect("the file opens");
    shell.run(QUICK_FIND, &[]);

    // Act
    let outcome = shell.start(SET_CHOICE, &[("choice", "text"), ("value", "needle")]);
    let at_once = shell.active_box();
    shell.settle();

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!([&at_once["text"], &at_once["matchCount"], &at_once["isCountComplete"]], [&json!("needle"), &Value::Null, &json!(false)]);
    let shown = shell.active_box();
    assert_eq!((&shown["matchCount"], &shown["isCountComplete"]), (&json!(2), &json!(true)));
}

/// Covers QUICKFIND-016 and AGENTS.md rule 25: however far the searches of the letters before have come when the next letter is typed, the box shows the number
/// for its own text or none, at every step, and in the end that of the last text.
#[test]
fn set_choice_when_letters_are_typed_quickly_should_never_show_what_an_earlier_text_found() {
    for steps_between_letters in 0..8 {
        // Arrange
        let shell = QuickFindShell::new().expect("the shell can be set up");
        shell.open("Shop.txt", "c ca car cart carto\n").expect("the file opens");
        shell.run(QUICK_FIND, &[]);
        let counts = [("c", 5), ("ca", 4), ("car", 3), ("cart", 2), ("carto", 1), ("cart", 2)];
        let mut differences = Vec::new();

        // Act
        for (typed, count) in counts {
            shell.start(SET_CHOICE, &[("choice", "text"), ("value", typed)]);
            for step in 0..=steps_between_letters {
                let shown = shell.active_box();
                if shown["text"] != typed || ![Value::Null, json!(count)].contains(&shown["matchCount"]) {
                    differences.push(format!("{typed}, step {step}: {shown}"));
                }
                if step < steps_between_letters {
                    shell.context.executor().tick();
                }
            }
        }
        shell.settle();

        // Assert
        assert!(differences.is_empty(), "{steps_between_letters} steps: {}", differences.join("\n"));
        let shown = shell.active_box();
        assert_eq!(
            (&shown["text"], &shown["matchCount"], &shown["isCountComplete"]),
            (&json!("cart"), &json!(2), &json!(true)),
            "{steps_between_letters} steps"
        );
    }
}

/// Covers QUICKFIND-016: Find Next that comes before the search is done goes to the right match as soon as that is known.
#[test]
fn find_next_when_the_search_still_runs_should_go_to_the_match_once_it_is_known() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    let text = lines_with(50_000, "hay", &[(40_000, "needle"), (45_000, "needle")]);
    shell.open("Long.txt", &text).expect("the file opens");
    shell.run(QUICK_FIND, &[]);
    shell.start(SET_CHOICE, &[("choice", "text"), ("value", "needle")]);

    // Act
    shell.start(FIND_NEXT, &[]);
    shell.settle();

    // Assert
    assert_eq!(shell.selection(), places_of("needle", &text)[0]);
    assert_eq!(shell.numbers(), (json!(1), json!(2)));
}

/// Covers QUICKFIND-016 and the edge case of specs/search/quick-find.md about an edit in another place: Find Next goes by the text as it is then.
#[test]
fn find_next_when_the_text_was_edited_during_the_search_should_go_by_the_new_text() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    shell.open("Shop.txt", "one cart\n").expect("the file opens");
    shell.run(QUICK_FIND, &[]);
    shell.start(SET_CHOICE, &[("choice", "text"), ("value", "cart")]);

    // Act
    shell.start("editor.insert-text", &[("text", "a cart and ")]);
    shell.settle();
    shell.run(FIND_NEXT, &[]);

    // Assert
    let text = shell.text();
    assert_eq!(text, "a cart and one cart\n");
    assert_eq!((shell.numbers(), shell.selection()), ((json!(2), json!(2)), places_of("cart", &text)[1].clone()), "the caret stands behind the first one");
}

/// Covers QUICKFIND-016: closing the box ends the search, and nothing comes of it afterwards.
#[test]
fn close_when_a_search_runs_should_end_it() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    shell.open("Long.txt", &lines_with(50_000, "hay", &[(40_000, "needle")])).expect("the file opens");
    shell.run(QUICK_FIND, &[]);
    shell.start(SET_CHOICE, &[("choice", "text"), ("value", "needle")]);
    shell.start(FIND_NEXT, &[]);

    // Act
    shell.start(CLOSE, &[]);
    shell.settle();

    // Assert
    assert_eq!(shell.active_box()["isOpen"], false);
    assert_eq!((shell.selection(), shell.first_visible_line()), (0..0, 1), "the search that was ended moved something");
}

/// Covers QUICKFIND-006 and QUICKFIND-016: closing the document ends the search as well.
#[test]
fn close_document_when_a_search_runs_should_end_it() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    let other = shell.open("Other.txt", "one needle\n").expect("the file opens");
    shell.open("Long.txt", &lines_with(50_000, "hay", &[(40_000, "needle")])).expect("the file opens");
    shell.run(QUICK_FIND, &[]);
    shell.start(SET_CHOICE, &[("choice", "text"), ("value", "needle")]);
    shell.start(FIND_NEXT, &[]);
    let while_searching = shell.active_box();

    // Act
    shell.start("window.close-document", &[]);
    shell.settle();

    // Assert
    assert_eq!((&while_searching["isOpen"], &while_searching["isCountComplete"]), (&json!(true), &json!(false)));
    assert_eq!(shell.state("shell.documents")["active"], other.as_str());
    assert_eq!(shell.selection(), 0..0, "the search went on in the other document");
}

/// Covers the edge case "100,000 matches and more" of specs/search/quick-find.md: counting ends at a million, but every match can be reached.
#[test]
fn find_previous_when_there_are_more_matches_than_are_counted_should_reach_the_last_one() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    let text = format!("{}\n", "a".repeat(100)).repeat(MAXIMUM_COUNT / 100 + 1);
    let last = text.rfind('a').expect("the text has the letter");
    shell.open("Letters.txt", &text).expect("the file opens");
    shell.find("a");
    let shown = shell.active_box();

    // Act
    shell.run(FIND_PREVIOUS, &[]);
    let at_the_end = shell.selection();
    shell.run(FIND_PREVIOUS, &[]);
    let before_it = shell.selection();
    shell.run(FIND_NEXT, &[]);
    shell.run(FIND_NEXT, &[]);

    // Assert
    assert_eq!((&shown["matchCount"], &shown["isCountComplete"]), (&json!(MAXIMUM_COUNT), &json!(false)));
    assert_eq!((at_the_end, before_it), (last..last + 1, last - 1..last));
    assert_eq!(shell.selection(), 0..1, "after the last one comes the first");
}
