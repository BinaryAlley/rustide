//! Unit tests for [`super::CopySchedule`]: when copies are due (RECOVER-002, RECOVER-004).

use super::*;

/// The interval of the setting, as it is at first.
const INTERVAL: Duration = Duration::from_mins(5);

/// Returns `count` versions of a text, one after the other.
fn versions(count: usize) -> Vec<TextVersion> {
    (0..).take(count).map(TextVersion::new).collect()
}

/// Returns how many seconds after `start` the next copy of `schedule` is due.
fn due_after(schedule: &CopySchedule, start: Instant) -> Option<u64> {
    schedule.due_at(INTERVAL).map(|due| due.duration_since(start).as_secs())
}

#[test]
fn due_at_when_typing_stops_should_be_three_seconds_after_the_last_change() {
    // Arrange
    let start = Instant::now();
    let mut schedule = CopySchedule::default();
    let before = due_after(&schedule, start);

    // Act
    let dues: Vec<Option<u64>> = versions(3)
        .into_iter()
        .zip([0, 2, 4])
        .map(|(version, second)| {
            schedule.note_unsaved(version, start + Duration::from_secs(second));
            due_after(&schedule, start)
        })
        .collect();

    // Assert
    assert_eq!((before, dues), (None, vec![Some(3), Some(5), Some(7)]));
}

#[test]
fn due_at_when_typing_never_stops_should_be_at_the_interval_after_the_first_change() {
    // Arrange
    let start = Instant::now();
    let mut schedule = CopySchedule::default();

    // Act
    for (version, second) in versions(400).into_iter().zip(0..) {
        schedule.note_unsaved(version, start + Duration::from_secs(second));
    }

    // Assert
    assert_eq!(due_after(&schedule, start), Some(INTERVAL.as_secs()));
}

#[test]
fn due_at_when_a_copy_was_just_written_should_wait_for_half_a_minute() {
    // Arrange
    let start = Instant::now();
    let mut schedule = CopySchedule::default();
    let [first, second] = <[TextVersion; 2]>::try_from(versions(2)).expect("two versions were made");
    schedule.note_unsaved(first, start);
    schedule.begin(start + Duration::from_secs(3));

    // Act
    schedule.note_unsaved(second, start + Duration::from_secs(5));
    let while_writing = due_after(&schedule, start);
    schedule.end();

    // Assert
    assert_eq!((while_writing, due_after(&schedule, start)), (None, Some(33)));
}

#[test]
fn due_at_when_nothing_changed_since_the_copy_should_be_at_the_interval_again() {
    // Arrange
    let start = Instant::now();
    let mut schedule = CopySchedule::default();
    let version = TextVersion::new(7);
    schedule.note_unsaved(version, start);
    schedule.begin(start + Duration::from_secs(3));
    schedule.end();

    // Act
    schedule.note_unsaved(version, start + Duration::from_secs(60));

    // Assert
    assert_eq!(due_after(&schedule, start), Some(3 + INTERVAL.as_secs()));
}

/// The 30 seconds are those between two copies of the document, so saving in between does not shorten them.
#[test]
fn due_at_when_the_document_was_saved_and_changed_again_should_still_keep_the_distance() {
    // Arrange
    let start = Instant::now();
    let mut schedule = CopySchedule::default();
    let [first, second] = <[TextVersion; 2]>::try_from(versions(2)).expect("two versions were made");
    schedule.note_unsaved(first, start);
    schedule.begin(start);
    schedule.end();

    // Act
    let had_changes = [schedule.note_saved(), schedule.note_saved()];
    let when_saved = due_after(&schedule, start);
    schedule.note_unsaved(second, start + Duration::from_secs(10));

    // Assert
    assert_eq!((had_changes, when_saved), ([true, false], None));
    assert_eq!((schedule.is_unsaved(), due_after(&schedule, start)), (true, Some(30)));
}
