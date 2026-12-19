//! Integration tests for a replacement that is still being worked out: nobody waits for it, it replaces everything or nothing, and never by an older text
//! (QUICKFIND-024; AGENTS.md rules 24 and 25). What runs in the background goes on only when a test lets it, so none of them looks at a clock.

use serde_json::json;

use crate::{
    quick_find_shell::{CLOSE, QuickFindShell},
    replace_shell::{REPLACE_ALL, REPLACE_NEXT, is_unsaved, open_to_replace, ready_to_replace, undo_steps},
};

/// Something that happens while a replacement runs: what it is called, and how it is done.
type Change = (&'static str, fn(&QuickFindShell));

/// More steps in the background than any replacement of the tests takes.
const MANY_STEPS: usize = 10_000;

/// Runs `test` with 0, 1, 2 and more steps in the background, until it says that nothing was left to do.
fn at_every_moment(mut test: impl FnMut(usize) -> bool) {
    for steps in 0..MANY_STEPS {
        if !test(steps) {
            return;
        }
    }
}

/// Lets `steps` steps in the background of `shell` happen. Returns whether there were that many.
fn go_on(shell: &QuickFindShell, steps: usize) -> bool {
    (0..steps).all(|_| shell.context.executor().tick())
}

/// Covers QUICKFIND-024 and AGENTS.md rule 24: 100,000 matches are replaced in one go and one step, and the command returns before that.
#[test]
fn replace_all_when_there_are_very_many_matches_should_not_keep_the_user_waiting() {
    // Arrange
    let text = "cart ".repeat(100_000);
    let shell = ready_to_replace(&text, ("cart", "bag")).expect("the box opens");

    // Act
    shell.start(REPLACE_ALL, &[]);
    let at_once = shell.text();
    shell.settle();

    // Assert
    assert!(at_once == text, "the command replaced everything before it returned");
    assert!(shell.text() == "bag ".repeat(100_000), "not every match was replaced");
    assert_eq!((shell.status().as_str(), undo_steps(&shell)), ("100000 matches were replaced.", vec!["Replace All".to_owned()]));
}

/// Covers QUICKFIND-024: more matches than are counted are replaced all the same.
#[test]
fn replace_all_when_there_are_more_matches_than_are_counted_should_replace_them_all() {
    // Arrange
    let shell = ready_to_replace(&format!("{}\n", "a".repeat(100)).repeat(10_001), ("a", "b")).expect("the box opens");

    // Act
    shell.run(REPLACE_ALL, &[]);

    // Assert
    assert!(shell.text() == format!("{}\n", "b".repeat(100)).repeat(10_001), "not every match was replaced");
    assert_eq!(shell.status(), "1000100 matches were replaced.");
}

/// Covers QUICKFIND-024 and AGENTS.md rule 25: whenever somebody types meanwhile, that stays, and everything is replaced in the text as it is then, also what
/// was typed before the end.
#[test]
fn replace_all_when_the_text_is_edited_meanwhile_should_replace_in_the_new_text() {
    at_every_moment(|steps| {
        // Arrange
        let shell = ready_to_replace("cart one, cart two\n", ("cart", "bag")).expect("the box opens");
        shell.start(REPLACE_ALL, &[]);
        let is_running = go_on(&shell, steps);

        // Act
        shell.start("editor.insert-text", &[("text", "my cart, ")]);
        shell.settle();

        // Assert
        let text = shell.text();
        assert!(["my bag, bag one, bag two\n", "my cart, bag one, bag two\n"].contains(&text.as_str()), "{steps} steps: {text:?}");
        assert!(steps > 0 || text.starts_with("my bag"), "what was typed before anything was worked out is replaced too: {text:?}");
        is_running
    });
}

/// Covers QUICKFIND-024: whoever presses Alt+A and then Esc at once, or goes on typing in the box, means the replacement that was started.
#[test]
fn replace_all_when_the_box_closes_or_changes_meanwhile_should_go_on_with_its_own_texts() {
    let changes: [Change; 5] = [
        ("the box closes", |shell| drop(shell.start(CLOSE, &[]))),
        ("another search text", |shell| drop(shell.start("quick-find.set-choice", &[("choice", "text"), ("value", "two")]))),
        ("another new text", |shell| drop(shell.start("quick-find.set-choice", &[("choice", "newText"), ("value", "box")]))),
        ("another option", |shell| drop(shell.start("quick-find.set-choice", &[("choice", "matchCase"), ("value", "true")]))),
        ("no row for the new text", |shell| drop(shell.start("quick-find.set-choice", &[("choice", "isReplaceShown"), ("value", "false")]))),
    ];
    for (case, change) in changes {
        at_every_moment(|steps| {
            // Arrange
            let shell = ready_to_replace("Cart one, cart two\n", ("cart", "bag")).expect("the box opens");
            shell.start(REPLACE_ALL, &[]);
            let is_running = go_on(&shell, steps);

            // Act
            change(&shell);
            shell.settle();

            // Assert
            assert_eq!((shell.text().as_str(), undo_steps(&shell).len()), ("bag one, bag two\n", 1), "{case}, {steps} steps");
            is_running
        });
    }
}

/// Covers QUICKFIND-024: a document that closes meanwhile takes the replacement with it, and no other document gets it.
#[test]
fn replace_all_when_the_document_closes_meanwhile_should_replace_nowhere() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    let other = shell.open("Other.txt", "cart\n").expect("the file opens");
    let path = shell.open("Shop.txt", "cart one\n").expect("the file opens");
    open_to_replace(&shell, ("cart", "bag"));
    let was_open = shell.box_of(&path)["isReplaceShown"].clone();

    // Act
    shell.start(REPLACE_ALL, &[]);
    shell.start("window.close-document", &[]);
    shell.settle();

    // Assert
    assert_eq!((was_open, &shell.state("shell.documents")["active"]), (json!(true), &json!(other)));
    assert_eq!((shell.text().as_str(), is_unsaved(&shell)), ("cart\n", false));
    shell.run("file.open-file", &[("path", &path)]);
    assert_eq!(shell.text(), "cart one\n");
}

/// Covers QUICKFIND-024 and AGENTS.md rule 25: Replace Next never changes a place that has moved or is no match any more.
#[test]
fn replace_next_when_the_text_is_edited_meanwhile_should_keep_what_was_typed() {
    at_every_moment(|steps| {
        // Arrange
        let shell = ready_to_replace("one cart two cart\n", ("cart", "bag")).expect("the box opens");
        shell.select(4..8);
        shell.start(REPLACE_NEXT, &[]);
        let is_running = go_on(&shell, steps);

        // Act
        shell.start("editor.insert-text", &[("text", "my ")]);
        shell.settle();

        // Assert
        let text = shell.text();
        assert_eq!(text.matches("my ").count(), 1, "{steps} steps: {text:?}");
        assert!(text.starts_with("one ") && text.ends_with('\n') && text.contains(" two"), "{steps} steps: {text:?}");
        is_running
    });
}

/// Covers QUICKFIND-024: two replacements, one right after the other, end with what both give, each a step of its own.
#[test]
fn replace_all_when_started_twice_should_do_both_in_their_order() {
    // Arrange
    let shell = ready_to_replace("cart one\n", ("cart", "bag")).expect("the box opens");

    // Act
    shell.start(REPLACE_ALL, &[]);
    shell.start("quick-find.set-choice", &[("choice", "text"), ("value", "bag")]);
    shell.start("quick-find.set-choice", &[("choice", "newText"), ("value", "box")]);
    shell.start(REPLACE_ALL, &[]);
    shell.settle();

    // Assert
    assert_eq!(shell.text(), "box one\n");
    assert_eq!(undo_steps(&shell).len(), 2);
}
