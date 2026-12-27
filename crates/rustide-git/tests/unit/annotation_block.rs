//! Unit tests for what the tooltip of a block says of its lines and its message.

use crate::annotation_block::{MESSAGE_CHARACTERS, MESSAGE_LINES, has_lone_return, have_nothing_in_their_place, limited, shown_numbers};

/// Covers GITLINK-043: lines are added when the version before has none in their place, and changed otherwise.
#[test]
fn have_nothing_in_their_place_when_the_versions_differ_should_tell_added_from_changed() {
    let before = "one\ntwo\nthree\n";
    let cases = [
        ("an added line", "one\nnew\ntwo\nthree\n", 1..2, Some(true)),
        ("a changed line", "one\nTWO\nthree\n", 1..2, Some(false)),
        ("a line that is the same", "one\nTWO\nthree\n", 2..3, None),
        ("an added and a changed line", "new\none\nTWO\nthree\n", 0..3, Some(false)),
    ];
    for (case, after, lines, expected) in cases {
        // Act
        let are_added = have_nothing_in_their_place(before, after, &lines);

        // Assert
        assert_eq!(are_added, expected, "case: {case}");
    }
}

/// Covers GITLINK-043: a message up to the limits is shown as it is, and the beginning of a longer one, also between characters of several bytes.
#[test]
fn limited_when_the_message_is_at_a_limit_should_cut_only_a_longer_one() {
    let (characters, lines) = ("\u{e4}".repeat(MESSAGE_CHARACTERS), vec!["a"; MESSAGE_LINES].join("\n"));
    let cases = [
        ("short", "short\n".to_owned(), "short".to_owned()),
        ("empty", String::new(), String::new()),
        ("as many characters as fit", characters.clone(), characters.clone()),
        ("one character more", format!("{characters}b"), format!("{characters}...")),
        ("as many lines as fit", lines.clone(), lines.clone()),
        ("one line more", format!("{lines}\nb"), format!("{lines}...")),
    ];
    for (case, message, expected) in cases {
        // Act
        let shown = limited(&message);

        // Assert
        assert_eq!(shown, expected, "case: {case}");
    }
}

/// Covers GITLINK-043: the numbers are those beside the text.
#[test]
fn shown_numbers_when_there_are_several_lines_should_name_the_first_and_the_last() {
    // Act
    let shown = [shown_numbers(&(0..1)), shown_numbers(&(2..5))];

    // Assert
    assert_eq!(shown, ["line 1", "lines 3 to 5"]);
}

/// Covers GITLINK-043: a text whose lines Git counts in another way is found.
#[test]
fn has_lone_return_when_a_line_ends_with_one_should_say_so() {
    // Act
    let found = ["a\r\nb\n", "a\rb", "a\r", ""].map(has_lone_return);

    // Assert
    assert_eq!(found, [false, true, true, false]);
}
