//! Unit tests for what the page of a session says of the recording.

use std::time::Duration;

use rustide_workspace::AllocationStatus;

use crate::session_page::{NOT_RECORDED, missing_text, recording_text};

/// Covers MEMPROF-090 and MEMPROF-097: before the first recording the line says what it is good for, and then how it goes and what is wrong.
#[test]
fn recording_text_when_the_status_changes_should_tell_all_of_it() {
    // Arrange
    let going_on =
        AllocationStatus { is_recording: true, stretches: vec![(Duration::ZERO, None)], sample_count: 1_234, lost_count: 2_000, ..AllocationStatus::default() };
    let ended = AllocationStatus { is_recording: false, problem: Some("the program has ended".to_owned()), ..going_on.clone() };

    // Act
    let texts = [AllocationStatus::default(), going_on, ended].map(|status| recording_text(&status));

    // Assert
    let [before, during, after] = &texts;
    assert_eq!(before, NOT_RECORDED);
    assert!(during.starts_with("Recording: 1,234 samples.") && during.contains("2,000 events are missing"), "{during}");
    assert!(after.starts_with("Not recording: ") && after.contains("The program has ended"), "{after}");
}

/// Covers MEMPROF-097: nothing is said of missing events when there are none.
#[test]
fn missing_text_when_nothing_is_missing_should_be_none() {
    // Arrange
    let counts = [0, 1];

    // Act
    let texts = counts.map(missing_text);

    // Assert
    assert_eq!(texts.map(|text| text.is_some()), [false, true]);
}
