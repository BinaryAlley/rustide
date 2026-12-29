//! Unit tests for the details of a package.

use super::*;

/// Covers NUGET-026.
#[test]
fn readable_range_when_a_range_is_given_should_write_it_in_the_usual_signs() {
    let cases = [
        ("[6.0.0, )", ">= 6.0.0"),
        ("(6.0.0, )", "> 6.0.0"),
        ("(, 7.0.0]", "<= 7.0.0"),
        ("[6.0.0, 7.0.0)", ">= 6.0.0 && < 7.0.0"),
        ("[6.0.0]", "= 6.0.0"),
        ("(, )", "(, )"),
        ("[", "["),
        ("", ""),
        ("6.*", "6.*"),
    ];
    for (range, expected) in cases {
        // Act
        let actual = readable_range(range);

        // Assert
        assert_eq!(actual, expected, "{range}");
    }
}
