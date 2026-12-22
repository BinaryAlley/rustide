//! Unit tests for [`TokenFinder`].

use std::ops::Range;

use rustide_editor::{BraceStructureProvider, StructureProvider, StructureRegion, fixtures::FakeStructureProvider};
use rustide_text::{ByteOffset, TextSnapshot, TextVersion};
use serde_json::{Value, json};

use crate::{
    task_token::{TaskPriority, TaskTokens},
    token_finder::{FoundTask, TokenFinder},
};

/// A language whose comments are where the test says.
#[derive(Debug)]
struct GivenComments(Vec<Range<usize>>);

impl StructureProvider for GivenComments {
    fn regions(&self, _: &TextSnapshot) -> Vec<StructureRegion> {
        Vec::new()
    }

    fn comment_lines(&self, _: &TextSnapshot) -> Option<Vec<Range<ByteOffset>>> {
        Some(self.0.iter().map(|line| ByteOffset::new(line.start)..ByteOffset::new(line.end)).collect())
    }
}

/// Returns the tokens that the settings file holds as `written`.
fn tokens(written: &Value) -> TaskTokens {
    serde_json::from_value(written.clone()).unwrap_or(TaskTokens::DEFAULT)
}

/// Returns the tasks that `finder` finds in `text`, whose comments begin with two slashes.
fn found(finder: &TokenFinder, text: &str) -> Vec<FoundTask> {
    finder.tasks_in(&TextSnapshot::new(text, TextVersion::default()), &FakeStructureProvider)
}

/// Returns the descriptions of the tasks that the default tokens find in `text`.
fn descriptions(text: &str) -> Vec<String> {
    found(&TokenFinder::new(&TaskTokens::DEFAULT, 0), text).iter().map(|task| task.description.to_string()).collect()
}

/// Covers TASKLIST-011 and TASKLIST-012: a comment that begins with a token is a task with the text from the token on, its line, its column and the priority
/// of its token.
#[test]
fn tasks_in_when_comments_begin_with_tokens_should_return_each_with_its_place_and_priority() {
    // Arrange
    let finder = TokenFinder::new(&TaskTokens::DEFAULT, 0);
    let text = "int a; // TODO: weigh the parcel\n\n    //UnresolvedMergeConflict   keep ours  \nint b; // nothing to do\n";

    // Act
    let tasks = found(&finder, text);

    // Assert
    let seen: Vec<_> = tasks.iter().map(|task| (&*task.token, task.priority, &*task.description, task.line, task.column)).collect();
    assert_eq!(
        seen,
        [
            ("TODO", TaskPriority::Normal, "TODO: weigh the parcel", 1, 11),
            ("UnresolvedMergeConflict", TaskPriority::High, "UnresolvedMergeConflict   keep ours", 3, 7),
        ]
    );
}

/// Covers TASKLIST-011: capitals do not matter, and the description keeps them as they are written. The token is named as the settings have it.
#[test]
fn tasks_in_when_the_capitals_differ_should_find_the_token_all_the_same() {
    // Arrange
    let finder = TokenFinder::new(&TaskTokens::DEFAULT, 0);

    // Act
    let tasks = found(&finder, "// todo: ask\n// Hack\n// unresolvedmergeconflict here\n");

    // Assert
    let seen: Vec<_> = tasks.iter().map(|task| (&*task.token, &*task.description)).collect();
    assert_eq!(seen, [("TODO", "todo: ask"), ("HACK", "Hack"), ("UnresolvedMergeConflict", "unresolvedmergeconflict here")]);
}

/// Covers TASKLIST-011: a token ends where a word ends, and it begins the comment.
#[test]
fn tasks_in_when_the_token_is_part_of_a_word_or_not_at_the_start_should_find_no_task() {
    // Act
    let none = descriptions("// TODOS\n// TODO_later\n// TODO1\n// TODOé\n// see the TODO list\n// xTODO\n// :TODO\n");
    let all = descriptions("// TODO\n// TODO:\n// TODO-later\n// TODO(me) fix\n// TODO\tlater\n// TODO.\n");

    // Assert
    assert_eq!(none, Vec::<String>::new());
    assert_eq!(all, ["TODO", "TODO:", "TODO-later", "TODO(me) fix", "TODO\tlater", "TODO."]);
}

/// Covers TASKLIST-011: of two tokens, one of which begins like the other, the one that ends where a word ends counts.
#[test]
fn tasks_in_when_one_token_begins_like_another_should_take_the_one_that_ends_at_the_end_of_a_word() {
    // Arrange
    let written = json!([
        { "name": "TODO", "priority": "normal" },
        { "name": "A", "priority": "low" },
        { "name": "A-B", "priority": "high" },
        { "name": "TODO2", "priority": "high" },
    ]);
    let finder = TokenFinder::new(&tokens(&written), 0);

    // Act
    let tasks = found(&finder, "// A-B c\n// A-BC\n// A b\n// TODO2 x\n// TODO 2\n// AB\n");

    // Assert
    let seen: Vec<_> = tasks.iter().map(|task| (&*task.token, task.priority)).collect();
    assert_eq!(
        seen,
        [("A-B", TaskPriority::High), ("A", TaskPriority::Low), ("A", TaskPriority::Low), ("TODO2", TaskPriority::High), ("TODO", TaskPriority::Normal)]
    );
}

/// Covers TASKLIST-067: characters that mean something in patterns are only themselves in the name of a token.
#[test]
fn tasks_in_when_a_token_has_characters_of_patterns_should_take_them_as_they_are() {
    // Arrange
    let written = json!([{ "name": "A.B", "priority": "normal" }, { "name": "C(D|E)+F", "priority": "normal" }, { "name": "G\\wH", "priority": "normal" }]);
    let finder = TokenFinder::new(&tokens(&written), 0);

    // Act
    let tasks = found(&finder, "// AxB\n// A.B\n// CDF\n// C(D|E)+F now\n// GaH\n// G\\wH\n");

    // Assert
    let seen: Vec<_> = tasks.iter().map(|task| &*task.description).collect();
    assert_eq!(seen, ["A.B", "C(D|E)+F now", "G\\wH"]);
}

/// Covers the edge case "two comments on one line": they are two tasks with the same line and different columns.
#[test]
fn tasks_in_when_two_comments_stand_on_one_line_should_return_two_tasks_of_that_line() {
    // Arrange
    let text = "/* TODO a */ x(); /* HACK b */\n";
    let finder = TokenFinder::new(&TaskTokens::DEFAULT, 0);

    // Act
    let tasks = finder.tasks_in(&TextSnapshot::new(text, TextVersion::default()), &GivenComments(vec![3..9, 21..27]));

    // Assert
    let seen: Vec<_> = tasks.iter().map(|task| (&*task.description, task.line, task.column)).collect();
    assert_eq!(seen, [("TODO a", 1, 4), ("HACK b", 1, 22)]);
}

/// Covers TASKLIST-003: the column counts as the Error List counts it, in the units of UTF-16.
#[test]
fn tasks_in_when_letters_outside_the_basic_plane_stand_before_should_count_the_column_in_utf16_units() {
    // Arrange
    let finder = TokenFinder::new(&TaskTokens::DEFAULT, 0);

    // Act
    let tasks = found(&finder, "\nvar clef = \"é𝄞\"; // TODO tune\r\n");

    // Assert
    let seen: Vec<_> = tasks.iter().map(|task| (task.line, task.column)).collect();
    assert_eq!(seen, [(2, 22)], "the clef takes two units");
}

/// Covers TASKLIST-014: a description is cut after 1,000 characters and ends with three dots then.
#[test]
fn tasks_in_when_a_description_is_longer_than_a_thousand_characters_should_cut_it() {
    // Arrange
    let finder = TokenFinder::new(&TaskTokens::DEFAULT, 0);
    let exactly = format!("TODO {}", "é".repeat(995));
    let longer = format!("TODO {}", "é".repeat(996));

    // Act
    let tasks = found(&finder, &format!("// {exactly}\n// {longer}\n"));

    // Assert
    let seen: Vec<_> = tasks.iter().map(|task| task.description.to_string()).collect();
    assert_eq!(seen, [exactly.clone(), format!("{exactly}...")]);
}

/// Covers TASKLIST-010: a language that says nothing about comments has no tasks.
#[test]
fn tasks_in_when_the_language_knows_no_comments_should_return_none() {
    // Arrange
    let finder = TokenFinder::new(&TaskTokens::DEFAULT, 0);

    // Act
    let tasks = finder.tasks_in(&TextSnapshot::new("// TODO: weigh the parcel\n", TextVersion::default()), &BraceStructureProvider);

    // Assert
    assert_eq!(tasks, Vec::new());
}

/// Covers TASKLIST-067: lines that a language gives outside the text, or not at the borders of characters, show no task that is not there.
#[test]
fn tasks_in_when_the_comments_lie_outside_the_text_should_leave_them_out() {
    // Arrange
    let text = "é TODO a\n";
    let finder = TokenFinder::new(&TaskTokens::DEFAULT, 0);

    let backwards = Range { start: 9, end: 3 };

    // Act
    let tasks = finder.tasks_in(&TextSnapshot::new(text, TextVersion::default()), &GivenComments(vec![1..9, 3..400, 500..600, backwards, 3..9]));

    // Assert
    let seen: Vec<_> = tasks.iter().map(|task| &*task.description).collect();
    assert_eq!(seen, ["TODO a"]);
}

/// Covers TASKLIST-024: only a text in which a token occurs somewhere is worth parsing.
#[test]
fn may_have_tasks_when_no_token_occurs_should_say_no() {
    // Arrange
    let finder = TokenFinder::new(&TaskTokens::DEFAULT, 0);

    // Act
    let answers = ["int a;\n// nothing\n", "", "int todo = 1;", "// Hack", "x = \"UNDONE\";", "tod\no"].map(|text| finder.may_have_tasks(text));

    // Assert
    assert_eq!(answers, [false, false, true, true, true, false]);
}

/// Covers TASKLIST-013 and TASKLIST-067: a hundred tokens of the longest names are looked for like four.
#[test]
fn new_when_there_are_a_hundred_long_tokens_should_find_the_last_of_them() {
    // Arrange
    let name = |number: usize| format!("{}{number:03}", "é".repeat(61));
    let written: Vec<Value> = (0..99).map(|number| json!({ "name": name(number), "priority": "low" })).collect();
    let finder = TokenFinder::new(&tokens(&Value::Array(written)), 7);
    let text = format!("// {} is the last\n// {}x is none\n// todo\n", name(98).to_uppercase(), name(3));

    // Act
    let tasks = found(&finder, &text);

    // Assert
    let seen: Vec<_> = tasks.iter().map(|task| (task.token.to_string(), task.priority)).collect();
    assert_eq!(seen, [(name(98), TaskPriority::Low), ("TODO".to_owned(), TaskPriority::Normal)]);
    assert_eq!(finder.generation(), 7);
    assert_eq!(finder.tokens().tokens().len(), 100);
}

/// Covers TASKLIST-067: a line that is very long is one task, cut, and takes no longer the longer it is behind the token.
#[test]
fn tasks_in_when_a_line_is_very_long_should_return_one_cut_task() {
    // Arrange
    let finder = TokenFinder::new(&TaskTokens::DEFAULT, 0);
    let text = format!("// TODO {}\n", "x ".repeat(2_000_000));

    // Act
    let tasks = found(&finder, &text);

    // Assert
    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks.first().map(|task| task.description.chars().count()), Some(1_003));
}
