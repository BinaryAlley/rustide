//! Unit tests for the Filter History matching (GITHISTORY-022).

use crate::{
    CommitPerson, HistoryCommit,
    history_filter::{EarlierFilters, HistoryFilter, HistoryFilterField},
};

/// Returns a commit with `id`, `message` and author name `author`.
fn commit(id: &str, message: &str, author: &str) -> HistoryCommit {
    HistoryCommit {
        id: id.to_owned(),
        parents: Vec::new(),
        message: message.to_owned(),
        author: CommitPerson { name: author.to_owned(), email: String::new() },
        committer: CommitPerson { name: author.to_owned(), email: String::new() },
        author_date: String::new(),
        committer_date: String::new(),
        is_outgoing: false,
        is_incoming: false,
    }
}

#[test]
fn matches_when_filter_looks_in_all_fields_should_find_message_and_id_start() {
    // Arrange
    let commit = commit("1a2b3c4d5e6f", "Fix the cart total", "Ada Example");
    let cases = [("cart", true), ("Cart", true), ("1a2b", true), ("c4d5", false), ("shipping", false)];

    for (text, expected) in cases {
        // Act
        let matched = HistoryFilter::new(text, HistoryFilterField::All).matches(&commit);

        // Assert
        assert_eq!(matched, expected, "case: {text}");
    }
}

#[test]
fn matches_when_field_is_id_or_author_should_look_only_there() {
    // Arrange
    let commit = commit("1a2b3c4d5e6f", "Fix the cart total", "Ada Example");

    // Act
    let cases = [
        (HistoryFilter { text: "1a2b".to_owned(), field: HistoryFilterField::Id }, true),
        (HistoryFilter { text: "cart".to_owned(), field: HistoryFilterField::Id }, false),
        (HistoryFilter { text: "cart".to_owned(), field: HistoryFilterField::Message }, true),
        (HistoryFilter { text: "1a2b".to_owned(), field: HistoryFilterField::Message }, false),
        (HistoryFilter { text: "ada".to_owned(), field: HistoryFilterField::Author }, true),
    ];

    for (filter, expected) in cases {
        // Assert
        assert_eq!(filter.matches(&commit), expected, "filter: {filter:?}");
    }
    assert_eq!(HistoryFilterField::parse("message"), Some(HistoryFilterField::Message));
    assert_eq!(HistoryFilterField::parse(""), Some(HistoryFilterField::All));
    assert_eq!(HistoryFilterField::parse("mood"), None);
}

#[test]
fn remember_when_a_text_is_searched_again_should_keep_the_latest_first_and_once() {
    // Arrange
    let mut earlier = EarlierFilters::default();
    let empty_at_first = earlier.is_empty();

    // Act
    earlier.remember("cart");
    earlier.remember("total");
    earlier.remember("cart");

    // Assert
    assert!(empty_at_first, "the list is empty at first");
    assert_eq!(earlier.entries(), ["cart".to_owned(), "total".to_owned()]);
}
