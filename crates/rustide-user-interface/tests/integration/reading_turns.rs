//! Integration tests for [`ReadingTurns`]: in which order documents that are opened together are read (SOLSTATE-022).

use std::path::{Path, PathBuf};

use gpui::{Task, TestAppContext};
use rustide_user_interface::{PendingTurn, ReadingTurn, ReadingTurns};

/// Returns the path of the document with `number`.
fn document(number: usize) -> PathBuf {
    PathBuf::from(format!("Document{number}.cs"))
}

/// Opens `count` documents together and returns what each waits for.
fn line_up(context: &TestAppContext, count: usize) -> Vec<Option<Task<ReadingTurn>>> {
    let pending: Vec<PendingTurn> =
        context.update(|app| ReadingTurns::line_up(app, |open_app| (0..count).map(|number| ReadingTurns::take(open_app, &document(number))).collect()));
    pending.into_iter().map(|turn| Some(context.executor().spawn(turn.begin()))).collect()
}

/// Returns the numbers of the documents in `turns` that are being read.
fn being_read(context: &TestAppContext, turns: &[Option<Task<ReadingTurn>>]) -> Vec<usize> {
    context.run_until_parked();
    turns.iter().enumerate().filter(|(_, turn)| turn.as_ref().is_some_and(Task::is_ready)).map(|(number, _)| number).collect()
}

/// Covers SOLSTATE-022: nothing else is read before the first document was, and then only few at a time, in their order.
#[test]
fn line_up_when_many_documents_are_opened_should_read_the_first_alone_and_then_a_few_at_a_time() {
    // Arrange
    let context = TestAppContext::single();
    let mut turns = line_up(&context, 300);
    let at_first = being_read(&context, &turns);

    // Act
    turns[0] = None;
    let after_the_first = being_read(&context, &turns);
    turns[1] = None;
    let after_the_second = being_read(&context, &turns);

    // Assert
    assert_eq!(at_first, [0]);
    assert!(after_the_first.len() > 1 && after_the_first.len() < 10, "a few are read at a time, not {}", after_the_first.len());
    assert_eq!(after_the_first, (1..=after_the_first.len()).collect::<Vec<_>>(), "they are read in their order");
    assert_eq!(after_the_second, (2..=after_the_first.len() + 1).collect::<Vec<_>>(), "one that was read makes room for the next");
}

/// Covers SOLSTATE-022: a document that is closed before its turn holds nobody up, also when it is the last one or being read.
#[test]
fn line_up_when_documents_are_closed_before_their_turn_should_go_on_with_the_others() {
    // Arrange
    let context = TestAppContext::single();
    let mut turns = line_up(&context, 20);
    being_read(&context, &turns);

    // Act
    for closed in (0..10).chain([19]) {
        turns[closed] = None;
    }
    let read = being_read(&context, &turns);

    // Assert
    assert_eq!(read.first(), Some(&10));
    for turn in &mut turns {
        *turn = None;
    }
    let mut later = line_up(&context, 2);
    assert_eq!(being_read(&context, &later), [0], "nothing is counted that is over");
    later[0] = None;
    assert_eq!(being_read(&context, &later), [1]);
}

/// Covers SOLSTATE-022 for a solution that is opened while the documents of the last one are still being read: its first document is read at once, and what
/// ends of the others lets nothing else begin beside it.
#[test]
fn line_up_when_others_are_still_being_read_should_read_the_first_at_once() {
    // Arrange
    let context = TestAppContext::single();
    let mut earlier = line_up(&context, 20);
    being_read(&context, &earlier);
    earlier[0] = None;
    let read_before = being_read(&context, &earlier);

    // Act
    let mut later = line_up(&context, 5);
    let at_first = being_read(&context, &later);
    for number in &read_before {
        earlier[*number] = None;
    }
    let beside_the_first = (being_read(&context, &earlier), being_read(&context, &later));
    later[0] = None;

    // Assert
    assert_eq!(at_first, [0]);
    assert_eq!(beside_the_first, (vec![], vec![0]));
    assert_eq!(being_read(&context, &later), [1, 2, 3, 4], "the later ones go before what is left of the earlier ones");
}

/// A document that is opened by itself waits for nobody, also while others stand in line.
#[test]
fn take_when_a_document_is_opened_by_itself_should_have_its_turn_at_once() {
    // Arrange
    let context = TestAppContext::single();
    let line = line_up(&context, 5);

    // Act
    let alone = context.update(|app| ReadingTurns::take(app, Path::new("Alone.cs")));
    let is_in_line = alone.is_in_line();
    let turn = context.executor().spawn(alone.begin());

    // Assert
    assert!(!is_in_line);
    assert_eq!(being_read(&context, &line), [0], "the line does not change");
    assert!(turn.is_ready());
}
