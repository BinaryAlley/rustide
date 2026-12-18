//! Unit tests for the argument of the commands that take several steps.

use super::parse_step_count;

#[test]
fn parse_step_count_when_given_a_whole_number_of_1_or_more_should_return_it() {
    for (text, expected) in [("1", 1), ("007", 7), ("100000", 100_000), ("99999999999999999999999999", usize::MAX)] {
        // Act
        let count = parse_step_count(text);

        // Assert
        assert_eq!(count, Ok(expected), "case: {text}");
    }
}

#[test]
fn parse_step_count_when_given_anything_else_should_say_what_it_must_be() {
    for text in ["", "0", "000", "-1", "+1", "1.5", "two", " 2", "２"] {
        // Act
        let refusal = parse_step_count(text).err().unwrap_or_default();

        // Assert
        assert!(refusal.starts_with("count ") && refusal.contains(&format!("\"{text}\"")), "case: {text}: {refusal}");
    }
}
