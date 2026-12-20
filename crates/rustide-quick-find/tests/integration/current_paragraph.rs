//! Integration tests for the current block of a file without declarations, such as a text file: the paragraph (QUICKFIND-038). The block of a C# file is tested
//! in `rustide`, which knows the language. What the tests had to settle: the entry of the block in `places` has the whole label as `label`.

use std::ops::Range;

use rustide_commands::CommandOutcome;
use serde_json::{Value, json};

use crate::{
    quick_find_shell::{CLOSE, FIND_NEXT, QuickFindShell, SET_CHOICE},
    replace_shell::{REPLACE_ALL, UNDO},
};

/// Two paragraphs between empty lines. The last line has no line break.
const SHOP: &str = "\ncart 1\n  cart 2 cart 3\n\n\ncart 4\ncart 5";

/// The first paragraph.
const FIRST: Range<usize> = 1..23;

/// The second paragraph.
const SECOND: Range<usize> = 26..39;

/// The offset of the empty line between them.
const BETWEEN: usize = 24;

/// Returns a shell with the document [`SHOP`], the caret at `caret`, and the box that looks for `cart`.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn opened_at(caret: usize) -> Result<QuickFindShell, String> {
    let shell = QuickFindShell::new()?;
    shell.open("Shop.txt", SHOP)?;
    shell.place_caret(caret);
    shell.find("cart");
    Ok(shell)
}

/// Returns the place of the box, where the searched area is, and the number of matches.
fn searched(shell: &QuickFindShell) -> [Value; 3] {
    let shown = shell.active_box();
    ["place", "searchedRange", "matchCount"].map(|field| shown.get(field).cloned().unwrap_or_default())
}

/// Returns what [`searched`] returns while the paragraph at `range` is searched and has `count` matches.
fn in_paragraph(range: &Range<usize>, count: usize) -> [Value; 3] {
    [json!("current-block"), json!({ "start": range.start, "end": range.end }), json!(count)]
}

/// Returns the first place that the box offers, with its label.
fn first_place(shell: &QuickFindShell) -> (Value, Value) {
    let shown = shell.active_box();
    let field = |name: &str| shown.pointer(&format!("/places/0/{name}")).cloned().unwrap_or_default();
    (field("name"), field("label"))
}

/// Covers QUICKFIND-038: the block is the lines around the caret up to the next empty line, to the last letter.
#[test]
fn current_block_when_the_file_is_a_text_should_be_the_paragraph() {
    for (caret, paragraph, count) in [(1, FIRST, 3), (12, FIRST, 3), (28, SECOND, 2), (35, SECOND, 2)] {
        // Arrange
        let shell = opened_at(caret).expect("the box opens");
        let offered = first_place(&shell);

        // Act
        shell.choose("place", "current-block");

        // Assert
        assert_eq!(offered, (json!("current-block"), json!("Current block (Current Paragraph)")), "at {caret}");
        assert_eq!(searched(&shell), in_paragraph(&paragraph, count), "at {caret}");
    }
}

/// Covers QUICKFIND-038: there is no block on an empty line, so it is not offered and cannot be chosen.
#[test]
fn current_block_when_the_line_is_empty_should_not_be_offered() {
    for caret in [0, BETWEEN] {
        // Arrange
        let shell = opened_at(caret).expect("the box opens");

        // Act
        let outcome = shell.run(SET_CHOICE, &[("choice", "place"), ("value", "current-block")]);

        // Assert
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "at {caret}: {outcome:?}");
        assert_eq!(first_place(&shell).0, "current-document", "at {caret}");
        assert_eq!(searched(&shell), [json!("current-document"), Value::Null, json!(5)], "at {caret}");
    }
}

/// Covers QUICKFIND-038: a line with only spaces counts as empty.
#[test]
fn current_block_when_a_line_has_only_spaces_should_end_there() {
    for (caret, expected) in [(2, in_paragraph(&(0..6), 1)), (8, [json!("current-document"), Value::Null, json!(2)])] {
        // Arrange
        let shell = QuickFindShell::new().expect("the shell can be set up");
        shell.open("Shop.txt", "cart 1\n   \ncart 2\n").expect("the file opens");
        shell.place_caret(caret);
        shell.find("cart");

        // Act
        shell.run(SET_CHOICE, &[("choice", "place"), ("value", "current-block")]);

        // Assert
        assert_eq!(searched(&shell), expected, "at {caret}");
    }
}

/// Covers QUICKFIND-011 and QUICKFIND-038: the steps stay in the paragraph. It follows the caret into another one, and stays on an empty line.
#[test]
fn current_block_when_the_user_goes_to_another_paragraph_should_follow() {
    // Arrange
    let shell = opened_at(3).expect("the box opens");
    shell.choose("place", "current-block");
    let steps = [(); 4].map(|()| {
        shell.run(FIND_NEXT, &[]);
        shell.selection().start
    });
    let after_steps = searched(&shell);

    // Act
    shell.place_caret(BETWEEN);
    let between = searched(&shell);
    shell.place_caret(28);

    // Assert
    assert_eq!((steps, after_steps), ([1, 10, 17, 1], in_paragraph(&FIRST, 3)));
    assert_eq!((between, searched(&shell)), (in_paragraph(&FIRST, 3), in_paragraph(&SECOND, 2)));
}

/// Covers QUICKFIND-038: when the caret went to another block right after an edit, that one is not known yet. The replacement waits for it and does not replace
/// in the block where the caret was before.
#[test]
fn replace_all_when_the_new_block_is_not_known_yet_should_wait_for_it() {
    // Arrange
    let shell = opened_at(1).expect("the box opens");
    for (choice, value) in [("isReplaceShown", "true"), ("newText", "bag"), ("place", "current-block")] {
        shell.choose(choice, value);
    }
    assert_eq!(searched(&shell), in_paragraph(&FIRST, 3));
    shell.start("editor.insert-text", &[("text", "my ")]);
    shell.start("editor.set-selection", &[("anchor", "31"), ("head", "31")]);

    // Act
    let outcome = shell.start(REPLACE_ALL, &[]);
    shell.settle();

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    assert_eq!(shell.text(), "\nmy cart 1\n  cart 2 cart 3\n\n\nbag 4\nbag 5");
}

/// Covers QUICKFIND-021 and QUICKFIND-038: Replace All stays in the block, which grows with the new texts, and one Undo takes back the texts and the area.
#[test]
fn replace_all_when_the_block_is_searched_should_replace_only_there() {
    // Arrange
    let shell = opened_at(1).expect("the box opens");
    for (choice, value) in [("isReplaceShown", "true"), ("newText", "wagon"), ("place", "current-block")] {
        shell.choose(choice, value);
    }

    // Act
    shell.run(REPLACE_ALL, &[]);
    let replaced = (shell.text(), searched(&shell));
    shell.focus_document();
    shell.run(UNDO, &[]);

    // Assert
    assert_eq!(replaced, ("\nwagon 1\n  wagon 2 wagon 3\n\n\ncart 4\ncart 5".to_owned(), in_paragraph(&(1..26), 0)));
    assert_eq!((shell.text().as_str(), searched(&shell)), (SHOP, in_paragraph(&FIRST, 3)));
}

/// Covers QUICKFIND-024 and QUICKFIND-038: when the box closes, or looks in another place, before the block is known, nobody can say any more where to replace.
/// Then nothing is replaced, and the status bar says so.
#[test]
fn replace_all_when_the_block_never_gets_known_should_replace_nothing_and_say_so() {
    let changes: [(&str, &[(&str, &str)]); 2] = [(CLOSE, &[]), (SET_CHOICE, &[("choice", "place"), ("value", "current-document")])];
    for (command, arguments) in changes {
        // Arrange
        let shell = opened_at(1).expect("the box opens");
        for (choice, value) in [("isReplaceShown", "true"), ("newText", "bag"), ("place", "current-block")] {
            shell.choose(choice, value);
        }
        shell.start("editor.insert-text", &[("text", "my ")]);
        shell.start("editor.set-selection", &[("anchor", "31"), ("head", "31")]);
        let text = shell.text();
        shell.start(REPLACE_ALL, &[]);

        // Act
        shell.start(command, arguments);
        shell.settle();

        // Assert
        assert_eq!(shell.text(), text, "{command}");
        let message = shell.status();
        assert!(message.contains("Nothing was replaced"), "{command}: {message}");
    }
}
