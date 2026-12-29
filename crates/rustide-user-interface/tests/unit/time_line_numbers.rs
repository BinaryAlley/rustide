use super::*;

/// Covers DIAGTOOLS-121: the states have whole numbers, and none of a number that makes no sense.
#[test]
fn whole_when_called_should_round_to_the_nearest_number() {
    for (number, expected) in [(0.0, 0), (0.4, 0), (4_999.999_999, 5_000), (263.999_999, 264), (-3.0, 0), (f64::NAN, 0), (f64::INFINITY, 0)] {
        assert_eq!(nearest_whole(number), expected, "{number}");
    }
}

/// Covers DIAGTOOLS-110: a count is the same number.
#[test]
fn from_count_when_called_should_be_the_same_number() {
    assert!((number_of(65_536) - 65_536.0).abs() < f64::EPSILON);
}
