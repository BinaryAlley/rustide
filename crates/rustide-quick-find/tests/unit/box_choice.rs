//! Unit tests for reading a choice from the arguments of its command (QUICKFIND-042).

use rustide_text_search::SearchOption;

use super::BoxChoice;
use crate::box_place::BoxPlace;

#[test]
fn from_arguments_when_the_choice_exists_should_return_it_with_its_value() {
    // Arrange
    let cases = [
        ("text", "", BoxChoice::Text(String::new())),
        ("text", "a  b", BoxChoice::Text("a  b".to_owned())),
        ("matchCase", "true", BoxChoice::Option(SearchOption::MatchCase, true)),
        ("useRegularExpressions", "false", BoxChoice::Option(SearchOption::UseRegularExpressions, false)),
        ("place", "current-document", BoxChoice::Place(BoxPlace::CurrentDocument)),
        ("place", "entire-solution", BoxChoice::Place(BoxPlace::EntireSolution)),
        ("place", "selection", BoxChoice::Place(BoxPlace::Selection)),
        ("place", "current-block", BoxChoice::Place(BoxPlace::CurrentBlock)),
        ("width", "312.5", BoxChoice::Width(312.5)),
        ("newText", "", BoxChoice::NewText(String::new())),
        ("preserveCase", "true", BoxChoice::PreserveCase(true)),
        ("isReplaceShown", "false", BoxChoice::ReplaceShown(false)),
    ];

    for (name, value, expected) in cases {
        // Act
        let choice = BoxChoice::from_arguments(name, value);

        // Assert
        assert_eq!(choice, Ok(expected));
    }
}

#[test]
fn from_arguments_when_the_choice_or_its_value_makes_no_sense_should_say_why() {
    // Arrange
    let cases = [
        ("color", "true", "color"),
        ("", "", "no choice"),
        ("matchWholeWord", "yes", "matchWholeWord"),
        ("place", "moon", "moon"),
        ("preserveCase", "yes", "preserveCase"),
        ("isReplaceShown", "", "isReplaceShown"),
        ("width", "wide", "number"),
        ("width", "NaN", "number"),
        ("width", "inf", "number"),
    ];

    for (name, value, expected) in cases {
        // Act
        let refused = BoxChoice::from_arguments(name, value);

        // Assert
        assert!(refused.as_ref().is_err_and(|message| message.contains(expected)), "{name}, {value}: {refused:?}");
    }
}
