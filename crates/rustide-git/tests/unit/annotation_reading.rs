//! Unit tests for [`tell_notes`] and what the margin says.

use std::{
    ops::Range,
    sync::Arc,
    time::{Duration, UNIX_EPOCH},
};

use gpui::TestAppContext;
use rustide_text::{TextSnapshot, TextVersion};

use crate::{
    AnnotatedCommit, AnnotatedLines, CommitPerson, RepositoryPath, RunningAnnotationRead, StoredText,
    annotation_reading::{PART_DELAY, ToldNotes, tell_notes},
    annotations::ArrivingAnnotations,
};

/// Returns what Git says of `lines`, which a commit changed with which the history begins on this computer when `is_history_cut_off`.
fn told(lines: Range<usize>, is_history_cut_off: bool) -> AnnotatedLines {
    let author = CommitPerson { name: "Ada Example".to_owned(), email: "ada@example.invalid".to_owned() };
    let id = format!("{}123456789abcdef", u8::from(is_history_cut_off));
    let author_date = UNIX_EPOCH.checked_add(Duration::from_hours(24 * 365));
    let commit = AnnotatedCommit { id, author, author_date, summary: "a change".to_owned(), is_history_cut_off };
    AnnotatedLines { commit: Arc::new(commit), path: RepositoryPath::from_bytes(b"a.txt".to_vec()), original_first_line: 0, lines, previous: None }
}

/// Returns the notes of a text of three lines and one that is not committed.
fn arriving() -> ArrivingAnnotations {
    let stored = StoredText { path: RepositoryPath::from_bytes(b"a.txt".to_vec()), text: "a\nb\nc\n".to_owned() };
    ArrivingAnnotations::new(&stored, &TextSnapshot::new("a\nb\nc\nnew\n", TextVersion::default()))
}

/// Returns the texts of each note.
fn words(part: &ToldNotes) -> Vec<(Range<usize>, String, String, String)> {
    part.notes.iter().map(|note| (note.lines.clone(), note.link.to_string(), note.text.to_string(), note.end.to_string())).collect()
}

/// Covers GITLINK-040, GITLINK-042 and GITLINK-044.
#[gpui::test]
fn tell_notes_when_lines_come_one_after_the_other_should_tell_them_in_parts(context: &mut TestAppContext) {
    // Arrange
    let (sender, found) = async_channel::unbounded();
    let (part_sender, parts) = async_channel::bounded(1);
    let executor = context.background_executor.clone();
    executor.spawn(tell_notes(arriving(), RunningAnnotationRead { found, guard: None }, executor.clone(), part_sender)).detach();
    sender.try_send(Ok(told(0..2, false))).expect("it is listened to");
    context.run_until_parked();
    let first = parts.try_recv().expect("the first lines are told at once");

    // Act
    sender.try_send(Ok(told(2..3, true))).expect("it is listened to");
    drop(sender);
    context.executor().advance_clock(PART_DELAY);
    context.run_until_parked();
    let last = parts.try_recv().expect("the others are told a little later");

    // Assert
    let day = |shown: &str| shown.trim_start_matches("\u{2264} ").chars().filter(char::is_ascii_digit).count();
    let [(lines, link, author, date), (added, no_link, not_committed, no_date)] = words(&first).try_into().expect("there are two notes");
    assert_eq!((lines, link.as_str(), author.as_str(), day(&date)), (0..2, "01234567", "Ada Example", 8));
    assert_eq!((added, no_link.as_str(), not_committed.as_str(), no_date.as_str()), (3..4, "", "Not committed", ""));
    assert!(first.ending.is_none());
    assert_eq!(last.ending, Some(Ok(())));
    assert!(words(&last).iter().any(|(range, _, _, end)| *range == (2..3) && end.starts_with('\u{2264}')), "{:?}", words(&last));
    assert!(parts.is_closed());
}

/// Covers GITLINK-044: what Git says is told, and so is an end that comes too early.
#[gpui::test]
fn tell_notes_when_git_does_not_tell_of_every_line_should_say_why(context: &mut TestAppContext) {
    for (case, reason, expected) in [("Git says why", Some("it is broken"), "it is broken"), ("Git says nothing", None, "Git ended before")] {
        // Arrange
        let (sender, found) = async_channel::unbounded();
        let (part_sender, parts) = async_channel::bounded(1);
        if let Some(told_reason) = reason {
            let _is_sent = sender.try_send(Err(told_reason.to_owned())).is_ok();
        }
        drop(sender);
        let executor = context.background_executor.clone();

        // Act
        executor.spawn(tell_notes(arriving(), RunningAnnotationRead { found, guard: None }, executor.clone(), part_sender)).detach();
        context.run_until_parked();
        let ending = parts.try_recv().ok().and_then(|part| part.ending).or_else(|| {
            context.executor().advance_clock(PART_DELAY);
            context.run_until_parked();
            parts.try_recv().ok().and_then(|part| part.ending)
        });

        // Assert
        assert!(matches!(&ending, Some(Err(told_reason)) if told_reason.starts_with(expected)), "case: {case}: {ending:?}");
    }
}

/// Covers GITLINK-044: a tab that was closed ends the work.
#[gpui::test]
fn tell_notes_when_nobody_listens_should_let_go_of_git(context: &mut TestAppContext) {
    // Arrange
    let (sender, found) = async_channel::unbounded();
    let (part_sender, parts) = async_channel::bounded(1);
    let executor = context.background_executor.clone();
    executor.spawn(tell_notes(arriving(), RunningAnnotationRead { found, guard: None }, executor.clone(), part_sender)).detach();
    drop(parts);

    // Act
    let _is_sent = sender.try_send(Ok(told(0..1, false))).is_ok();
    context.run_until_parked();

    // Assert
    assert!(sender.is_closed());
}

/// Covers GITBASE-090: hostile characters in the name of an author are drawn as replacement characters beside the lines.
#[gpui::test]
fn tell_notes_when_a_name_holds_hostile_characters_should_replace_them(context: &mut TestAppContext) {
    // Arrange
    let (sender, found) = async_channel::unbounded();
    let (part_sender, parts) = async_channel::bounded(1);
    let executor = context.background_executor.clone();
    let mut hostile = told(0..3, false);
    let author = CommitPerson { name: "\u{202E}adA\u{1b}[31m".to_owned(), email: "ada@example.invalid".to_owned() };
    hostile.commit = Arc::new(AnnotatedCommit { author, ..AnnotatedCommit::clone(&hostile.commit) });
    sender.try_send(Ok(hostile)).expect("it is listened to");

    // Act
    executor.spawn(tell_notes(arriving(), RunningAnnotationRead { found, guard: None }, executor.clone(), part_sender)).detach();
    context.run_until_parked();

    // Assert
    let first = parts.try_recv().expect("the lines are told");
    assert_eq!(words(&first).first().map(|(_, _, name, _)| name.as_str()), Some("\u{FFFD}adA\u{FFFD}[31m"));
}
