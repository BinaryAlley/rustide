//! Integration tests for a replacement that is still being worked out: nobody waits for it, it replaces everything or nothing, and never by an older text
//! (QUICKFIND-024; AGENTS.md rules 24 and 25). What runs in the background goes on only when a test lets it, so none of them looks at a clock.

use std::fs;

use rustide_commands::CommandOutcome;
use rustide_user_interface::{ClosedFolder, ClosedFolders};
use serde_json::json;

use crate::{
    quick_find_shell::{CLOSE, QuickFindShell, SET_CHOICE},
    replace_shell::{QUICK_REPLACE, REPLACE_ALL, REPLACE_NEXT, is_unsaved, open_to_replace, ready_to_replace, undo_steps},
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

/// Covers QUICKFIND-024 and FINDFILES-057: a text that would be larger than 64 MB afterwards is refused with a message, for the user and for an agent, and
/// nothing changes. The same box still replaces what fits.
#[test]
fn replace_all_when_the_text_would_be_too_large_should_say_so_and_change_nothing() {
    for is_agent in [false, true] {
        // Arrange
        let (text, new_text) = ("cart ".repeat(6_500), "x".repeat(10_000));
        let shell = ready_to_replace(&text, ("cart", &new_text)).expect("the box opens");
        shell.clear_status();

        // Act
        if is_agent {
            shell.run_as_an_agent(REPLACE_ALL, &[("text", "cart"), ("newText", &new_text)]);
        } else {
            shell.run(REPLACE_ALL, &[]);
        }

        // Assert
        assert!(shell.text() == text, "the text was changed, by an agent: {is_agent}");
        assert!(!is_unsaved(&shell) && undo_steps(&shell).is_empty(), "by an agent: {is_agent}");
        let step = shell.active_box()["lastStep"].clone();
        let message = if is_agent { step["message"].as_str().unwrap_or_default().to_owned() } else { shell.status() };
        assert!(message.contains("64 MB"), "by an agent: {is_agent}: {message:?}");
        assert_eq!(step["replacements"], 0, "by an agent: {is_agent}");
        shell.choose("newText", "bag");
        shell.run(REPLACE_ALL, &[]);
        assert!(shell.text() == "bag ".repeat(6_500), "by an agent: {is_agent}");
    }
}

/// Covers QUICKFIND-025, AGENTS.md rule 63 and MCPOPTIONS-054: from the moment when the document is closed to agents, a replacement that an agent has started
/// changes nothing in it any more. The user still replaces there.
#[test]
fn replace_when_the_document_is_closed_to_the_agent_meanwhile_should_change_nothing_more() {
    for command in [REPLACE_NEXT, REPLACE_ALL] {
        at_every_moment(|steps| {
            // Arrange
            let shell = ready_to_replace("cart one, cart two\n", ("cart", "box")).expect("the box opens");
            shell.select(0..4);
            let started = shell.start_as_an_agent(command, &[("text", "cart"), ("newText", "bag")]);
            let is_running = go_on(&shell, steps);
            let before = shell.text();

            // Act
            let closed = ClosedFolder::new(shell.folder().to_path_buf(), "This did not run. The folder is closed.");
            shell.context.update(|app| ClosedFolders::close(app, closed));
            shell.settle();

            // Assert
            assert!(matches!(started, CommandOutcome::Started { .. }), "{command}: {started:?}");
            assert!(steps > 0 || before.starts_with("cart one"), "{command}: the replacement did not run in the background");
            assert_eq!(shell.text(), before, "{command}, {steps} steps");
            shell.run(REPLACE_ALL, &[]);
            assert_eq!(shell.text(), before.replace("cart", "box"), "{command}, {steps} steps: the user cannot replace any more");
            is_running
        });
    }
}

/// Covers QUICKFIND-024: Replace Next replaces the match also when the box closes or looks for something else meanwhile, but then it goes to no next match.
#[test]
fn replace_next_when_the_box_closes_or_changes_meanwhile_should_replace_and_select_no_other_match() {
    let changes: [Change; 2] = [
        ("the box closes", |shell| drop(shell.start(CLOSE, &[]))),
        ("another search text", |shell| drop(shell.start("quick-find.set-choice", &[("choice", "text"), ("value", "two")]))),
    ];
    for (case, change) in changes {
        at_every_moment(|steps| {
            // Arrange
            let shell = ready_to_replace("cart one, cart two\n", ("cart", "bag")).expect("the box opens");
            shell.select(0..4);
            shell.start(REPLACE_NEXT, &[]);
            let is_running = go_on(&shell, steps);
            let was_at_the_next = shell.selection() == (9..13);

            // Act
            change(&shell);
            shell.settle();

            // Assert
            assert_eq!(shell.text(), "bag one, cart two\n", "{case}, {steps} steps");
            assert!(steps > 0 || !was_at_the_next, "{case}: the replacement did not run in the background");
            assert_eq!(shell.selection(), if was_at_the_next { 9..13 } else { 3..3 }, "{case}, {steps} steps");
            assert_eq!(undo_steps(&shell).len(), 1, "{case}, {steps} steps");
            is_running
        });
    }
}

/// Covers QUICKFIND-024: whenever the document closes before something was replaced, nothing is, neither in its file nor in another document, where the same
/// commands still work.
#[test]
fn replace_when_the_document_closes_at_any_moment_should_replace_nowhere() {
    for command in [REPLACE_NEXT, REPLACE_ALL] {
        at_every_moment(|steps| {
            // Arrange
            let shell = QuickFindShell::new().expect("the shell can be set up");
            shell.open("Other.txt", "cart\n").expect("the file opens");
            let path = shell.open("Shop.txt", "cart one\n").expect("the file opens");
            open_to_replace(&shell, ("cart", "bag"));
            shell.select(0..4);
            shell.start(command, &[]);
            let is_running = go_on(&shell, steps);
            if is_unsaved(&shell) {
                return is_running;
            }

            // Act
            shell.start("window.close-document", &[]);
            shell.settle();

            // Assert
            assert_eq!((shell.text().as_str(), is_unsaved(&shell)), ("cart\n", false), "{command}, {steps} steps");
            assert_eq!(fs::read_to_string(&path).ok().as_deref(), Some("cart one\n"), "{command}, {steps} steps");
            open_to_replace(&shell, ("cart", "bag"));
            shell.run(REPLACE_ALL, &[]);
            assert_eq!(shell.text(), "bag\n", "{command}, {steps} steps");
            is_running
        });
    }
}

/// Covers QUICKFIND-024 and QUICKFIND-034: Replace All in the selection stays in it, also when the box closes or looks in another place before the replacement
/// could begin, because the place is one of the choices of the moment when it was started.
#[test]
fn replace_all_when_the_place_changes_meanwhile_should_replace_only_in_the_selection() {
    let changes: [(Change, &str); 3] = [
        (("the box closes", |shell| drop(shell.start(CLOSE, &[]))), ""),
        (("another place is chosen", |shell| drop(shell.start(SET_CHOICE, &[("choice", "place"), ("value", "current-document")]))), ""),
        (
            ("the box closes and the text is edited", |shell| {
                shell.start("editor.set-selection", &[("anchor", "0"), ("head", "0")]);
                shell.start(CLOSE, &[]);
                shell.start("editor.insert-text", &[("text", "my ")]);
            }),
            "my ",
        ),
    ];
    for ((case, change), typed) in changes {
        at_every_moment(|steps| {
            // Arrange
            let shell = ready_to_replace("cart 1\ncart 2\ncart 3\ncart 4\n", ("car", "bag")).expect("the box opens");
            shell.select(7..20);
            shell.run(QUICK_REPLACE, &[]);
            assert_eq!(shell.active_box()["place"], "selection", "{case}: the selection is not searched");
            shell.start(SET_CHOICE, &[("choice", "text"), ("value", "cart")]);
            shell.start(REPLACE_ALL, &[]);
            let is_running = go_on(&shell, steps);

            // Act
            change(&shell);
            shell.settle();

            // Assert
            assert_eq!(shell.text(), format!("{typed}cart 1\nbag 2\nbag 3\ncart 4\n"), "{case}, {steps} steps");
            is_running
        });
    }
}

/// Covers QUICKFIND-020 and QUICKFIND-024: Replace Next is for the match that was selected when it was started, and never for another one that the user selects
/// before it is done.
#[test]
fn replace_next_when_another_match_is_selected_meanwhile_should_leave_that_one() {
    // Arrange
    let shell = ready_to_replace("cart 1\ncart 2\ncart 3\n", ("cart", "bag")).expect("the box opens");
    shell.select(0..4);
    shell.start(REPLACE_NEXT, &[]);

    // Act
    shell.start("editor.set-selection", &[("anchor", "14"), ("head", "18")]);
    shell.settle();

    // Assert
    let text = shell.text();
    assert!(text.ends_with("cart 2\ncart 3\n"), "a match was replaced that the user had only just selected: {text:?}");
}
