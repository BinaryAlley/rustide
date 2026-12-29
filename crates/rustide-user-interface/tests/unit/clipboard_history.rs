//! Unit tests for [`ClipboardHistory`] (specs/shell/menu-bar.md, MENUBAR-057 to MENUBAR-059).

use gpui::{ClipboardItem, TestAppContext};

use super::{ClipboardHistory, LONGEST_TEXT, MOST_BYTES, MOST_TEXTS, copy_to_clipboard};

/// Returns an application that records what is copied.
fn recording() -> TestAppContext {
    let context = TestAppContext::single();
    context.update(ClipboardHistory::start);
    context
}

/// Copies `text`.
fn copy(context: &TestAppContext, text: &str) {
    context.read(|app| copy_to_clipboard(ClipboardItem::new_string(text.to_owned()), app));
}

/// Returns the recorded texts, the newest first.
fn recorded(context: &TestAppContext) -> Vec<String> {
    context.read(ClipboardHistory::texts).iter().map(|entry| entry.text.to_string()).collect()
}

/// Covers MENUBAR-057: what is copied is on the clipboard and in the history, the newest first.
#[test]
fn copy_to_clipboard_when_texts_are_copied_should_record_the_newest_first() {
    // Arrange
    let context = recording();

    // Act
    copy(&context, "first");
    copy(&context, "second");

    // Assert
    assert_eq!(recorded(&context), ["second", "first"]);
    assert_eq!(context.read_from_clipboard().and_then(|item| item.text()).as_deref(), Some("second"));
}

/// Covers MENUBAR-057: a text copied again is there twice, with numbers of their own and with what the clipboard says about each.
#[test]
fn copy_to_clipboard_when_the_text_is_recorded_already_should_record_it_again() {
    // Arrange
    let context = recording();
    copy(&context, "first");
    copy(&context, "second");
    let number = context.read(ClipboardHistory::texts).last().map(|entry| entry.number);

    // Act
    context.read(|app| copy_to_clipboard(ClipboardItem::new_string_with_metadata("first".to_owned(), "mark".to_owned()), app));

    // Assert
    assert_eq!(recorded(&context), ["first", "second", "first"]);
    let texts = context.read(ClipboardHistory::texts);
    let newest = texts.first().expect("three texts are recorded");
    assert_ne!(Some(newest.number), number);
    assert_eq!((newest.metadata.as_deref(), texts.last().and_then(|oldest| oldest.metadata.as_deref())), (Some("mark"), None));
}

/// Covers MENUBAR-062: a text that was chosen is on the clipboard with what the clipboard said about it, and first in the history. Those that were above it
/// stand at the end in their order, and all keep their numbers. A number that is not there changes nothing.
#[test]
fn choose_when_a_text_is_chosen_should_turn_the_history_round() {
    // Arrange
    let context = recording();
    copy(&context, "one");
    context.read(|app| copy_to_clipboard(ClipboardItem::new_string_with_metadata("two".to_owned(), "mark".to_owned()), app));
    for text in ["three", "four"] {
        copy(&context, text);
    }
    let number = context.read(ClipboardHistory::texts).get(2).map_or(0, |entry| entry.number);

    // Act
    context.read(|app| ClipboardHistory::choose(app, u64::MAX));
    let untouched = (recorded(&context), context.read_from_clipboard().and_then(|item| item.text()));
    context.read(|app| ClipboardHistory::choose(app, number));

    // Assert
    assert_eq!(untouched, (["four", "three", "two", "one"].map(str::to_owned).to_vec(), Some("four".to_owned())));
    assert_eq!(recorded(&context), ["two", "one", "four", "three"]);
    assert_eq!(context.read(ClipboardHistory::texts).first().map(|entry| entry.number), Some(number));
    let item = context.read_from_clipboard().expect("the clipboard has the text");
    assert_eq!((item.text().as_deref(), item.metadata().map(String::as_str)), (Some("two"), Some("mark")));
}

/// Covers MENUBAR-057: an empty text is not recorded.
#[test]
fn copy_to_clipboard_when_the_text_is_empty_should_record_nothing() {
    // Arrange
    let context = recording();

    // Act
    copy(&context, "");

    // Assert
    assert_eq!(recorded(&context), Vec::<String>::new());
}

/// Covers MENUBAR-057: before the history has begun, copying only writes the clipboard.
#[test]
fn copy_to_clipboard_when_nothing_is_recorded_yet_should_only_write_the_clipboard() {
    // Arrange
    let context = TestAppContext::single();

    // Act
    copy(&context, "text");

    // Assert
    assert_eq!(recorded(&context), Vec::<String>::new());
    assert_eq!(context.read_from_clipboard().and_then(|item| item.text()).as_deref(), Some("text"));
}

/// Covers MENUBAR-058: the oldest text goes when there are too many.
#[test]
fn copy_to_clipboard_when_there_are_too_many_texts_should_forget_the_oldest() {
    // Arrange
    let context = recording();

    // Act
    for index in 0..=MOST_TEXTS {
        copy(&context, &format!("text {index}"));
    }

    // Assert
    let texts = recorded(&context);
    assert_eq!((texts.len(), texts.last().map(String::as_str)), (MOST_TEXTS, Some("text 1")));
}

/// Covers MENUBAR-058: a text of the longest length is recorded, and a longer one is only copied.
#[test]
fn copy_to_clipboard_when_the_text_is_too_long_should_only_write_the_clipboard() {
    // Arrange
    let context = recording();
    let (longest, too_long) = ("a".repeat(LONGEST_TEXT), "b".repeat(LONGEST_TEXT + 1));

    // Act
    copy(&context, &longest);
    copy(&context, &too_long);

    // Assert
    let lengths: Vec<usize> = recorded(&context).iter().map(String::len).collect();
    assert_eq!(lengths, [LONGEST_TEXT]);
    assert_eq!(context.read_from_clipboard().and_then(|item| item.text()).map(|text| text.len()), Some(LONGEST_TEXT + 1));
}

/// Covers MENUBAR-058: the oldest texts go when all together are too long.
#[test]
fn copy_to_clipboard_when_all_texts_together_are_too_long_should_forget_the_oldest() {
    // Arrange
    let context = recording();
    let fitting = MOST_BYTES / LONGEST_TEXT;

    // Act
    copy(&context, "oldest");
    for index in 0..fitting {
        copy(&context, &format!("{index}{}", "a".repeat(LONGEST_TEXT - 1)));
    }

    // Assert
    let texts = recorded(&context);
    assert_eq!(texts.len(), fitting);
    assert!(texts.iter().all(|text| text != "oldest"));
}

/// Covers MENUBAR-057: a text is found by its number for as long as it is there.
#[test]
fn text_when_asked_by_number_should_return_that_text_or_nothing() {
    // Arrange
    let context = recording();
    copy(&context, "first");
    copy(&context, "second");
    let number = context.read(ClipboardHistory::texts).last().map_or(0, |entry| entry.number);

    // Act
    let (found, unknown) = context.read(|app| (ClipboardHistory::text(app, number), ClipboardHistory::text(app, u64::MAX)));

    // Assert
    assert_eq!(found.map(|entry| entry.text.to_string()).as_deref(), Some("first"));
    assert_eq!(unknown, None);
}

/// Covers MENUBAR-059: what is written for debugging, as into a log, has no text.
#[test]
fn debug_when_a_text_is_recorded_should_leave_the_text_out() {
    // Arrange
    let context = recording();
    copy(&context, "hunter2");

    // Act
    let written = context.read(|app| format!("{:?} {:?}", app.global::<ClipboardHistory>(), ClipboardHistory::texts(app)));

    // Assert
    assert!(written.contains("CopiedEntry") && !written.contains("hunter2"), "written: {written}");
}
