//! Unit tests for [`line_changes`] and [`ChangeMarks`].

use std::{
    ops::Range,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

use rustide_text::{ByteOffset, TextSnapshot, TextVersion};

use crate::{ChangeMarkKind, ChangeMarkProvider, ChangeMarks, ChangeMarksReading, LineChange, fixtures::FakeChangeMarkProvider};

/// Returns the bytes of the lines of `text` that `lines` names, counted from 0, as a range.
fn line_range(text: &str, lines: Range<usize>) -> Range<usize> {
    let start: usize = text.split_inclusive('\n').take(lines.start).map(str::len).sum();
    let end: usize = text.split_inclusive('\n').take(lines.end).map(str::len).sum();
    start..end
}

/// One comparison of two texts: what it is called, the left text, the right text, and the changes the test expects, each as a kind and the lines of the right
/// text that it covers.
type LineCase<'text> = (&'text str, &'text str, &'text str, &'text [(&'text str, usize, usize)]);

/// Compares `left` with `right` as they are.
fn changes(left: &str, right: &str) -> Vec<LineChange> {
    crate::line_changes(&TextSnapshot::new(left, TextVersion::default()), &TextSnapshot::new(right, TextVersion::default()))
}

/// Covers GITLINK-031: added, changed and deleted lines keep their kinds, and the ranges of added and changed lines cover whole lines of the right text.
#[test]
fn line_changes_when_lines_are_added_changed_or_deleted_should_return_whole_line_ranges() {
    let cases: [LineCase<'_>; 9] = [
        ("equal", "a\nb", "a\nb", &[]),
        ("changed", "a\nb\nc", "a\nx\nc", &[("changed", 1, 2)]),
        ("added", "a\nc", "a\nb\nc", &[("added", 1, 2)]),
        ("added at the start", "b", "a\nb", &[("added", 0, 1)]),
        ("added at the end", "a", "a\nb", &[("added", 1, 2)]),
        ("deleted in the middle", "a\nb\nc", "a\nc", &[("deleted", 1, 1)]),
        ("deleted at the start", "a\nb", "b", &[("deleted", 0, 0)]),
        ("deleted at the end", "a\nb", "a", &[("deleted", 1, 1)]),
        ("two changed lines", "a\nb\nc\nd", "a\nx\ny\nd", &[("changed", 1, 3)]),
    ];
    for (case, left, right, expected) in cases {
        // Act
        let found = changes(left, right);

        // Assert
        let found: Vec<(&str, usize, usize)> = found
            .iter()
            .map(|change| {
                let kind = match change.kind {
                    ChangeMarkKind::Added => "added",
                    ChangeMarkKind::Changed => "changed",
                    ChangeMarkKind::Deleted => "deleted",
                };
                (kind, change.range.start.get(), change.range.end.get())
            })
            .collect();
        let expected: Vec<(&str, usize, usize)> = expected
            .iter()
            .map(|(kind, lines_start, lines_end)| (*kind, line_range(right, *lines_start..*lines_end).start, line_range(right, *lines_start..*lines_end).end))
            .collect();
        assert_eq!(found, expected, "{case}");
    }
}

/// Covers EDITOR-133: where deleted lines meet changed ones, the changed lines count as changed and no triangle is added.
#[test]
fn line_changes_when_deletions_meet_changes_should_count_the_lines_as_changed() {
    // Arrange: two lines become one, so one line is changed and one deleted.
    let changed_and_deleted = changes("a\nb", "x");

    // Assert
    assert!(changed_and_deleted.iter().all(|change| change.kind == ChangeMarkKind::Changed), "{changed_and_deleted:?}");
    assert_eq!(changed_and_deleted.len(), 1, "{changed_and_deleted:?}");
}

/// Covers EDITOR-133 and the operator's comparison with Visual Studio (2026-12-21): when one line becomes several inside the same changed block, all the
/// lines of the block show as changed, not as changed followed by added.
#[test]
fn line_changes_when_one_line_becomes_several_should_mark_them_all_changed() {
    // Arrange: one line is replaced by three lines before an unchanged line.
    let right = "x\ny\nz\nend\n";

    // Act
    let found = changes("a\nend\n", right);

    // Assert
    let lines = line_range(right, 0..3);
    let expected = LineChange { kind: ChangeMarkKind::Changed, range: ByteOffset::new(lines.start)..ByteOffset::new(lines.end) };
    assert_eq!(found, vec![expected]);
}

/// Covers EDITOR-133 and the operator's comparison with Visual Studio (2026-12-21): the empty line after the last line break is not paired with a blank
/// line inside the other text, which would split one replaced block into changed lines and a following added block.
#[test]
fn line_changes_when_both_texts_end_with_a_line_break_should_keep_the_last_empty_line_at_the_end() {
    // Arrange: the last line of each text is empty after its final line break; the right text also has an empty line inside.
    let left = "a\nb\nc\nd\n";
    let right = "a\nx\ny\n\nz\nw\n";

    // Act
    let found = changes(left, right);

    // Assert
    let lines = line_range(right, 1..6);
    let expected = LineChange { kind: ChangeMarkKind::Changed, range: ByteOffset::new(lines.start)..ByteOffset::new(lines.end) };
    assert_eq!(found, vec![expected]);
}

/// Covers AGENTS.md rule 25: a change carries byte offsets of the text it was computed for, and of no other.
#[test]
fn line_changes_when_the_right_text_is_edited_should_return_ranges_of_that_text() {
    // Arrange
    let right = "one\ntwo\nthree\n";
    let changed = changes("one\nother\nthree\n", right);

    // Act
    let found = changed.first().map(|change| change.range.clone());

    // Assert
    let expected = line_range(right, 1..2);
    assert_eq!(found, Some(ByteOffset::new(expected.start)..ByteOffset::new(expected.end)));
}

/// Covers GITLINK-001 and GITLINK-002: the provider registered last answers, and marking that what it compares files with changed tells every observer.
#[test]
fn register_provider_when_called_should_replace_the_previous_provider_and_tell_observers() {
    // Arrange
    let context = gpui::TestAppContext::single();
    let first = FakeChangeMarkProvider::default();
    let second = FakeChangeMarkProvider::default();
    let changed = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&changed);
    let _subscription = context.update(|app| {
        app.observe_global::<ChangeMarks>(move |_| {
            counted.fetch_add(1, Ordering::Relaxed);
        })
    });
    context.run_until_parked();
    let before = context.read(ChangeMarks::change_count);

    // Act
    context.update(|app| {
        ChangeMarks::register_provider(app, Arc::new(first.clone()));
        ChangeMarks::register_provider(app, Arc::new(second.clone()));
    });
    let provider = context.read(|app| ChangeMarks::provider(app).map(|provider| provider.change_marks(Path::new("A.cs"), &snapshot("a"))));
    context.update(ChangeMarks::mark_changed);
    context.run_until_parked();

    // Assert
    assert_eq!(provider, Some(ChangeMarksReading::NoCommittedVersion));
    assert_eq!(second.calls().len(), 1);
    assert_eq!(first.calls(), Vec::<(PathBuf, TextVersion)>::new());
    assert!(context.read(ChangeMarks::change_count) > before);
    assert!(changed.load(Ordering::Relaxed) >= 1);
}

/// Covers EDITOR-134: no provider is registered until a feature does so, and then none answers.
#[test]
fn provider_when_no_feature_registered_one_should_be_none() {
    // Arrange
    let context = gpui::TestAppContext::single();

    // Act
    let provider = context.read(ChangeMarks::provider);

    // Assert
    assert!(provider.is_none());
}

/// Covers the provider contract: the fake records what it is asked and says what a test tells it to.
#[test]
fn fake_change_mark_provider_when_told_a_reading_should_answer_with_it() {
    // Arrange
    let provider = FakeChangeMarkProvider::default();
    let reading = ChangeMarksReading::Marks { version: TextVersion::new(3), changes: Vec::new() };
    provider.set_reading(reading.clone());

    // Act
    let answer = provider.change_marks(Path::new("A.cs"), &snapshot("text"));

    // Assert
    assert_eq!(answer, reading);
    assert_eq!(provider.calls().len(), 1);
}

/// Returns a snapshot of `text` at version 1.
fn snapshot(text: &str) -> TextSnapshot {
    TextSnapshot::new(text, TextVersion::new(1))
}
