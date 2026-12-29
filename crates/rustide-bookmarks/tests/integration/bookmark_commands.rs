//! Integration tests for the commands of the Edit menu, for how bookmarks follow the text, and for the marks (specs/editor/bookmarks.md).

use rustide_commands::CommandOutcome;
use serde_json::Value;

use crate::bookmarks_shell::{BookmarksShell, CART, draw};

/// Covers BOOKMARK-001 and BOOKMARK-002: at the caret a bookmark is set with the next number, and removed again.
#[test]
fn toggle_when_the_caret_is_in_a_document_should_set_and_remove_the_bookmark() {
    // Arrange
    let shell = BookmarksShell::new().expect("the shell sets up");
    let without_document = shell.offers("edit.toggle-bookmark").0;
    shell.open("Cart.cs");
    shell.set("Order.cs", &[2]);
    shell.put_caret("Cart.cs", "count");

    // Act
    let set = shell.run("edit.toggle-bookmark", &[]);
    let there = shell.bookmarks();
    let removed = shell.run("edit.toggle-bookmark", &[]);

    // Assert
    assert_eq!((without_document, shell.offers("edit.toggle-bookmark").0), (false, true));
    assert_eq!((set, removed), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert_eq!(there, [("Bookmark1".to_owned(), 2), ("Bookmark2".to_owned(), 5)]);
    assert_eq!(shell.lines(), [2]);
}

/// Covers BOOKMARK-001: a place that is none is refused.
#[test]
fn toggle_when_the_place_makes_no_sense_should_refuse_it() {
    // Arrange
    let shell = BookmarksShell::new().expect("the shell sets up");
    shell.open("Cart.cs");
    let path = shell.path("Cart.cs").to_string_lossy().into_owned();
    let cases: [&[(&str, &str)]; 7] = [
        &[("file", &path)],
        &[("line", "3")],
        &[("file", &path), ("line", "0")],
        &[("file", &path), ("line", "-1")],
        &[("file", &path), ("line", "99999999999")],
        &[("file", &path), ("line", "4000")],
        &[("file", "Cart.cs"), ("line", "3")],
    ];

    for arguments in cases {
        // Act
        let outcome = shell.run("edit.toggle-bookmark", arguments);

        // Assert
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{arguments:?}: {outcome:?}");
    }
    assert_eq!(shell.lines(), Vec::<u64>::new());
}

/// Covers BOOKMARK-003: the bookmark at the caret goes off and on, and the row says what it does.
#[test]
fn enable_when_the_caret_is_on_a_bookmark_should_switch_it() {
    // Arrange
    let shell = BookmarksShell::new().expect("the shell sets up");
    shell.open("Cart.cs");
    shell.put_caret("Cart.cs", "count");
    let without = shell.offers("edit.enable-bookmark");
    shell.run("edit.toggle-bookmark", &[]);
    let on = shell.offers("edit.enable-bookmark");

    // Act
    shell.run("edit.enable-bookmark", &[]);

    // Assert
    assert_eq!(without, (false, "Enable Bookmark".to_owned()));
    assert_eq!(on, (true, "Disable Bookmark".to_owned()));
    assert_eq!((shell.offers("edit.enable-bookmark"), shell.enabled()), ((true, "Enable Bookmark".to_owned()), vec![false]));
}

/// Covers BOOKMARK-004: all go off while one is on, and all on when none is.
#[test]
fn enable_all_when_some_are_on_should_switch_all_off_and_then_on() {
    // Arrange
    let shell = BookmarksShell::new().expect("the shell sets up");
    let without = shell.offers("edit.enable-all-bookmarks");
    shell.set("Cart.cs", &[1, 3]);
    shell.run_at("edit.enable-bookmark", "Cart.cs", 1);

    // Act
    let some_on = shell.offers("edit.enable-all-bookmarks").1;
    shell.run("edit.enable-all-bookmarks", &[]);
    let all_off = (shell.enabled(), shell.offers("edit.enable-all-bookmarks").1);
    shell.run("edit.enable-all-bookmarks", &[]);

    // Assert
    assert_eq!(without, (false, "Enable All Bookmarks".to_owned()));
    assert_eq!(some_on, "Disable All Bookmarks");
    assert_eq!(all_off, (vec![false, false], "Enable All Bookmarks".to_owned()));
    assert_eq!(shell.enabled(), [true, true]);
}

/// Covers BOOKMARK-020 and BOOKMARK-023: the commands go through all files in the order of the window, pass by one that is off, and go round.
#[test]
fn next_and_previous_when_there_are_bookmarks_should_go_round_in_order() {
    // Arrange
    let shell = BookmarksShell::new().expect("the shell sets up");
    let without = shell.offers("edit.next-bookmark").0;
    shell.set("Cart.cs", &[5]);
    shell.set("Order.cs", &[7, 3]);
    shell.set("Cart.cs", &[1]);
    shell.run_at("edit.enable-bookmark", "Order.cs", 3);

    // Act
    let forward = [(); 4].map(|()| {
        shell.run("edit.next-bookmark", &[]);
        shell.caret()
    });
    let backward = [(); 3].map(|()| {
        shell.run("edit.previous-bookmark", &[]);
        shell.caret()
    });

    // Assert
    let [first, second, third] = [("Cart.cs", 5), ("Order.cs", 7), ("Cart.cs", 1)].map(|(name, line)| Some((name.to_owned(), line)));
    assert!(!without);
    assert_eq!(forward, [first.clone(), second.clone(), third.clone(), first.clone()]);
    assert_eq!(backward, [third, second, first]);
}

/// Covers BOOKMARK-020: from a line without a bookmark the commands go on from the one that they went to last.
#[test]
fn next_when_the_caret_has_left_the_bookmark_should_go_on_from_the_last_one() {
    // Arrange
    let shell = BookmarksShell::new().expect("the shell sets up");
    shell.set("Cart.cs", &[1, 5, 8]);
    shell.run("edit.next-bookmark", &[]);
    shell.run("edit.next-bookmark", &[]);
    shell.put_caret("Cart.cs", "// end");

    // Act
    shell.run("edit.next-bookmark", &[]);

    // Assert
    assert_eq!(shell.caret(), Some(("Cart.cs".to_owned(), 8)));
}

/// Covers BOOKMARK-021: the commands for the folder stay in the folder of the bookmark at the caret.
#[test]
fn next_in_folder_when_the_bookmark_is_in_a_folder_should_stay_there() {
    // Arrange
    let shell = BookmarksShell::new().expect("the shell sets up");
    shell.set("Cart.cs", &[1, 3, 5, 7]);
    shell.run("bookmarks.new-folder", &[("name", "Later")]);
    let path = shell.path("Cart.cs").to_string_lossy().into_owned();
    for line in ["7", "3"] {
        shell.run("bookmarks.move", &[("file", &path), ("line", line), ("into", "Later")]);
    }
    shell.open("Cart.cs");
    shell.put_caret("Cart.cs", "void");

    // Act
    let inside = ["edit.next-bookmark-in-folder", "edit.next-bookmark-in-folder", "edit.previous-bookmark-in-folder"].map(|command| {
        shell.run(command, &[]);
        shell.caret().map(|(_, line)| line)
    });
    shell.put_caret("Cart.cs", "class");
    shell.run("edit.previous-bookmark-in-folder", &[]);

    // Assert
    assert_eq!(inside, [Some(7), Some(3), Some(7)]);
    assert_eq!(shell.caret().map(|(_, line)| line), Some(5));
}

/// Covers BOOKMARK-022: the commands for the document count lines from the caret, whatever the order of the window is.
#[test]
fn next_in_document_when_the_caret_is_between_should_go_by_line() {
    // Arrange
    let shell = BookmarksShell::new().expect("the shell sets up");
    shell.set("Order.cs", &[4]);
    shell.open("Cart.cs");
    let without = shell.offers("edit.next-bookmark-in-document").0;
    shell.set("Cart.cs", &[8, 2]);
    shell.put_caret("Cart.cs", "count");

    // Act
    let commands = ["edit.next-bookmark-in-document", "edit.next-bookmark-in-document", "edit.previous-bookmark-in-document"];
    let lines = commands.map(|command| {
        shell.run(command, &[]);
        shell.caret()
    });

    // Assert
    assert!(!without);
    assert_eq!(lines, [8, 2, 8].map(|line| Some(("Cart.cs".to_owned(), line))));
}

/// Covers BOOKMARK-023: the caret goes to the first character that is not white space, and a file that is gone leaves the bookmark there.
#[test]
fn go_to_when_the_file_is_there_or_gone_should_go_to_the_text_or_keep_the_bookmark() {
    // Arrange
    let shell = BookmarksShell::new().expect("the shell sets up");
    shell.open("Cart.cs");
    shell.set("Cart.cs", &[5]);
    shell.set("Gone.cs", &[3]);

    // Act
    shell.run("edit.next-bookmark", &[]);
    let at_text = (shell.caret(), shell.state("shell.documents").pointer("/documents/0/state/caret/character").and_then(Value::as_u64));
    shell.run("edit.next-bookmark", &[]);

    // Assert
    assert_eq!(at_text, (Some(("Cart.cs".to_owned(), 5)), Some(9)));
    // Its document says why it could not be read, as that of any other place in a file does (OUTPUT-052).
    let documents = shell.state("shell.documents");
    let gone = documents.get("documents").and_then(Value::as_array).into_iter().flatten().find(|document| document["title"] == "Gone.cs");
    assert_eq!(gone.and_then(|document| document.pointer("/state/status")), Some(&Value::from("failed")), "{documents}");
    assert_eq!(shell.lines(), [5, 3]);
}

/// Covers BOOKMARK-011 and BOOKMARK-012: a bookmark moves with what is typed above it, goes with its line, and is where the file has it when the edits are
/// thrown away.
#[test]
fn bookmarks_when_the_document_is_edited_should_follow_the_text() {
    // Arrange
    let shell = BookmarksShell::new().expect("the shell sets up");
    shell.open("Cart.cs");
    shell.set("Cart.cs", &[5, 8]);
    shell.select("Cart.cs", 0, 0);

    // Act
    shell.run("editor.insert-text", &[("text", "// one\n// two\n")]);
    let typed = shell.lines();
    shell.run("edit.undo", &[]);
    let undone = shell.lines();
    let start = CART.find("        count").unwrap_or_default();
    let end = CART.find("\n        total").unwrap_or_default();
    shell.select("Cart.cs", start, end);
    shell.run("edit.delete", &[]);

    // Assert
    assert_eq!((typed, undone), (vec![7, 10], vec![5, 8]));
    assert_eq!(shell.lines(), [7]);
}

/// Covers BOOKMARK-030: the bookmarks of the document go without a question, and the others stay.
#[test]
fn clear_in_document_when_others_have_bookmarks_should_leave_those() {
    // Arrange
    let shell = BookmarksShell::new().expect("the shell sets up");
    shell.open("Cart.cs");
    shell.set("Order.cs", &[2]);
    let without = shell.offers("edit.clear-all-bookmarks-in-document").0;
    shell.set("Cart.cs", &[1, 5]);

    // Act
    let outcome = shell.run("edit.clear-all-bookmarks-in-document", &[]);

    // Assert
    assert_eq!((without, outcome), (false, CommandOutcome::Completed));
    assert_eq!(shell.lines(), [2]);
}

/// Covers BOOKMARK-030: all go only after a yes, and the folders stay.
#[test]
fn clear_when_the_user_answers_should_do_what_the_answer_says() {
    // Arrange
    let shell = BookmarksShell::new().expect("the shell sets up");
    let without = shell.offers("edit.clear-bookmarks").0;
    shell.set("Cart.cs", &[1, 5]);
    shell.run("bookmarks.new-folder", &[("name", "Later")]);

    // Act
    let ask_and_answer = |answer: &str| {
        let outcome = shell.run("edit.clear-bookmarks", &[]);
        let while_asked = shell.lines();
        let CommandOutcome::Asked { question } = outcome else { panic!("{outcome:?}") };
        shell.run("window.answer-question", &[("question", &question.to_string()), ("answer", answer)]);
        while_asked
    };
    let while_asked = ask_and_answer("no");
    let after_no = shell.lines();
    ask_and_answer("yes");

    // Assert
    assert_eq!((without, while_asked, after_no), (false, vec![1, 5], vec![1, 5]));
    assert_eq!(shell.lines(), Vec::<u64>::new());
    assert_eq!(shell.state("editor.bookmarks").pointer("/folders/0").and_then(|name| name.as_str()), Some("Later"));
}

/// Covers BOOKMARK-010: the margin has the icon of a bookmark in its line, another one when it is off, and none without the bookmark.
#[test]
fn margin_when_a_line_has_a_bookmark_should_show_its_icon() {
    // Arrange
    let mut shell = BookmarksShell::new().expect("the shell sets up");
    shell.open("Cart.cs");
    let mut window = shell.open_window();
    let mut icons = || {
        draw(&mut window);
        window.update(|drawn, _| drawn.painted_quads().len())
    };
    let without = icons();

    // Act
    shell.set("Cart.cs", &[5]);
    let marked = icons();
    shell.run_at("edit.toggle-bookmark", "Cart.cs", 5);
    let removed = icons();

    // Assert
    assert!(marked > without, "the scroll bar shows no mark: {without} and {marked}");
    assert_eq!(removed, without);
}

/// Covers BOOKMARK-010: a bookmark that is off has another icon than one that is on, and both have the same mark in the scroll bar.
#[test]
fn margin_when_a_bookmark_is_switched_off_should_keep_its_mark() {
    // Arrange
    let mut shell = BookmarksShell::new().expect("the shell sets up");
    shell.open("Cart.cs");
    let mut window = shell.open_window();
    shell.set("Cart.cs", &[5]);
    draw(&mut window);
    let on = window.update(|drawn, _| drawn.painted_quads().len());

    // Act
    shell.run_at("edit.enable-bookmark", "Cart.cs", 5);
    draw(&mut window);

    // Assert
    let off = window.update(|drawn, _| drawn.painted_quads().len());
    assert_eq!((shell.enabled(), off), (vec![false], on));
}

/// Covers BOOKMARK-023: when the file has fewer lines by now, the caret goes to its end.
#[test]
fn go_to_when_the_file_has_become_shorter_should_go_to_its_end() {
    // Arrange
    let shell = BookmarksShell::new().expect("the shell sets up");
    shell.set("Cart.cs", &[8]);
    let shorter = "class Cart\n{ }";
    shell.files.write("Shop/Cart.cs", shorter);

    // Act
    let outcome = shell.run("edit.next-bookmark", &[]);

    // Assert
    let documents = shell.state("shell.documents");
    assert_eq!((outcome, shell.caret()), (CommandOutcome::Completed, Some(("Cart.cs".to_owned(), 2))));
    assert_eq!(documents.pointer("/documents/0/state/selection/head").and_then(Value::as_u64), u64::try_from(shorter.len()).ok(), "{documents}");
}
