//! Integration tests for [`DocumentEdits`].

use std::{cell::RefCell, path::PathBuf, rc::Rc};

use gpui::App;
use rustide_platform::is_same_path;
use rustide_text::{ByteOffset, TextChange, TextSnapshot, TextVersion};
use rustide_user_interface::{DocumentEdits, DocumentEditsEvent, NavigationService};

use crate::file_command_shell::FileCommandShell;

/// Something that a follower was told of a document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Note {
    /// It was edited, and the edit ends in this line, counted from 1, of a text that has so many lines then.
    Edited(u32, usize),
    /// It was saved without so many edits.
    Saved(usize),
    /// Its edits are gone.
    Discarded,
}

/// What a follower was told, oldest first, with the document.
type Heard = Rc<RefCell<Vec<(PathBuf, Note)>>>;

/// Returns a follower's notes of what `shell` tells it from now on.
fn follow(shell: &FileCommandShell) -> Heard {
    let heard = Heard::default();
    let notes = Rc::clone(&heard);
    let follower = Rc::new(move |event: DocumentEditsEvent<'_>, _: &mut App| {
        let (path, note) = match event {
            DocumentEditsEvent::Edited { path, edit, after } => {
                (path, Note::Edited(edit.places().last().map_or(0, |place| place.new.end.line), after.line_count()))
            }
            DocumentEditsEvent::Saved { path, unsaved_count } => (path, Note::Saved(unsaved_count)),
            DocumentEditsEvent::Discarded { path } => (path, Note::Discarded),
        };
        notes.borrow_mut().push((path.to_path_buf(), note));
    });
    shell.context.update(|app| DocumentEdits::follow(app, follower));
    heard
}

/// Covers OUTPUT-052, ERRORLIST-033 and FINDFILES-039: everybody who follows hears of each edit in order, and what becomes of them in the end.
#[test]
fn follow_when_documents_are_edited_and_closed_should_tell_every_follower() {
    for (answer, last) in [("dont-save", Note::Discarded), ("save", Note::Saved(0))] {
        // Arrange
        let shell = FileCommandShell::new().expect("the shell can be set up");
        let first = follow(&shell);
        let second = follow(&shell);
        let path = shell.open("Cart.txt");
        shell.change(&path);

        // Act
        shell.insert_lines(&path, 0, 2);
        shell.insert_lines(&path, 4, 1);
        shell.run("window.close-document", &[]);
        let question = shell.state("shell.question")["id"].to_string();
        shell.run("window.answer-question", &[("question", &question), ("answer", answer)]);
        shell.settle();

        // Assert
        let expected = [Note::Edited(3, 3), Note::Edited(6, 6), last].map(|note| (path.clone(), note));
        assert_eq!(*first.borrow(), expected, "answer: {answer}");
        assert_eq!(*second.borrow(), expected, "answer: {answer}");
    }
}

/// Covers FINDREF-016 and FINDFILES-039: another spelling of the path means the same document where disks ignore capitals, so its edits count too.
#[test]
fn follow_when_an_edit_is_told_with_other_capitals_should_count_it_for_the_document() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let path = shell.open("Cart.txt");
    let other = path.with_file_name("CART.txt");
    shell.change(&path);
    let heard = follow(&shell);
    let (before, after) = (TextSnapshot::new("Cart", TextVersion::new(1)), TextSnapshot::new("\nCart", TextVersion::new(2)));
    let change = TextChange { start: ByteOffset::new(0), old_end: ByteOffset::new(0), new_end: ByteOffset::new(1) };

    // Act
    let gate = shell.hold_saving(&path);
    shell.run("file.save", &[]);
    shell.context.update(|app| NavigationService::report_edit(app, &other, &before, &after, change, after.position_of(ByteOffset::new(1))));
    drop(gate);
    shell.settle();

    // Assert
    let last = heard.borrow().last().map(|(_, note)| *note);
    assert_eq!(last, Some(Note::Saved(usize::from(is_same_path(&path, &other)))));
}

/// Covers FINDFILES-039: edits made while the file is being written are not in it, and a save that failed saved nothing.
#[test]
fn follow_when_a_document_is_edited_while_it_is_saved_should_tell_how_many_edits_are_not_in_the_file() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let path = shell.open("Cart.txt");
    shell.change(&path);
    shell.insert_lines(&path, 0, 1);
    let heard = follow(&shell);

    // Act
    let gate = shell.hold_saving(&path);
    shell.run("file.save", &[]);
    shell.insert_lines(&path, 0, 1);
    shell.insert_lines(&path, 0, 1);
    let before_the_end = heard.borrow().len();
    drop(gate);
    shell.settle();
    shell.change(&path);
    shell.fail_saving(&path, "The disk is full.");
    shell.run("file.save", &[]);
    shell.settle();

    // Assert
    assert_eq!(before_the_end, 2, "nothing is saved before the file is written");
    assert_eq!(heard.borrow().iter().skip(2).map(|(_, note)| *note).collect::<Vec<_>>(), [Note::Saved(2)]);
}
