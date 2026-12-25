//! Unit tests for [`turns_direction`].

use super::*;

/// Covers INVISCHAR-010, DEBUGRUN-125 and VARIABLES-067: exactly the twelve marks turn the direction, and neither letters that are written from right to left
/// nor other characters without a width do.
#[test]
fn turns_direction_when_asked_about_every_character_should_name_the_marks_alone() {
    // Act
    let turning: Vec<u32> = ('\0'..=char::MAX).filter(|character| turns_direction(*character)).map(u32::from).collect();

    // Assert
    assert_eq!(turning, [0x61C, 0x200E, 0x200F, 0x202A, 0x202B, 0x202C, 0x202D, 0x202E, 0x2066, 0x2067, 0x2068, 0x2069]);
}
