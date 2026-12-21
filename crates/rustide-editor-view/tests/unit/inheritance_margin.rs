//! Unit tests for the parts of the inheritance margin that decide which text is asked about and what of the answers is kept (INHERIT-030, INHERIT-031).

use std::ops::Range;

use rustide_commands::CommandArguments;
use rustide_text::ByteOffset;

use super::{first_uncovered, merge_covered, pointer_origin, positive_number};

/// Returns an offset `bytes` from the start of the text.
fn offset(bytes: usize) -> ByteOffset {
    ByteOffset::new(bytes)
}

/// Returns the range from `start` to `end`.
fn range(start: usize, end: usize) -> Range<ByteOffset> {
    offset(start)..offset(end)
}

#[test]
fn first_uncovered_when_ranges_are_covered_should_return_only_what_is_missing() {
    assert_eq!(first_uncovered(&[], &range(0, 100)), Some(range(0, 100)));
    assert_eq!(first_uncovered(&[range(0, 100)], &range(0, 100)), None);
    assert_eq!(first_uncovered(&[range(0, 50)], &range(0, 100)), Some(range(50, 100)));
    assert_eq!(first_uncovered(&[range(60, 100)], &range(0, 100)), Some(range(0, 60)));
    assert_eq!(first_uncovered(&[range(0, 40), range(70, 100)], &range(0, 100)), Some(range(40, 70)));
    assert_eq!(first_uncovered(&[range(0, 200)], &range(50, 100)), None, "covered past the end");
    assert_eq!(first_uncovered(&[range(0, 50), range(50, 100)], &range(10, 90)), None, "touching ranges cover between them");
    assert_eq!(first_uncovered(&[range(100, 200)], &range(0, 100)), Some(range(0, 100)), "a range that only touches the end covers nothing");
    assert_eq!(first_uncovered(&[range(0, 20), range(30, 40)], &range(0, 50)), Some(range(20, 30)));
}

#[test]
fn merge_covered_should_keep_ranges_ordered_and_merged() {
    let mut covered = vec![range(40, 60), range(0, 20)];
    merge_covered(&mut covered, range(20, 40));
    assert_eq!(covered, [range(0, 60)]);
    merge_covered(&mut covered, range(10, 15));
    assert_eq!(covered, [range(0, 60)]);
    merge_covered(&mut covered, range(70, 90));
    merge_covered(&mut covered, range(90, 100));
    assert_eq!(covered, [range(0, 60), range(70, 100)]);
}

#[test]
fn positive_number_when_the_argument_is_missing_zero_or_not_a_number_should_refuse_it() {
    let arguments = CommandArguments::default().with("line", "3").with("column", "0").with("count", "many");
    assert_eq!(positive_number(&arguments, "line"), Ok(3));
    for name in ["column", "count", "missing"] {
        assert!(positive_number(&arguments, name).is_err(), "{name}");
    }
}

#[test]
fn pointer_origin_when_coordinates_are_given_should_require_both_and_numbers() {
    let both = CommandArguments::default().with("x", "10").with("y", "20.5");
    let origin = pointer_origin(&both).expect("two numbers are a place");
    assert_eq!(origin.map(|point| (f32::from(point.x), f32::from(point.y))), Some((10.0, 20.5)));
    assert!(pointer_origin(&CommandArguments::default()).expect("no place is no error").is_none());
    for arguments in [
        CommandArguments::default().with("x", "10"),
        CommandArguments::default().with("y", "10"),
        CommandArguments::default().with("x", "ten").with("y", "10"),
        CommandArguments::default().with("x", "10").with("y", "inf"),
        CommandArguments::default().with("x", "NaN").with("y", "10"),
    ] {
        let Err(error) = pointer_origin(&arguments) else { panic!("a bad place was accepted: {arguments:?}") };
        assert!(!error.is_empty(), "the error says what is wrong");
    }
}
