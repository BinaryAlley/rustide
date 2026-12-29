//! Unit tests for [`PageUsings`].

use super::*;

/// Returns the using `name` that `origin` names.
fn shown(name: &str, origin: UsingOrigin) -> ShownUsing {
    ShownUsing { using: GlobalUsing { name: name.to_owned(), alias: None, is_static: false }, origin }
}

/// Covers PROJPROP-043 and PROJPROP-030: what is typed is kept until it is what shows anyway.
#[test]
fn note_when_the_text_is_the_shown_one_should_forget_what_was_typed() {
    // Arrange
    let mut usings = PageUsings::default();
    let control = UsingControl::Name(1);

    // Act
    usings.note(control, "River.Rain".to_owned(), "River");
    let typed = (usings.typed(control).map(str::to_owned), usings.typed_places());
    usings.note(control, "River".to_owned(), "River");

    // Assert
    assert_eq!(typed, (Some("River.Rain".to_owned()), vec![1]));
    assert_eq!((usings.typed(control), usings.typed_places()), (None, Vec::new()));
}

/// Covers PROJPROP-043: adding one empties the line for a new one alone, and deleting one forgets only what was typed for own ones.
#[test]
fn forget_new_when_both_kinds_are_typed_should_keep_the_other() {
    // Arrange
    let mut usings = PageUsings { is_new_static: true, ..PageUsings::default() };
    usings.note(UsingControl::NewName, "A".to_owned(), "");
    usings.note(UsingControl::Alias(0), "B".to_owned(), "");

    // Act
    usings.forget_new();
    let left = (usings.is_new_static, usings.typed(UsingControl::NewName).is_some(), usings.typed(UsingControl::Alias(0)).is_some());
    usings.forget_own();

    // Assert
    assert_eq!(left, (false, false, true));
    assert_eq!(usings.typed_places(), Vec::<usize>::new());
}

/// Covers PROJPROP-043 and PROJPROP-050: the state has what the table shows, and who names it.
#[test]
fn state_when_imported_ones_are_hidden_should_have_only_those_of_the_project() {
    // Arrange
    let lines = [
        shown("River", UsingOrigin::Own),
        shown("$(Kind)", UsingOrigin::OwnByHand),
        shown("System", UsingOrigin::Imported(None)),
        shown("Props", UsingOrigin::Imported(Some("From Directory.Build.props".to_owned()))),
    ];
    let mut usings = PageUsings::default();

    // Act
    let all = usings.state(&lines);
    usings.shows_imported = false;
    let own = usings.state(&lines);

    // Assert
    let names = |state: &Value| state.pointer("/usings").and_then(Value::as_array).map_or(0, Vec::len);
    assert_eq!((names(&all), names(&own)), (4, 2));
    assert_eq!(all.pointer("/usings/0/canChange"), Some(&json!(true)));
    assert_eq!(all.pointer("/usings/1/canChange"), Some(&json!(false)));
    assert_eq!(all.pointer("/usings/2/isSetInProject"), Some(&json!(false)));
    assert_eq!(all.pointer("/usings/3/note"), Some(&json!("From Directory.Build.props")));
}
