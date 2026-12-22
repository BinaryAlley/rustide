//! Unit tests for [`TaskTokens`].

use serde_json::{Value, json};

use crate::task_token::{TaskPriority, TaskToken, TaskTokens, is_word_character};

/// Returns the tokens that the settings file holds as `written`, with name and priority each, or `None` when that is no list of tokens.
fn read(written: &Value) -> Option<Vec<(String, TaskPriority)>> {
    let tokens: TaskTokens = serde_json::from_value(written.clone()).ok()?;
    Some(tokens.tokens().iter().map(|token| (token.name.to_string(), token.priority)).collect())
}

/// Returns the names of the tokens that the settings file holds as `written`.
fn names(written: &Value) -> Vec<String> {
    read(written).unwrap_or_default().into_iter().map(|(name, _)| name).collect()
}

/// Covers TASKLIST-013: the tokens while the user has chosen none.
#[test]
fn default_when_read_should_hold_the_four_tokens_with_one_of_high_priority() {
    // Act
    let tokens: Vec<(&str, TaskPriority)> = TaskTokens::DEFAULT.tokens().iter().map(|token| (&*token.name, token.priority)).collect();

    // Assert
    assert_eq!(
        tokens,
        [("HACK", TaskPriority::Normal), ("TODO", TaskPriority::Normal), ("UNDONE", TaskPriority::Normal), ("UnresolvedMergeConflict", TaskPriority::High)]
    );
}

/// Covers TASKLIST-070: each priority has its word in the settings file, and the list is written as it was read.
#[test]
fn deserialize_when_each_priority_is_written_should_read_it_and_write_it_back() {
    // Arrange
    let written = json!([{ "name": "TODO", "priority": "low" }, { "name": "FIXME", "priority": "normal" }, { "name": "BUG", "priority": "high" }]);

    // Act
    let tokens: Option<TaskTokens> = serde_json::from_value(written.clone()).ok();
    let written_back = tokens.as_ref().and_then(|read| serde_json::to_value(read).ok());

    // Assert
    assert_eq!(
        read(&written),
        Some(vec![("TODO".to_owned(), TaskPriority::Low), ("FIXME".to_owned(), TaskPriority::Normal), ("BUG".to_owned(), TaskPriority::High)])
    );
    assert_eq!(written_back, Some(written));
}

/// Covers TASKLIST-070: TODO is always a token, and comes back with Normal when the list has lost it; its own priority stays.
#[test]
fn deserialize_when_todo_is_missing_should_add_it_with_normal_priority() {
    // Act
    let without = read(&json!([{ "name": "FIXME", "priority": "high" }]));
    let with_other_capitals = read(&json!([{ "name": "todo", "priority": "high" }]));
    let empty = read(&json!([]));

    // Assert
    assert_eq!(without, Some(vec![("FIXME".to_owned(), TaskPriority::High), ("TODO".to_owned(), TaskPriority::Normal)]));
    assert_eq!(with_other_capitals, Some(vec![("todo".to_owned(), TaskPriority::High)]), "it is the same token whatever its capitals");
    assert_eq!(empty, Some(vec![("TODO".to_owned(), TaskPriority::Normal)]));
}

/// Covers TASKLIST-070 and TASKLIST-067: of two names that differ only in capitals the first counts.
#[test]
fn deserialize_when_a_name_comes_twice_should_keep_the_first() {
    // Act
    let tokens = read(&json!([
        { "name": "TODO", "priority": "low" },
        { "name": "Fixme", "priority": "high" },
        { "name": "FIXME", "priority": "low" },
        { "name": "TODO", "priority": "high" },
    ]));

    // Assert
    assert_eq!(tokens, Some(vec![("TODO".to_owned(), TaskPriority::Low), ("Fixme".to_owned(), TaskPriority::High)]));
}

/// Covers TASKLIST-070 and TASKLIST-067: a name is 1 to 64 characters without white space and a word at both ends; the others do not count.
#[test]
fn deserialize_when_names_cannot_be_tokens_should_leave_them_out() {
    // Arrange
    let longest = "é".repeat(64);
    let too_long = "a".repeat(65);
    let name = |text: &str| json!({ "name": text, "priority": "normal" });

    // Act
    let kept = names(&json!([
        name(""),
        name("   "),
        name("TO DO"),
        name("TODO\t"),
        name("-TODO"),
        name("TODO:"),
        name(&too_long),
        name(&longest),
        name("A-B"),
        name("_"),
        name("7"),
        name("TODO"),
    ]));

    // Assert
    assert_eq!(kept, [longest.as_str(), "A-B", "_", "7", "TODO"]);
}

/// Covers TASKLIST-070 and TASKLIST-067: at most 100 tokens count, TODO among them.
#[test]
fn deserialize_when_there_are_a_thousand_tokens_should_keep_a_hundred_with_todo() {
    // Arrange
    let many: Vec<Value> = (0..1_000).map(|number| json!({ "name": format!("T{number}"), "priority": "normal" })).collect();
    let with_todo_late: Vec<Value> = many.iter().cloned().chain([json!({ "name": "TODO", "priority": "high" })]).collect();

    // Act
    let kept = names(&Value::Array(many));
    let kept_late = read(&Value::Array(with_todo_late)).unwrap_or_default();

    // Assert
    assert_eq!(kept.len(), 100);
    assert_eq!(kept.first().map(String::as_str), Some("T0"));
    assert_eq!(kept.get(98).map(String::as_str), Some("T98"));
    assert_eq!(kept.last().map(String::as_str), Some("TODO"), "the last place is TODO's");
    assert_eq!(kept_late.last(), Some(&("TODO".to_owned(), TaskPriority::Normal)), "a TODO behind the hundredth does not count, so it comes back with Normal");
}

/// Covers TASKLIST-070: a value that is no list of tokens is none at all, so that the setting counts as not chosen.
#[test]
fn deserialize_when_the_value_is_no_list_of_tokens_should_fail() {
    // Act
    let read_values = [
        read(&json!("TODO")),
        read(&json!({ "name": "TODO", "priority": "low" })),
        read(&json!([{ "name": "TODO" }])),
        read(&json!([{ "name": "TODO", "priority": "urgent" }])),
        read(&json!([{ "name": 7, "priority": "low" }])),
        read(&json!(null)),
    ];

    // Assert
    assert_eq!(read_values, [None, None, None, None, None, None]);
}

/// Covers TASKLIST-031 and TASKLIST-060: the names, labels and ranks of the priorities.
#[test]
fn priority_when_asked_should_have_its_name_its_label_and_its_rank() {
    // Act
    let all = [TaskPriority::High, TaskPriority::Normal, TaskPriority::Low].map(|priority| (priority.name(), priority.label(), priority.rank()));

    // Assert
    assert_eq!(all, [("high", "High", 0), ("normal", "Normal", 1), ("low", "Low", 2)]);
}

/// Covers TASKLIST-011: letters of any alphabet, digits and the underscore are parts of words.
#[test]
fn is_word_character_when_asked_should_take_letters_digits_and_the_underscore() {
    // Act
    let of_words = ['a', 'Z', 'é', 'ж', '7', '_'].map(is_word_character);
    let others = [' ', ':', '-', '.', '\t', '('].map(is_word_character);

    // Assert
    assert_eq!(of_words, [true; 6]);
    assert_eq!(others, [false; 6]);
}

/// The tokens of a list are written with their names as they are.
#[test]
fn into_vec_when_called_should_return_the_tokens_in_their_order() {
    // Act
    let tokens: Vec<TaskToken> = TaskTokens::DEFAULT.into();

    // Assert
    assert_eq!(tokens.len(), 4);
    assert_eq!(tokens.first().map(|token| &*token.name), Some("HACK"));
}
