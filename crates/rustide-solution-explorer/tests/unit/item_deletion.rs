//! Unit tests for what is said when items could not be deleted.

use std::path::PathBuf;

use rustide_user_interface::DeletionError;
use rustide_workspace::FailureReason;

use super::message_of_failures;
use crate::deletion_work::DeletionReport;

/// Covers FILEOP-143 and FILEOP-180: the status bar says how many of several failed and why the first did, and of one item only why.
#[test]
fn message_of_failures_when_items_stayed_should_count_them_and_name_the_first() {
    let in_use = || DeletionError::Failed { reason: FailureReason::InUse };
    let failed = |name: &str, error: DeletionError| (PathBuf::from("shop").join(name), error);
    let two = || vec![failed("Order.cs", in_use()), failed("Line.cs", DeletionError::Changed)];
    let lost = || failed("Shop.csproj", DeletionError::EntriesLost);
    let lost_text = format!("Shop.csproj was written, but {}.", DeletionError::EntriesLost);
    let cases = [
        (1, vec![failed("Order.cs", in_use())], false, format!("Order.cs could not be deleted, because {}.", FailureReason::InUse)),
        (14, two(), false, format!("2 of 14 files could not be deleted: Order.cs, because {}.", FailureReason::InUse)),
        (14, two(), true, format!("2 of 14 items could not be deleted: Order.cs, because {}.", FailureReason::InUse)),
        (1, vec![failed("Order.cs", in_use()), lost()], false, format!("Order.cs could not be deleted, because {}. {lost_text}", FailureReason::InUse)),
        (3, vec![lost()], false, lost_text.clone()),
    ];
    for (item_count, failures, has_folder, expected) in cases {
        // Arrange
        let report = DeletionReport { item_count, failed: failures, ..DeletionReport::default() };

        // Act
        let message = message_of_failures(&report, has_folder);

        // Assert
        assert_eq!(message, expected);
    }
}
