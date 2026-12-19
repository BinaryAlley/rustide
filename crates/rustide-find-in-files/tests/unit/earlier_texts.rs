//! Unit tests for [`EarlierTexts`].

use crate::earlier_texts::EarlierTexts;

/// Covers FINDFILES-003 and FINDFILES-007: the twenty latest texts are kept, and one that is searched for again moves to the front.
#[test]
fn with_latest_when_called_should_keep_each_text_once_and_the_latest_twenty() {
    // Arrange
    let searched: Vec<String> = (0..25).map(|number| format!("text {number}")).collect();

    // Act
    let texts = searched.iter().fold(EarlierTexts::new(), |earlier, text| earlier.with_latest(text)).with_latest("text 10");

    // Assert
    assert_eq!(EarlierTexts::new().latest(), None);
    assert_eq!(texts.latest(), Some("text 10"));
    assert_eq!(texts.texts().len(), 20);
    assert_eq!(texts.texts().iter().filter(|text| *text == "text 10").count(), 1);
    assert_eq!(texts.texts().last().map(String::as_str), Some("text 5"));
}

/// Covers ADR 0004: people can edit the file, so what makes no sense in it is left out.
#[test]
fn from_when_the_list_holds_texts_that_cannot_be_searched_for_should_leave_them_out() {
    // Act
    let texts = EarlierTexts::from(vec![String::new(), "Cart".to_owned(), "x".repeat(10_001), "Cart".to_owned(), "Item".to_owned()]);

    // Assert
    assert_eq!(texts.texts(), ["Cart", "Item"]);
}
