//! Unit tests for [`FailedRequests`].

use std::time::{Duration, Instant};

use crate::failed_requests::FailedRequests;

/// Returns the requests of which `count` failed at `failed_at`, in the language service's first run.
fn failed(count: u32, failed_at: Instant) -> FailedRequests {
    let mut requests = FailedRequests::default();
    for _ in 0..count {
        requests.add(failed_at, 1);
    }
    requests
}

#[test]
fn pause_when_nothing_failed_should_be_none_at_all() {
    // Act
    let pause = FailedRequests::default().pause(Instant::now(), 1);

    // Assert
    assert_eq!(pause, Some(Duration::ZERO));
}

#[test]
fn pause_when_some_failed_should_shrink_until_it_is_over() {
    for count in [1, 2] {
        // Arrange
        let failed_at = Instant::now();
        let mut requests = failed(count, failed_at);

        // Act
        let pauses = [0, 400, 5_000].map(|later| requests.pause(failed_at + Duration::from_millis(later), 1));

        // Assert
        let [first, second, last] = pauses.map(|pause| pause.expect("it is asked for again by itself"));
        assert!(first > second && second > last, "after {count} failures: {first:?}, {second:?}, {last:?}");
        assert_eq!(last, Duration::ZERO, "after {count} failures");
    }
}

#[test]
fn pause_when_three_failed_should_not_end_by_itself() {
    // Arrange
    let failed_at = Instant::now();
    let mut requests = failed(3, failed_at);

    // Act
    let pause = requests.pause(failed_at + Duration::from_secs(3_600), 1);

    // Assert
    assert_eq!(pause, None);
}

#[test]
fn pause_when_the_language_service_was_started_anew_should_start_counting_again() {
    // Arrange
    let failed_at = Instant::now();
    let mut requests = failed(3, failed_at);

    // Act
    let pause = requests.pause(failed_at, 2);

    // Assert
    assert_eq!(pause, Some(Duration::ZERO));
    requests.add(failed_at, 2);
    assert!(requests.pause(failed_at, 2).is_some(), "the failures before the new start still count");
}
