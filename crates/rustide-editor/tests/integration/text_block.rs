//! Integration tests for [`TextBlock`] (QUICKFIND-038).

use std::sync::Arc;

use rustide_editor::{BraceStructureProvider, StructureProvider, StructureRegion, TextBlock};
use rustide_text::{ByteOffset, TextSnapshot, TextVersion};

/// A provider that knows one declaration with another inside it.
struct TwoDeclarations;

impl StructureProvider for TwoDeclarations {
    fn regions(&self, _: &TextSnapshot) -> Vec<StructureRegion> {
        Vec::new()
    }

    fn blocks(&self, _: &TextSnapshot) -> Option<Vec<TextBlock>> {
        let block = |start: usize, end: usize, label: &str| TextBlock {
            range: ByteOffset::new(start)..ByteOffset::new(end),
            has_caret_at_end: false,
            label: Arc::from(label),
        };
        Some(vec![block(2, 20, "outer"), block(5, 9, "first"), block(10, 14, "second")])
    }
}

/// Returns the version of `text` that the tests look at.
fn snapshot_of(text: &str) -> TextSnapshot {
    TextSnapshot::new(text, TextVersion::default())
}

/// Returns `blocks` as pairs of numbers.
fn places(blocks: &[TextBlock]) -> Vec<(usize, usize)> {
    blocks.iter().map(|block| (block.range.start.get(), block.range.end.get())).collect()
}

/// Without declarations a text has paragraphs, whoever provides the rest of its structure.
#[test]
fn all_in_when_the_language_has_no_declarations_should_return_the_paragraphs() {
    for (text, expected) in
        [("\none\n  two\n\n\nthree", &[(1, 10), (13, 18)][..]), ("one\r\ntwo\r\n \t \r\nthree\r\n", &[(0, 8), (15, 20)]), ("", &[]), ("\n  \n", &[])]
    {
        let braces: &dyn StructureProvider = &BraceStructureProvider;
        for provider in [None, Some(braces)] {
            // Act
            let blocks = TextBlock::all_in(&snapshot_of(text), provider);

            // Assert
            assert_eq!(places(&blocks), expected, "{text:?}");
            assert!(blocks.iter().all(|block| &*block.label == "Current Paragraph"), "{blocks:?}");
        }
    }
}

/// The innermost declaration counts. Right behind a declaration the caret is outside of it, and at the end of a paragraph it is still in it.
#[test]
fn at_when_blocks_lie_in_each_other_should_return_the_innermost() {
    // Arrange
    let declarations = TextBlock::all_in(&snapshot_of("namespace"), Some(&TwoDeclarations));
    let paragraphs = TextBlock::all_in(&snapshot_of("one\n\ntwo"), None);

    for (blocks, caret, expected) in [
        (&declarations, 1, None),
        (&declarations, 2, Some(2)),
        (&declarations, 5, Some(5)),
        (&declarations, 9, Some(2)),
        (&declarations, 10, Some(10)),
        (&declarations, 19, Some(2)),
        (&declarations, 20, None),
        (&paragraphs, 3, Some(0)),
        (&paragraphs, 4, None),
        (&paragraphs, 8, Some(5)),
    ] {
        // Act
        let found = TextBlock::at(blocks, ByteOffset::new(caret));

        // Assert
        assert_eq!(found.map(|block| block.range.start.get()), expected, "the caret at {caret}");
    }
}
