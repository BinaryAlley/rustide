//! Unit tests for what the lists of the allocations show.

use rustide_heap_snapshot::AllocationEstimate;

use crate::allocation_cells::{estimate_explanation, estimate_text};

/// Covers MEMPROF-008 and MEMPROF-091: a size has a unit, and a sign when it comes from fewer than 10 samples.
#[test]
fn estimate_text_when_there_are_few_samples_should_have_a_sign() {
    // Arrange
    let estimate = |sample_count| AllocationEstimate { bytes: 2_048, sample_count };

    // Act
    let texts = [9, 10].map(|count| estimate_text(estimate(count)));

    // Assert
    assert_eq!(texts, ["~2.0 KB", "2.0 KB"]);
}

/// Covers MEMPROF-008 and MEMPROF-091: the tooltip says the exact number, the samples, and that few of them make it rough.
#[test]
fn estimate_explanation_when_there_are_few_samples_should_say_that_it_is_rough() {
    // Arrange
    let estimate = |sample_count| AllocationEstimate { bytes: 2_048, sample_count };

    // Act
    let texts = [1, 1_000].map(|count| estimate_explanation(estimate(count)));

    // Assert
    let [few, many] = &texts;
    assert!(few.contains("2,048") && few.contains("1 sample,") && few.ends_with("rough"), "{few}");
    assert!(many.contains("1,000 samples") && !many.contains("rough"), "{many}");
}
