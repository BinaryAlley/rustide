//! Unit tests for [`MergeLook`].

use super::{MergeLayout, MergeLook, MergeSplitter};

/// Covers MERGEEDITOR-014, MERGEEDITOR-015 and MERGEEDITOR-020: how a merge editor is at first.
#[test]
fn default_when_a_tab_opens_should_be_the_mixed_layout_with_words_marked() {
    // Act
    let look = MergeLook::default();

    // Assert
    assert_eq!((look.layout, look.shows_conflicts_only, look.marks_words), (MergeLayout::Mixed, false, true));
    assert!((look.share(MergeSplitter::First) - 0.5).abs() < f32::EPSILON, "the upper texts are equally wide");
    assert!(look.share(MergeSplitter::Second) > 0.5, "the result is less high than the texts above it");
}

/// Covers MERGEEDITOR-015: no part gets smaller than a twentieth of the room.
#[test]
fn move_splitter_when_dragged_to_an_edge_should_leave_every_part_its_least_size() {
    for layout in [MergeLayout::Mixed, MergeLayout::Vertical, MergeLayout::Horizontal] {
        for splitter in MergeSplitter::ALL {
            for share in [-1.0, 0.0, 0.4, 0.9, 2.0] {
                // Arrange
                let mut look = MergeLook::default();
                look.arrange(layout);

                // Act
                look.move_splitter(splitter, share);

                // Assert
                let (first, second) = (look.share(MergeSplitter::First), look.share(MergeSplitter::Second));
                let sizes =
                    if layout == MergeLayout::Mixed { vec![first, 1.0 - first, second, 1.0 - second] } else { vec![first, second - first, 1.0 - second] };
                assert!(sizes.iter().all(|size| *size > 0.049), "{layout:?}, {splitter:?} at {share}: {sizes:?}");
            }
        }
    }
}

/// Covers MERGEEDITOR-015: another layout has its first sizes, and the same one keeps those it has.
#[test]
fn arrange_when_the_layout_changes_should_make_the_parts_equally_large() {
    // Arrange
    let mut look = MergeLook::default();
    look.arrange(MergeLayout::Vertical);
    look.move_splitter(MergeSplitter::First, 0.2);

    // Act
    look.arrange(MergeLayout::Vertical);
    let kept = look.share(MergeSplitter::First);
    look.arrange(MergeLayout::Horizontal);

    // Assert
    assert!((kept - 0.2).abs() < f32::EPSILON);
    for splitter in MergeSplitter::ALL {
        assert!((look.share(splitter) - look.first_share(splitter)).abs() < f32::EPSILON, "{splitter:?}");
    }
}

/// Covers MERGEEDITOR-014: which way each splitter is dragged.
#[test]
fn is_upright_when_parts_are_side_by_side_should_be_true() {
    for (layout, expected) in [(MergeLayout::Mixed, [true, false]), (MergeLayout::Vertical, [true, true]), (MergeLayout::Horizontal, [false, false])] {
        // Arrange
        let mut look = MergeLook::default();

        // Act
        look.arrange(layout);

        // Assert
        assert_eq!(MergeSplitter::ALL.map(|splitter| look.is_upright(splitter)), expected, "{layout:?}");
    }
}
