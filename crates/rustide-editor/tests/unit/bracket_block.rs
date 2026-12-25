//! Unit tests for [`BracketBlock`]: what is before and behind a bracket in a long line, and how little is looked at for that (specs/editor/brackets.md).

use proptest::{collection, prelude::*};

use crate::bracket_block::{Balances, Bracket, BracketBlock, BracketKind};

/// Returns the block with a line of `text`, whose characters are all brackets.
fn block(text: &str) -> BracketBlock {
    BracketBlock::of(text.char_indices().filter_map(|(offset, character)| Bracket::of(character, 0, offset)).collect())
}

/// Returns the balances of `brackets`, one after another.
fn balances(brackets: &[Bracket]) -> Balances {
    let mut balances = Balances::default();
    for bracket in brackets {
        balances.push(*bracket);
    }
    balances
}

/// Covers BRACKET-031: the levels at a place need as few brackets of a line of a million characters as of a short one.
#[test]
fn rest_before_when_the_line_is_very_long_should_leave_as_few_brackets_as_in_a_short_one() {
    let most_looked_at = |count: usize| {
        // Arrange
        let long = block(&"([{}])".repeat(count));
        let places = (0..200).map(|step| long.brackets.len() / 200 * step).chain([long.brackets.len()]);

        // Act
        places.map(|index| long.rest_before(index).1.len() + long.rest_from(index).0.len()).max()
    };

    // Assert
    let (short, very_long) = (most_looked_at(100), most_looked_at(170_000));
    assert!(short.is_some() && very_long <= short.max(Some(64)), "{very_long:?} brackets in a long line, {short:?} in a short one");
}

/// Covers BRACKET-010: the partner of the outermost bracket is behind all others, also behind many that do not balance by themselves.
#[test]
fn closing_from_when_the_partner_is_far_away_should_find_it() {
    for inner in ["()".repeat(500), format!("{}{}", "(".repeat(500), ")".repeat(500)), "[".repeat(1_000), String::new()] {
        // Arrange
        let text = format!("({inner})");
        let block = block(&text);

        // Act
        let close = block.closing_from(1, BracketKind::Round, &mut 0);
        let open = block.opening_before(text.len() - 1, BracketKind::Round, &mut 0);

        // Assert
        assert_eq!((close.map(|bracket| bracket.offset), open.map(|bracket| bracket.offset)), (Some(text.len() - 1), Some(0)), "{} inside", inner.len());
    }
}

/// Covers BRACKET-003: without a partner in the block, what is left open is known for the blocks beside it.
#[test]
fn closing_from_when_there_is_no_partner_should_count_what_is_open() {
    // Arrange
    let block = block(&format!("{}{}", "(".repeat(300), ")".repeat(100)));
    let (mut open_behind, mut open_before) = (0, 0);

    // Act
    let close = block.closing_from(1, BracketKind::Round, &mut open_behind);
    let open = block.opening_before(usize::MAX, BracketKind::Square, &mut open_before);

    // Assert
    assert_eq!((close, open_behind, open, open_before), (None, 199, None, 0));
}

proptest! {
    /// Covers BRACKET-020: what is before and behind any bracket balances as when each bracket is looked at.
    #[test]
    fn balances_before_when_the_brackets_are_any_should_be_those_of_each_bracket(text in "[()\\[\\]{}<>]{0,300}", index in 0_usize..400) {
        // Arrange
        let block = block(&text);
        let index = index.min(block.brackets.len());

        // Act
        let (before, behind) = (block.balances_before(index), block.balances_from(index));

        // Assert
        let (first, last) = block.brackets.split_at(index);
        prop_assert_eq!((before, behind, block.balances), (balances(first), balances(last), balances(&block.brackets)));
    }

    /// Covers BRACKET-031: the brackets in a part of a line are those of the whole block that are there.
    #[test]
    fn indexes_in_when_the_part_is_any_should_have_what_is_in_it(offsets in collection::btree_set((0_usize..3, 0_usize..100), 0..80), start in 0_usize..110, length in 0_usize..110) {
        // Arrange
        let brackets: Vec<Bracket> = offsets.iter().filter_map(|(line, offset)| Bracket::of('(', *line, *offset)).collect();
        let block = BracketBlock::of(brackets.clone());

        // Act
        let indexes = block.indexes_in(1, &(start..start + length));

        // Assert
        let expected: Vec<Bracket> = brackets.into_iter().filter(|bracket| bracket.line == 1 && (start..start + length).contains(&bracket.offset)).collect();
        prop_assert_eq!(block.brackets.get(indexes), Some(expected.as_slice()));
    }
}
