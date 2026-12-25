//! Unit tests for [`AnalysisProgress`].

use crate::{AnalysisProgress, HeapSnapshotError};

#[test]
fn begin_when_canceled_before_should_return_canceled() {
    // Arrange
    let progress = AnalysisProgress::default();
    progress.cancel();

    // Act
    let result = progress.begin(3);

    // Assert
    assert!(matches!(result, Err(HeapSnapshotError::Canceled)), "unexpected result: {result:?}");
}

#[test]
fn advance_when_canceled_meanwhile_should_return_canceled_soon() {
    // Arrange
    let progress = AnalysisProgress::default();
    let mut meter = progress.begin(10_000_000).expect("nobody has canceled yet");
    progress.cancel();

    // Act
    let step_count = (0..10_000_000).take_while(|_| meter.advance(1).is_ok()).count();

    // Assert
    assert!(step_count < 100_000, "it went on for {step_count} steps");
}

#[test]
fn advance_when_much_is_done_should_show_a_part_of_the_total() {
    // Arrange
    let progress = AnalysisProgress::default();
    let mut meter = progress.begin(1_000_000).expect("nobody has canceled");

    // Act
    let result = meter.advance(500_000);

    // Assert
    assert_eq!(result, Ok(()));
    assert!(progress.done() > 0 && progress.done() < progress.total(), "{} of {}", progress.done(), progress.total());
}

#[test]
fn finish_when_called_should_show_the_whole_as_done() {
    // Arrange
    let progress = AnalysisProgress::default();
    let mut meter = progress.begin(7).expect("nobody has canceled");
    meter.advance(2).expect("nobody has canceled");

    // Act
    meter.finish();

    // Assert
    assert_eq!((progress.done(), progress.total()), (7, 7));
}

#[test]
fn begin_when_a_step_has_ended_should_start_again_from_nothing() {
    // Arrange
    let progress = AnalysisProgress::default();
    progress.begin(7).expect("nobody has canceled").finish();

    // Act
    let result = progress.begin(9);

    // Assert
    assert!(result.is_ok(), "unexpected result: {result:?}");
    assert_eq!((progress.done(), progress.total()), (0, 9));
}
