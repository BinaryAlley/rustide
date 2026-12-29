//! Unit tests for [`LineMerge`]: the blocks in which two versions differ from the text that both started from (MERGEEDITOR-003, MERGEEDITOR-022,
//! MERGEEDITOR-034, MERGEEDITOR-070, MERGEEDITOR-071).

use std::sync::atomic::AtomicBool;

use proptest::prelude::*;

use crate::{LineMerge, MergeBlock, MergeBlockKind, MergeSide, TextSnapshot, TextVersion};

/// Returns a snapshot of `text`.
fn snapshot(text: &str) -> TextSnapshot {
    TextSnapshot::new(text, TextVersion::default())
}

/// Merges two versions of `common` to the end.
fn merge(common: &str, incoming: &str, current: &str) -> LineMerge {
    LineMerge::try_new(Some(&snapshot(common)), &snapshot(incoming), &snapshot(current), &AtomicBool::new(false)).expect("nobody stops the merge")
}

/// Merges two versions that started from nothing.
fn merge_without_common(incoming: &str, current: &str) -> LineMerge {
    LineMerge::try_new(None, &snapshot(incoming), &snapshot(current), &AtomicBool::new(false)).expect("nobody stops the merge")
}

/// Returns the kinds of the blocks of `merge`.
fn kinds(merge: &LineMerge) -> Vec<MergeBlockKind> {
    merge.blocks().iter().map(|block| block.kind).collect()
}

/// Returns the text that has `chosen` of each block between the unchanged lines.
fn joined(merge: &LineMerge, chosen: impl Fn(&MergeBlock) -> String) -> String {
    let blocks = merge.blocks().iter().enumerate();
    let mut text: String = blocks.map(|(index, block)| merge.unchanged_text(index) + &chosen(block)).collect();
    text.push_str(&merge.unchanged_text(merge.blocks().len()));
    text
}

/// Covers MERGEEDITOR-022.
#[test]
fn try_new_when_each_side_changed_other_lines_should_find_a_block_for_each() {
    // Act
    let merge = merge("a\nb\nc\nd\ne\nf\ng\n", "a\nB\nc\nd\ne\nF\ng\n", "a\nb\nc\nD\ne\nF\ng\n");

    // Assert
    assert_eq!(kinds(&merge), [MergeBlockKind::Incoming, MergeBlockKind::Current, MergeBlockKind::Both]);
}

/// Covers MERGEEDITOR-022.
#[test]
fn try_new_when_the_sides_changed_neighboring_lines_should_find_one_conflict() {
    // Act
    let merge = merge("a\nb\nc\nd\n", "a\nB\nc\nd\n", "a\nb\nC\nd\n");

    // Assert
    let texts: Vec<_> = merge.blocks().iter().map(|block| (merge.side_text(block, MergeSide::Incoming), merge.side_text(block, MergeSide::Current))).collect();
    assert_eq!(kinds(&merge), [MergeBlockKind::Conflict]);
    assert_eq!(texts, [("B\nc\n".to_owned(), "b\nC\n".to_owned())]);
}

#[test]
fn try_new_when_one_change_of_a_side_spans_two_of_the_other_should_find_one_conflict() {
    // Act
    let merge = merge("a\nb\nc\nd\ne\nf\n", "a\nw\nx\ny\nz\nf\n", "a\nB\nc\nd\nE\nmore\nf\n");

    // Assert
    let [block] = merge.blocks() else { panic!("there is one block: {:?}", merge.blocks()) };
    assert_eq!(merge.common_text(block), "b\nc\nd\ne\n");
    assert_eq!(merge.side_text(block, MergeSide::Current), "B\nc\nd\nE\nmore\n");
}

/// Covers MERGEEDITOR-022.
#[test]
fn try_new_when_only_line_endings_differ_should_find_no_block() {
    // Act
    let merge = merge("a\nb\n", "a\r\nb\r\n", "a\nb\n");

    // Assert
    assert!(merge.blocks().is_empty(), "{:?}", merge.blocks());
}

/// Covers MERGEEDITOR-070.
#[test]
fn try_new_when_both_sides_made_the_same_change_with_other_line_endings_should_find_no_conflict() {
    // Act
    let merge = merge("a\nb\nc\n", "a\r\nB\r\nc\r\n", "a\nB\nc\n");

    // Assert
    assert_eq!(kinds(&merge), [MergeBlockKind::Both]);
}

/// Covers MERGEEDITOR-034.
#[test]
fn try_new_when_a_side_deleted_the_lines_should_say_so() {
    // Act
    let merge = merge("a\nb\nc\n", "a\nc\n", "a\nB\nc\n");

    // Assert
    let deleted: Vec<_> = merge.blocks().iter().map(|block| (block.kind, block.has_deleted_side)).collect();
    assert_eq!(deleted, [(MergeBlockKind::Conflict, true)]);
}

/// Covers MERGEEDITOR-034, MERGEEDITOR-071.
#[test]
fn try_new_when_a_side_deleted_the_last_lines_should_say_so() {
    // Act
    let merge = merge("a\nb", "a", "a\nB");

    // Assert
    let deleted: Vec<_> = merge.blocks().iter().map(|block| (block.kind, block.has_deleted_side)).collect();
    assert_eq!(deleted, [(MergeBlockKind::Conflict, true)]);
}

/// Covers MERGEEDITOR-034.
#[test]
fn try_new_when_a_side_is_empty_should_say_that_it_deleted_the_lines() {
    // Act
    let merge = merge("a\nb", "", "a\nB");

    // Assert
    assert!(merge.blocks().iter().all(|block| block.has_deleted_side), "{:?}", merge.blocks());
}

/// Covers MERGEEDITOR-003.
#[test]
fn try_new_without_common_text_should_find_a_conflict_for_each_difference() {
    // Act
    let merge = merge_without_common("a\nb\nc\nd\n", "a\nB\nc\nd\nmore\n");

    // Assert
    assert_eq!(kinds(&merge), [MergeBlockKind::Conflict, MergeBlockKind::Conflict]);
    assert_eq!(joined(&merge, |block| merge.common_text(block)), "a\nc\nd\n");
}

/// Covers MERGEEDITOR-003, MERGEEDITOR-071.
#[test]
fn try_new_without_common_text_when_the_last_line_has_no_ending_should_keep_the_equal_lines() {
    // Act
    let merge = merge_without_common("a\nb", "a\nb\nc");

    // Assert
    assert_eq!(joined(&merge, |block| merge.common_text(block)), "a\nb");
}

#[test]
fn try_new_when_it_is_stopped_should_return_nothing() {
    // Arrange
    let (one, other) = (snapshot(&"a\n".repeat(10_000)), snapshot(&"b\n".repeat(10_000)));

    // Act
    let merge = LineMerge::try_new(Some(&one), &other, &other, &AtomicBool::new(true));

    // Assert
    assert!(merge.is_none(), "it was done though it was stopped");
}

/// Covers MERGEEDITOR-070.
#[test]
fn unchanged_text_should_have_the_line_ending_that_one_side_changed() {
    // Arrange
    let cases = [merge("a\n", "a\r\n", "a\n"), merge("a\n", "a\n", "a\r\n"), merge("a\r\n", "a\n", "a\n"), merge("a\r", "a\n", "a\r\n")];

    // Act
    let texts = cases.map(|merge| merge.unchanged_text(0));

    // Assert
    assert_eq!(texts, ["a\r\n", "a\r\n", "a\n", "a\r\n"]);
}

/// Covers MERGEEDITOR-070.
#[test]
fn unchanged_text_without_common_text_should_have_the_current_line_ending() {
    // Arrange
    let merge = merge_without_common("a\nb\n", "a\r\nb\r\n");

    // Act
    let text = merge.unchanged_text(0);

    // Assert
    assert_eq!(text, "a\r\nb\r\n");
}

#[test]
fn unchanged_text_when_there_is_no_such_stretch_should_be_empty() {
    // Arrange
    let merge = merge("a\nb\n", "a\nB\n", "a\nb\n");

    // Act
    let text = merge.unchanged_text(7);

    // Assert
    assert_eq!(text, "");
}

/// Returns texts of few different lines, so that versions have much in common, with and without a line ending at the end.
fn texts() -> impl Strategy<Value = String> {
    (prop::collection::vec(prop::sample::select(vec!["a", "b", "c", ""]), 0..9), any::<bool>())
        .prop_map(|(lines, has_last_ending)| lines.join("\n") + if has_last_ending { "\n" } else { "" })
}

proptest! {
    #[test]
    fn try_new_should_give_back_each_text_when_its_lines_are_taken(common in texts(), incoming in texts(), current in texts()) {
        // Act
        let merge = merge(&common, &incoming, &current);

        // Assert
        prop_assert_eq!(joined(&merge, |block| merge.side_text(block, MergeSide::Incoming)), incoming);
        prop_assert_eq!(joined(&merge, |block| merge.side_text(block, MergeSide::Current)), current);
        prop_assert_eq!(joined(&merge, |block| merge.common_text(block)), common);
    }

    #[test]
    fn try_new_without_common_text_should_give_back_each_text_when_its_lines_are_taken(incoming in texts(), current in texts()) {
        // Act
        let merge = merge_without_common(&incoming, &current);

        // Assert
        prop_assert_eq!(joined(&merge, |block| merge.side_text(block, MergeSide::Incoming)), incoming);
        prop_assert_eq!(joined(&merge, |block| merge.side_text(block, MergeSide::Current)), current);
    }
}
