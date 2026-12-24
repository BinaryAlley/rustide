//! Unit tests for [`WithheldTexts`].

use rustide_commands::{Guarded, ReadingNeeds};

use super::{MAXIMUM_FORM_COUNT, MAXIMUM_SOURCE_BYTES, WithheldTexts};
use crate::{READ_PROGRAM_OUTPUT, READ_THE_CLIPBOARD};

/// A text that was selected in a sensitive output.
const SECRET: &str = "token7413";

/// Returns `text`, guarded.
fn guarded(text: &str) -> Guarded<String> {
    Guarded::new(text.to_owned(), Some(&READ_PROGRAM_OUTPUT))
}

/// Puts [`SECRET`] into a box that then holds each of `texts` in turn, and returns whether each was withheld.
fn withheld_in_turn(withheld: &mut WithheldTexts, texts: &[&str]) -> Vec<bool> {
    withheld.note(&guarded(SECRET));
    let mut before = guarded(SECRET);
    let mut answers = Vec::new();
    for text in texts {
        let needs = withheld.take_change(&before, text);
        answers.push(!needs.is_empty());
        before = Guarded::new((*text).to_owned(), needs);
    }
    answers
}

/// Covers DEBUGRUN-082: a change is compared with the text that came from the output, not with the one just before, and without regard to capitals.
#[test]
fn take_change_when_the_text_is_changed_several_times_should_compare_with_the_source() {
    let cases: [(&[&str], &[bool]); 8] = [
        (&["txyz", "zoken741"], &[true, true]),
        (&["TOKEN", "KEN"], &[true, true]),
        (&["xken74y", "xen"], &[true, false]),
        (&["To", "3"], &[true, false]),
        (&["a3"], &[true]),
        (&["t"], &[false]),
        (&["toke n741 3"], &[true]),
        (&["shop", "to", "tomato"], &[false, false, false]),
    ];
    for (texts, expected) in cases {
        // Act
        let answers = withheld_in_turn(&mut WithheldTexts::default(), texts);

        // Assert
        assert_eq!(answers, expected, "{texts:?}");
    }
}

/// Covers DEBUGRUN-082: after something else was typed, a text is withheld again exactly when one like it was before, whatever its capitals.
#[test]
fn take_change_when_a_withheld_text_comes_back_should_withhold_it_again() {
    let cases: [(&[&str], &[bool]); 4] = [
        (&["shop", SECRET], &[false, true]),
        (&["", "TOKEN7413"], &[false, true]),
        (&["txyz", "shop", "Txyz"], &[true, false, true]),
        (&["shop", SECRET, "token", "tx"], &[false, true, true, true]),
    ];
    for (texts, expected) in cases {
        // Act
        let answers = withheld_in_turn(&mut WithheldTexts::default(), texts);

        // Assert
        assert_eq!(answers, expected, "{texts:?}");
    }
}

/// Covers DEBUGRUN-082 (What comes back): the person deletes the text letter by letter and types a word that begins like it. Only the beginning that was there
/// before is withheld, and a word that has a piece of the text is.
#[test]
fn take_change_when_a_word_begins_like_the_text_should_be_open_once_it_differs() {
    // Arrange
    let deleting = ["token741", "token74", "token7", "token", "toke", "tok", "to", "t", ""];
    let typing = ["t", "to", "tot", "tota", "total"];
    let typing_again = ["t", "to", "tok"];
    let texts: Vec<&str> = deleting.into_iter().chain(typing).chain([""]).chain(typing_again).collect();

    // Act
    let answers = withheld_in_turn(&mut WithheldTexts::default(), &texts);

    // Assert
    let of_deleting = [true, true, true, true, true, true, true, false, false];
    let of_typing = [false, true, false, false, false];
    assert_eq!(answers, [&of_deleting[..], &of_typing, &[false], &[false, true, true]].concat());
}

/// Covers DEBUGRUN-082 (How much is known): of many changed forms the oldest are forgotten, but not the text that they were made of.
#[test]
fn take_change_when_there_are_too_many_forms_should_forget_the_oldest_and_keep_the_source() {
    // Arrange
    let mut withheld = WithheldTexts::default();
    withheld.note(&guarded(SECRET));
    let form = |number: usize| format!("t-{number}");

    // Act
    for number in 0..MAXIMUM_FORM_COUNT * 2 {
        withheld.take_change(&guarded(SECRET), &form(number));
    }

    // Assert
    let other = Guarded::open("shop".to_owned());
    let is_known = |text: &str| !withheld.needs_after_change(&other, text).is_empty();
    assert_eq!(withheld.forms.len(), MAXIMUM_FORM_COUNT);
    assert_eq!([is_known(&form(0)), is_known(&form(MAXIMUM_FORM_COUNT * 2 - 1)), is_known(SECRET)], [false, true, true]);
}

/// Covers DEBUGRUN-082 (How much is known): long texts that came from an output are known only up to a size, and the last one always.
#[test]
fn note_when_the_texts_are_long_should_forget_the_oldest() {
    // Arrange
    let mut withheld = WithheldTexts::default();
    let long = |number: usize| format!("{number}-{}", "x".repeat(MAXIMUM_SOURCE_BYTES / 4));

    // Act
    for number in 0..20 {
        withheld.note(&guarded(&long(number)));
    }

    // Assert
    let other = Guarded::open("shop".to_owned());
    let is_known = |text: &str| !withheld.needs_after_change(&other, text).is_empty();
    assert!(withheld.source_bytes() <= MAXIMUM_SOURCE_BYTES, "{}", withheld.source_bytes());
    assert_eq!([is_known(&long(0)), is_known(&long(19))], [false, true]);
}

/// What everybody may read, and nothing at all, is no withheld text, and the same text twice is one.
#[test]
fn note_when_the_text_is_open_empty_or_known_should_not_grow() {
    // Arrange
    let mut withheld = WithheldTexts::default();

    // Act
    withheld.note(&Guarded::open(SECRET.to_owned()));
    withheld.note(&guarded(""));
    let of_none = withheld.forms.len();
    withheld.note(&guarded(SECRET));
    withheld.note(&guarded(SECRET));

    // Assert
    assert_eq!((of_none, withheld.forms.len()), (0, 1));
}

/// Covers DEBUGRUN-082: a text that comes back needs what the output needs from which it came, not what the box needs now.
#[test]
fn needs_after_change_when_another_output_was_used_since_should_return_the_needs_of_the_first() {
    // Arrange
    let mut withheld = WithheldTexts::default();
    withheld.note(&guarded(SECRET));
    let other = Guarded::new("rope".to_owned(), Some(&READ_THE_CLIPBOARD));
    withheld.note(&other);

    // Act
    let needs = withheld.needs_after_change(&other, SECRET);

    // Assert
    assert_eq!(needs, ReadingNeeds::from(Some(&READ_PROGRAM_OUTPUT)));
}

/// Covers DEBUGRUN-082 (Two outputs): a text that both of two outputs had needs the permissions of both, in either order, also when it comes back later and
/// when it is only like the text of one of them.
#[test]
fn take_change_when_a_text_is_known_from_two_outputs_should_need_both_permissions() {
    let both = ReadingNeeds::from(Some(&READ_PROGRAM_OUTPUT)).and(Some(&READ_THE_CLIPBOARD));
    let of_first = guarded(SECRET);
    let of_second = |text: &str| Guarded::new(text.to_owned(), Some(&READ_THE_CLIPBOARD));
    for (noted, before) in [
        ([of_first.clone(), of_second(SECRET)], Guarded::open("s".to_owned())),
        ([of_second(SECRET), of_first.clone()], Guarded::open("s".to_owned())),
        ([of_first.clone(), of_second("token9")], of_second("token9")),
        ([of_second("token9"), of_first], of_second("token9")),
    ] {
        // Arrange
        let mut withheld = WithheldTexts::default();
        for text in &noted {
            withheld.note(text);
        }

        // Act
        let without_noting = withheld.needs_after_change(&before, SECRET);
        let at_once = withheld.take_change(&before, SECRET);
        let once_back = withheld.take_change(&Guarded::open("s".to_owned()), SECRET);

        // Assert
        assert_eq!([&without_noting, &at_once, &once_back], [&both; 3], "{:?}", noted.map(|text| text.needs().clone()));
    }
}

/// Covers DEBUGRUN-082 (Two outputs): a change is compared with each of the two texts, and needs the permission of the one that it is like.
#[test]
fn take_change_when_a_change_is_like_one_of_two_texts_should_need_its_permission() {
    // Arrange
    let mut withheld = WithheldTexts::default();
    withheld.note(&guarded(SECRET));
    withheld.note(&Guarded::new("token7413".to_owned(), Some(&READ_THE_CLIPBOARD)));
    withheld.note(&Guarded::new("rope".to_owned(), Some(&READ_THE_CLIPBOARD)));
    let of_both = Guarded::new(SECRET.to_owned(), ReadingNeeds::from(Some(&READ_PROGRAM_OUTPUT)).and(Some(&READ_THE_CLIPBOARD)));

    // Act
    let changed = withheld.take_change(&of_both, "oken741");
    let another = withheld.take_change(&of_both, "shop");

    // Assert
    assert_eq!((&changed, another), (of_both.needs(), ReadingNeeds::default()));
}

/// Covers DEBUGRUN-082: no text gets into a log with the value.
#[test]
fn fmt_when_texts_are_known_should_not_show_them() {
    // Arrange
    let mut withheld = WithheldTexts::default();
    withheld_in_turn(&mut withheld, &["txyz"]);

    // Act
    let shown = format!("{withheld:?}");

    // Assert
    assert!(!shown.contains(SECRET) && !shown.contains("txyz"), "{shown}");
}
