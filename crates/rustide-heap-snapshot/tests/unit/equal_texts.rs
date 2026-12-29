//! Unit tests for [`EqualTexts`].

use std::collections::BTreeMap;

use proptest::{collection::vec, prelude::*};
use rustide_testkit::Override;

use crate::{
    AnalysisProgress, EqualTexts, HeapSnapshotError, ObjectSet,
    fixtures::{ContentsFixture, ContentsOfHeap, ContentsOverrides},
};

/// Returns a heap with `texts` and an object that is no string.
fn heap_with(texts: &[&str]) -> ContentsOfHeap {
    let texts = Override::Fixed(texts.iter().map(|text| (*text).to_owned()).collect());
    ContentsFixture::default().create_with(ContentsOverrides { texts, nodes: Override::Fixed(vec![(1, 0)]) })
}

/// Finds the equal texts among the strings of `set` in `heap`, or in all of it.
fn find(heap: &ContentsOfHeap, set: Option<&ObjectSet<'_>>) -> EqualTexts {
    let objects = heap.objects();
    let every = ObjectSet::every(objects.as_objects().object_count());
    EqualTexts::find(&objects.as_objects(), &heap.contents(), set.unwrap_or(&every), &AnalysisProgress::default()).expect("nobody cancels")
}

/// Returns the members and the wasted bytes of each group.
fn groups_of(found: &EqualTexts) -> Vec<(Vec<u32>, u64)> {
    found.groups().iter().map(|group| (found.members_of(group).to_vec(), group.wasted_bytes)).collect()
}

/// Covers MEMPROF-067: a string takes 22 bytes and two for each character.
#[test]
fn find_when_texts_repeat_should_return_the_group_that_wastes_the_most_first() {
    // Arrange
    let heap = heap_with(&["ab", "once", "a longer text", "ab", "a longer text", "ab"]);

    // Act
    let found = find(&heap, None);

    // Assert
    assert_eq!(groups_of(&found), [(vec![0, 3, 5], 2 * 26), (vec![2, 4], 48)]);
    let figures: Vec<(u32, u64)> = found.groups().iter().map(|group| (group.first.get(), group.object_count)).collect();
    assert_eq!((figures, found.wasted_bytes(), found.members().len()), (vec![(0, 3), (2, 2)], 100, 5));
}

/// Covers MEMPROF-067.
#[test]
fn find_when_given_a_set_should_look_at_no_other_string() {
    // Arrange
    let heap = heap_with(&["same", "same", "same", "other"]);

    // Act
    let found = find(&heap, Some(&ObjectSet::from_range(&[1, 2, 3])));

    // Assert
    assert_eq!(groups_of(&found), [(vec![1, 2], 30)]);
}

/// Covers MEMPROF-067.
#[test]
fn find_when_no_text_repeats_should_return_no_group() {
    // Act
    let found = find(&heap_with(&["", "a", "b"]), None);

    // Assert
    assert_eq!((groups_of(&found), found.wasted_bytes()), (Vec::new(), 0));
}

/// Covers MEMPROF-125.
#[test]
fn find_when_canceled_should_return_canceled() {
    // Arrange
    let heap = heap_with(&["a", "a"]);
    let progress = AnalysisProgress::default();
    progress.cancel();

    // Act
    let result = EqualTexts::find(&heap.objects().as_objects(), &heap.contents(), &ObjectSet::every(3), &progress);

    // Assert
    assert_eq!(result.err(), Some(HeapSnapshotError::Canceled));
}

/// Covers MEMPROF-121: 10 million strings need less than 1 GB beside the snapshot.
#[test]
fn required_memory_when_there_are_ten_million_strings_should_stay_small() {
    // Act
    let required = EqualTexts::required_memory(10_000_000);

    // Assert
    assert!((1..1_000_000_000).contains(&required), "{required} bytes");
}

proptest! {
    /// Covers MEMPROF-067: the groups are those that comparing every text gives.
    #[test]
    fn find_when_texts_are_random_should_group_them_like_a_map(texts in vec("[ab]{0,3}", 0..60)) {
        // Arrange
        let mut expected: BTreeMap<&str, Vec<u32>> = BTreeMap::new();
        for (text, object) in texts.iter().zip(0..) {
            expected.entry(text).or_default().push(object);
        }
        let mut expected: Vec<Vec<u32>> = expected.into_values().filter(|members| members.len() > 1).collect();
        expected.sort();

        // Act
        let found = find(&heap_with(&texts.iter().map(String::as_str).collect::<Vec<_>>()), None);

        // Assert
        let groups = groups_of(&found);
        prop_assert!(groups.is_sorted_by(|one, other| one.1 >= other.1));
        let mut members: Vec<Vec<u32>> = groups.into_iter().map(|(members, _)| members).collect();
        members.sort();
        prop_assert_eq!(members, expected);
    }
}
