//! Unit tests for [`super::NumberWithin`].

use serde_json::json;

use super::*;

/// A number as the settings of the copies have it.
type Minutes = NumberWithin<1, 60>;

#[test]
fn nearest_when_the_number_is_within_or_beyond_the_limits_should_be_it_or_the_limit() {
    // Act
    let numbers = [0, 1, 5, 60, 61, u16::MAX].map(|number| Minutes::nearest(number).get());

    // Assert
    assert_eq!(numbers, [1, 1, 5, 60, 60, 60]);
}

/// Covers RECOVER-060: what is beyond the limits is no value of the setting.
#[test]
fn deserialize_when_the_number_is_beyond_the_limits_should_refuse_it() {
    // Act
    let read = [0, 1, 60, 61].map(|number| serde_json::from_value::<Minutes>(json!(number)).ok().map(NumberWithin::get));

    // Assert
    assert_eq!(read, [None, Some(1), Some(60), None]);
    assert_eq!(serde_json::to_value(Minutes::nearest(7)).ok(), Some(json!(7)));
}
