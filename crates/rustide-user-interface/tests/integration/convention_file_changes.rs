//! Integration tests for [`ConventionFileChanges`].

use std::path::PathBuf;

use gpui::{AppContext as _, Entity, Subscription, TestAppContext};
use rustide_platform::FolderWatchEvent;
use rustide_user_interface::ConventionFileChanges;

/// Counts how often a convention file has changed.
struct Counter {
    /// How often.
    count: usize,
    /// Keeps it counting.
    _subscription: Subscription,
}

/// Creates a counter that counts from now on.
fn counter(context: &mut TestAppContext) -> Entity<Counter> {
    context.new(|counter_context| {
        let subscription = ConventionFileChanges::observe(counter_context, |counter: &mut Counter, _| counter.count += 1);
        Counter { count: 0, _subscription: subscription }
    })
}

/// Covers CONVENTION-060: a watch tells of many files, of which only the convention files matter, unless nobody knows what has changed.
#[test]
fn report_event_when_a_watch_reports_something_should_tell_of_convention_files_only() {
    let changed = |paths: &[&str]| FolderWatchEvent::Changed { paths: paths.iter().map(PathBuf::from).collect() };
    let cases = [
        (changed(&["work/Cart.cs", "work/bin"]), 0),
        (changed(&["work/Cart.cs", "work/src/.editorconfig", "work/.editorconfig"]), 1),
        (FolderWatchEvent::ChangesLost, 1),
    ];
    for (event, expected) in cases {
        // Arrange
        let mut context = TestAppContext::single();
        let counted = counter(&mut context);

        // Act
        context.update(|app| ConventionFileChanges::report_event(app, &event));

        // Assert
        assert_eq!(counted.read_with(&context, |counter, _| counter.count), expected, "{event:?}");
    }
}

/// Covers CONVENTION-060: each report is told, also one right after another.
#[test]
fn report_when_a_convention_file_was_saved_should_tell_each_time() {
    // Arrange
    let mut context = TestAppContext::single();
    let counted = counter(&mut context);

    // Act
    for _ in 0..2 {
        context.update(ConventionFileChanges::report);
    }

    // Assert
    assert_eq!(counted.read_with(&context, |counter, _| counter.count), 2);
}
