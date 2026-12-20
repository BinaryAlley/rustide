//! Unit tests for [`CommittedTexts`].

use std::{path::PathBuf, sync::Arc};

use rustide_text::{TextSnapshot, TextVersion};
use rustide_user_interface::MAXIMUM_CHANGE_MARK_BYTES;

use crate::{
    RepositoryPath,
    change_marks::{CommittedTextKey, CommittedTextLookup, CommittedTexts, MAXIMUM_COMMITTED_TEXT_BYTES, MAXIMUM_COMMITTED_TEXTS},
};

/// Returns the key of the file `number` in a repository.
fn key(number: usize) -> CommittedTextKey {
    (PathBuf::from("/work/Shop"), "commit".to_owned(), RepositoryPath::from_bytes(format!("File{number}.txt").into_bytes()))
}

/// Returns a snapshot of `text`.
fn snapshot(text: &str) -> Arc<TextSnapshot> {
    Arc::new(TextSnapshot::new(text, TextVersion::new(1)))
}

/// Covers GITLINK-032: beyond the most entries kept, the least recently used text is dropped first.
#[test]
fn insert_when_more_texts_than_the_maximum_are_kept_should_drop_the_least_recently_used() {
    // Arrange
    let mut texts = CommittedTexts::default();
    let first = key(0);
    texts.insert(first.clone(), Some(snapshot("first")));
    for number in 1..MAXIMUM_COMMITTED_TEXTS {
        texts.insert(key(number), Some(snapshot("text")));
    }
    let _is_kept = texts.get(&first);

    // Act
    texts.insert(key(MAXIMUM_COMMITTED_TEXTS), Some(snapshot("new")));

    // Assert
    assert!(texts.entries.len() <= MAXIMUM_COMMITTED_TEXTS, "{} entries are kept", texts.entries.len());
    assert!(matches!(texts.get(&key(1)), CommittedTextLookup::NotKept), "the least recently used text was dropped");
    assert!(matches!(texts.get(&first), CommittedTextLookup::Text(_)), "the text asked for last stays");
    assert!(matches!(texts.get(&key(MAXIMUM_COMMITTED_TEXTS)), CommittedTextLookup::Text(_)), "the new text is kept");
}

/// Covers GITLINK-032: beyond the bytes kept in all, the least recently used texts are dropped.
#[test]
fn insert_when_the_texts_exceed_the_byte_limit_should_drop_the_least_recently_used() {
    // Arrange
    let large = snapshot(&"x".repeat(MAXIMUM_CHANGE_MARK_BYTES));
    let count = MAXIMUM_COMMITTED_TEXT_BYTES / MAXIMUM_CHANGE_MARK_BYTES + 2;
    let mut texts = CommittedTexts::default();
    for number in 0..count {
        texts.insert(key(number), Some(Arc::clone(&large)));
    }

    // Act
    texts.insert(key(count), Some(Arc::clone(&large)));

    // Assert
    assert!(texts.bytes <= MAXIMUM_COMMITTED_TEXT_BYTES, "{} bytes are kept", texts.bytes);
    assert!(texts.entries.len() < count.saturating_add(1), "{} entries are kept", texts.entries.len());
    assert!(matches!(texts.get(&key(0)), CommittedTextLookup::NotKept), "the oldest text was dropped");
    assert!(matches!(texts.get(&key(count)), CommittedTextLookup::Text(_)), "the new text is kept");
}

/// Covers GITLINK-032: a file without a committed version is remembered as such and takes no bytes.
#[test]
fn get_when_a_missing_version_is_kept_should_return_missing() {
    // Arrange
    let mut texts = CommittedTexts::default();
    let missing = key(0);
    texts.insert(missing.clone(), None);

    // Act
    let known = texts.get(&missing);

    // Assert
    assert!(matches!(known, CommittedTextLookup::Missing), "the missing version is remembered: {known:?}");
    assert_eq!(texts.bytes, 0);
}
