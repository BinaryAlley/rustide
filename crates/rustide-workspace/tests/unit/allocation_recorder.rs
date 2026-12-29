//! Unit tests for [`AllocationStatus`].

use std::time::Duration;

use crate::{AllocationStatus, RecordedShare};

/// Returns the status with the recorded stretches `stretches`, in seconds.
fn recorded(stretches: &[(u64, Option<u64>)]) -> AllocationStatus {
    let seconds = Duration::from_secs;
    AllocationStatus { stretches: stretches.iter().map(|(from, to)| (seconds(*from), to.map(seconds))).collect(), ..AllocationStatus::default() }
}

/// Covers MEMPROF-097: a question about a time in which nothing or only something was recorded is told apart from the others.
#[test]
fn share_when_a_stretch_was_recorded_should_say_how_much_of_it() {
    // Arrange
    let status = recorded(&[(10, Some(20)), (20, Some(25)), (40, None)]);
    let cases = [
        ((10, 25), RecordedShare::All),
        ((12, 14), RecordedShare::All),
        ((0, 15), RecordedShare::Part),
        ((20, 50), RecordedShare::Part),
        ((0, 10), RecordedShare::Nothing),
        ((30, 35), RecordedShare::Nothing),
        // It is 60 now, and nothing is missing of what comes.
        ((45, 100), RecordedShare::All),
        ((70, 100), RecordedShare::Nothing),
    ];

    for ((start, end), expected) in cases {
        // Act
        let share = status.share(Duration::from_secs(start), Duration::from_secs(end), Duration::from_secs(60));

        // Assert
        assert_eq!(share, expected, "from {start} to {end}");
    }
}
