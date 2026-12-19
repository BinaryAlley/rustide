//! Integration tests for finding with Quick Find: the matches, their number, and going from one to the next (QUICKFIND-010 to QUICKFIND-015, QUICKFIND-019).

use rustide_commands::CommandOutcome;
use serde_json::{Value, json};

use crate::quick_find_shell::{CLOSE, FIND_NEXT, FIND_NEXT_SELECTED, FIND_PREVIOUS, FIND_PREVIOUS_SELECTED, QuickFindShell, lines_with, places_of};

/// A text in which "cart" is a word, the beginning of one, and written with a capital.
const SHOP: &str = "cart one\nCart two\ncarton three\ncart_4 cart\n";

/// What the status bar says when a search went on at the start of the document.
const BEGAN_AT_THE_START: &str = "The search began again at the start of the document.";

/// What the status bar says when a search went on at the end of the document.
const BEGAN_AT_THE_END: &str = "The search began again at the end of the document.";

/// Covers QUICKFIND-010, QUICKFIND-013, QUICKFIND-015 and QUICKFIND-019: typing counts the matches, as the options say, and selects none.
#[test]
fn set_choice_when_the_text_or_an_option_changes_should_count_the_matches() {
    let cases: [(&str, &[&str], u64); 9] = [
        ("cart", &[], 5),
        ("cart", &["matchCase"], 4),
        ("cart", &["matchWholeWord"], 3),
        ("cart", &["matchCase", "matchWholeWord"], 2),
        ("c.rt", &[], 0),
        ("c.rt", &["useRegularExpressions"], 5),
        ("^cart", &["useRegularExpressions"], 4),
        ("cart$", &["useRegularExpressions"], 1),
        (r"one\r?\nCart", &["useRegularExpressions"], 1),
    ];
    for (text, options, expected) in cases {
        // Arrange
        let shell = QuickFindShell::new().expect("the shell can be set up");
        shell.open("Shop.txt", SHOP).expect("the file opens");
        shell.find(text);

        // Act
        for option in options {
            shell.choose(option, "true");
        }

        // Assert
        let shown = shell.active_box();
        assert_eq!((&shown["matchCount"], &shown["isCountComplete"], &shown["error"]), (&json!(expected), &json!(true), &Value::Null), "{text}, {options:?}");
        assert_eq!(shown["selectedMatch"], Value::Null, "{text}, {options:?}: nothing is selected yet");
        for option in ["matchCase", "matchWholeWord", "useRegularExpressions"] {
            assert_eq!(shown[option], options.contains(&option), "{text}, {options:?}: {option}");
        }
    }
}

/// Covers QUICKFIND-013 and QUICKFIND-053: without a text there is nothing to count.
#[test]
fn set_choice_when_the_text_is_emptied_should_find_nothing_and_keep_the_box_open() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    shell.open("Shop.txt", SHOP).expect("the file opens");
    shell.find("cart");

    // Act
    shell.choose("text", "");

    // Assert
    let shown = shell.active_box();
    assert_eq!((&shown["isOpen"], &shown["text"], &shown["error"]), (&json!(true), &json!(""), &Value::Null), "{shown}");
    assert!(shown["matchCount"].as_u64().is_none_or(|count| count == 0), "{shown}");
}

/// Covers QUICKFIND-011 and QUICKFIND-013: one match after the other, and again from the other end, which the status bar says each time.
#[test]
fn find_next_when_run_again_and_again_should_go_round_the_matches() {
    let places = places_of("cart", &SHOP.to_lowercase());
    let forward = [(0, false), (1, false), (2, false), (3, false), (4, false), (0, true), (1, false)];
    let backward = [(4, true), (3, false), (2, false), (1, false), (0, false), (4, true), (3, false)];
    for (command, order, said) in [(FIND_NEXT, forward, BEGAN_AT_THE_START), (FIND_PREVIOUS, backward, BEGAN_AT_THE_END)] {
        // Arrange
        let shell = QuickFindShell::new().expect("the shell can be set up");
        shell.open("Shop.txt", SHOP).expect("the file opens");
        shell.find("cart");

        for (index, has_begun_again) in order {
            shell.clear_status();

            // Act
            shell.run(command, &[]);

            // Assert
            assert_eq!(shell.selection(), places[index], "{command} to match {index}");
            assert_eq!(shell.numbers(), (json!(index + 1), json!(5)), "{command} to match {index}");
            assert_eq!(shell.status() == said, has_begun_again, "{command} to match {index}: {}", shell.status());
        }
    }
}

/// Covers QUICKFIND-013: a match counts as selected when it is exactly the selection, whoever made that.
#[test]
fn set_selection_when_a_match_is_selected_should_show_which_one() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    shell.open("Shop.txt", SHOP).expect("the file opens");
    shell.find("cart");
    let second = places_of("Cart", SHOP)[0].clone();

    for (selected, expected) in [(second.clone(), json!(2)), (second.start..second.start, Value::Null), (second.start..second.end + 1, Value::Null)] {
        // Act
        shell.select(selected.clone());

        // Assert
        assert_eq!(shell.numbers(), (expected, json!(5)), "{selected:?}");
    }
}

/// Covers QUICKFIND-011: the match is scrolled into view, in both directions.
#[test]
fn find_next_when_the_match_is_off_the_screen_should_scroll_to_it() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    shell.open("Long.txt", &lines_with(900, "hay", &[(2, "needle"), (500, "needle")])).expect("the file opens");
    shell.find("needle");
    shell.run(FIND_NEXT, &[]);

    for (command, line) in [(FIND_NEXT, 500), (FIND_PREVIOUS, 2)] {
        // Act
        shell.run(command, &[]);

        // Assert
        assert!(shell.is_line_visible(line), "{command}: line {line} is not on the screen, which begins at {}", shell.first_visible_line());
    }
}

/// Covers QUICKFIND-011: the only match stays selected, and the status bar says that the search went round.
#[test]
fn find_next_when_the_only_match_is_selected_should_leave_it_selected() {
    for (command, said) in [(FIND_NEXT, BEGAN_AT_THE_START), (FIND_PREVIOUS, BEGAN_AT_THE_END)] {
        // Arrange
        let shell = QuickFindShell::new().expect("the shell can be set up");
        shell.open("Shop.txt", SHOP).expect("the file opens");
        shell.find("three");
        shell.run(FIND_NEXT, &[]);
        let selected = shell.selection();
        shell.clear_status();

        // Act
        shell.run(command, &[]);

        // Assert
        assert_eq!(selected, places_of("three", SHOP)[0], "{command}");
        assert_eq!((shell.selection(), shell.status().as_str()), (selected, said), "{command}");
    }
}

/// Covers QUICKFIND-011: matches that touch each other are gone through one by one.
#[test]
fn find_next_when_matches_touch_should_leave_none_out() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    shell.open("Row.txt", "aaaaaa\n").expect("the file opens");
    shell.find("aa");

    // Act
    let mut selected = Vec::new();
    for _ in 0..3 {
        shell.run(FIND_NEXT, &[]);
        selected.push(shell.selection());
    }

    // Assert
    assert_eq!(selected, [0..2, 2..4, 4..6]);
}

/// Covers the edge case "an empty match" of specs/search/quick-find.md: it counts, and Find Next always gets past it.
#[test]
fn find_next_when_matches_are_empty_should_go_from_one_to_the_next() {
    for (expression, text, expected) in [("^", "a\nb\nc", [2..2, 4..4, 0..0]), ("x*", "axxb", [1..3, 4..4, 0..0])] {
        // Arrange
        let shell = QuickFindShell::new().expect("the shell can be set up");
        shell.open("Lines.txt", text).expect("the file opens");
        shell.find("");
        shell.choose("useRegularExpressions", "true");
        shell.choose("text", expression);
        let count = shell.numbers().1;

        // Act
        let mut selected = Vec::new();
        for _ in &expected {
            shell.run(FIND_NEXT, &[]);
            selected.push(shell.selection());
        }

        // Assert
        assert_eq!((count, selected), (json!(3), expected.to_vec()), "{expression}");
    }
}

/// Covers the edge case "matches over several lines" of specs/search/quick-find.md.
#[test]
fn find_next_when_a_match_goes_over_lines_should_select_all_of_it() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    shell.open("Lines.txt", "one\r\ntwo\r\nthree").expect("the file opens");
    shell.find("");
    shell.choose("useRegularExpressions", "true");
    shell.choose("text", r"e\r?\nt\w+");

    // Act
    shell.run(FIND_NEXT, &[]);

    // Assert
    let text = shell.text();
    let lines: Vec<&str> = text.get(shell.selection()).unwrap_or_default().lines().collect();
    assert_eq!(lines, ["e", "two"], "{text:?}");
}

/// Covers QUICKFIND-011: the commands need no open box and take the last text, also in another document.
#[test]
fn find_next_when_the_box_is_closed_should_go_by_the_last_text() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    shell.open("Shop.txt", SHOP).expect("the file opens");
    shell.find("two");
    shell.run(CLOSE, &[]);
    let other = shell.open("Other.txt", "one\ntwo\n").expect("the file opens");

    // Act
    shell.run(FIND_NEXT, &[]);

    // Assert
    assert_eq!(shell.selection(), 4..7);
    assert_eq!(shell.box_of(&other)["isOpen"], false);
}

/// Covers QUICKFIND-011 and AGENTS.md rule 30: before anything was searched for there is nothing to go to, and that is said.
#[test]
fn find_next_when_nothing_was_searched_for_yet_should_refuse_and_move_nothing() {
    for command in [FIND_NEXT, FIND_PREVIOUS] {
        // Arrange
        let shell = QuickFindShell::new().expect("the shell can be set up");
        shell.open("Shop.txt", SHOP).expect("the file opens");
        shell.place_caret(3);

        // Act
        let outcome = shell.run(command, &[]);

        // Assert
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if !message.is_empty()), "{command}: {outcome:?}");
        assert_eq!(shell.selection(), 3..3, "{command}");
    }
}

/// Covers QUICKFIND-005 and QUICKFIND-012: the selected text or the word at the caret, without the box. The text joins the earlier ones.
#[test]
fn find_next_selected_when_there_is_text_at_the_caret_should_go_to_where_it_is_next() {
    let carts = places_of("cart", &SHOP.to_lowercase());
    let cases = [
        ("the next from a word", FIND_NEXT_SELECTED, 1..1, 1),
        ("the next from a selection", FIND_NEXT_SELECTED, carts[2].clone(), 3),
        ("the previous from a selection", FIND_PREVIOUS_SELECTED, carts[2].clone(), 1),
        ("the next from the last", FIND_NEXT_SELECTED, carts[4].clone(), 0),
    ];
    for (case, command, selected, expected) in cases {
        // Arrange
        let shell = QuickFindShell::new().expect("the shell can be set up");
        shell.open("Shop.txt", SHOP).expect("the file opens");
        shell.select(selected);

        // Act
        shell.run(command, &[]);

        // Assert
        assert_eq!(shell.selection(), carts[expected], "{case}");
        assert_eq!(shell.active_box()["isOpen"], false, "{case}");
        assert_eq!(shell.earlier_texts(), ["cart"], "{case}");
    }
}

/// Covers QUICKFIND-012 and AGENTS.md rule 30: where there is neither a selection nor a word, nothing else is searched for.
#[test]
fn find_next_selected_when_there_is_no_text_at_the_caret_should_refuse_and_move_nothing() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    shell.open("Gap.txt", "cart\n\ncart\n").expect("the file opens");
    shell.find("cart");
    shell.run(CLOSE, &[]);
    shell.place_caret(5);

    // Act
    let outcome = shell.run(FIND_NEXT_SELECTED, &[]);

    // Assert
    assert!(matches!(&outcome, CommandOutcome::Failed { message } if !message.is_empty()), "{outcome:?}");
    assert_eq!(shell.selection(), 5..5);
}

/// Covers QUICKFIND-012: it goes by the options, but the text is never an expression, and the open box shows it.
#[test]
fn find_next_selected_when_options_are_on_should_follow_them_but_take_the_text_as_it_is() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    let text = "a.c\nabc\nA.C\na.c\n";
    shell.open("Signs.txt", text).expect("the file opens");
    shell.find("");
    shell.choose("matchCase", "true");
    shell.choose("useRegularExpressions", "true");
    shell.select(0..3);

    // Act
    shell.run(FIND_NEXT_SELECTED, &[]);

    // Assert
    assert_eq!(shell.selection(), places_of("a.c", text)[1]);
    assert_eq!(shell.active_box()["text"], "a.c");
}

/// Covers QUICKFIND-013: while the user types, only the box says that nothing was found; after a command the status bar says it too. Nothing is an error, and
/// the selection stays.
#[test]
fn find_next_when_nothing_is_found_should_say_so_in_the_status_bar() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    shell.open("Shop.txt", SHOP).expect("the file opens");
    shell.select(1..3);
    shell.find("bicycle");
    let (status_while_typing, shown) = (shell.status(), shell.active_box());

    for command in [FIND_NEXT, FIND_PREVIOUS] {
        shell.clear_status();

        // Act
        shell.run(command, &[]);

        // Assert
        assert!(shell.status().contains("bicycle"), "{command}: {}", shell.status());
        assert_eq!(shell.selection(), 1..3, "{command}");
    }
    assert!(!status_while_typing.contains("bicycle"), "{status_while_typing}");
    assert_eq!(
        [&shown["matchCount"], &shown["isCountComplete"], &shown["selectedMatch"], &shown["error"]],
        [&json!(0), &json!(true), &Value::Null, &Value::Null]
    );
}

/// Covers QUICKFIND-011 and NAVHIST-020: a match far away is one jump, which Navigate Backward takes back. Typing in the box is none.
#[test]
fn find_next_when_the_match_is_far_away_should_be_a_jump_of_the_navigation_history() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    shell.open("Long.txt", &lines_with(300, "hay", &[(100, "needle")])).expect("the file opens");
    let at_first = shell.place_count();
    shell.find("needle");
    let after_typing = shell.place_count();

    // Act
    shell.run(FIND_NEXT, &[]);

    // Assert
    assert_eq!((after_typing, shell.place_count()), (at_first, at_first + 1));
    shell.run("view.navigate-backward", &[]);
    assert_eq!(shell.selection(), 0..0);
}

/// Covers QUICKFIND-014: typing leaves a collapsed region closed and shows its first line; going to the match opens it, and it stays open.
#[test]
fn find_next_when_the_match_is_in_a_collapsed_region_should_open_the_region() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    let text = format!("{}block\n{{\n    needle;\n}}\n{}", "hay\n".repeat(400), "hay\n".repeat(400));
    shell.open("Block.cs", &text).expect("the file opens");
    shell.run("editor.toggle-outlining-at-line", &[("line", "401")]);
    let is_collapsed = || shell.editor()["regions"][0]["isCollapsed"].clone();
    let was_collapsed = is_collapsed();
    shell.find("needle");
    let while_typing = (is_collapsed(), shell.is_line_visible(401));

    // Act
    shell.run(FIND_NEXT, &[]);

    // Assert
    assert_eq!(was_collapsed, true);
    assert_eq!(while_typing, (json!(true), true));
    assert_eq!(is_collapsed(), false);
    assert_eq!(shell.selection(), places_of("needle", &text)[0]);
    shell.run(CLOSE, &[]);
    assert_eq!(is_collapsed(), false, "it stays open");
}
