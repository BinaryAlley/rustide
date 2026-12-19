//! Integration tests for [`SnapshotSearch`]: the matches that an open document has, for Quick Find and whoever else needs them all
//! (specs/search/quick-find.md).

use std::{ops::Range, sync::atomic::AtomicBool};

use rustide_text::{ByteOffset, TextSnapshot, TextVersion};
use rustide_text_search::{FoundMatches, MAXIMUM_MATCH_COUNT, SearchOption, SnapshotSearch, TextPattern, TextQuery};

/// Where matches are: the start and the end of each, as byte offsets.
type Places = &'static [(usize, usize)];

/// Returns the search for `searched` in `text` with the options `on`.
///
/// # Errors
///
/// Returns why `searched` cannot be searched for.
fn search_for(searched: &str, on: &[SearchOption], text: &str) -> Result<SnapshotSearch, String> {
    let query = TextQuery {
        text: searched.to_owned(),
        should_match_case: on.contains(&SearchOption::MatchCase),
        should_match_whole_word: on.contains(&SearchOption::MatchWholeWord),
        should_use_expressions: on.contains(&SearchOption::UseRegularExpressions),
    };
    SnapshotSearch::new(&TextPattern::new(&query)?, TextSnapshot::new(text, TextVersion::default()))
}

/// Returns `ranges` as pairs of numbers.
fn pairs(ranges: &[Range<ByteOffset>]) -> Vec<(usize, usize)> {
    ranges.iter().map(|range| (range.start.get(), range.end.get())).collect()
}

/// Returns the range from `start` to `end`.
fn range(start: usize, end: usize) -> Range<ByteOffset> {
    ByteOffset::new(start)..ByteOffset::new(end)
}

/// Covers QUICKFIND-019 and the edge cases of specs/search/quick-find.md: matches do not overlap and are counted from the start of the text, empty ones count,
/// and the ends of lines are where `^` and `$` are.
#[test]
fn matches_when_the_text_has_some_should_give_their_places_in_order() {
    use SearchOption::{MatchCase, MatchWholeWord, UseRegularExpressions};
    let cases: [(&str, &[SearchOption], &str, Places); 13] = [
        ("cart", &[], "cart Cart carts", &[(0, 4), (5, 9), (10, 14)]),
        ("cart", &[MatchCase], "cart Cart carts", &[(0, 4), (10, 14)]),
        ("cart", &[MatchWholeWord], "cart Cart_1 cart2 (cart)", &[(0, 4), (19, 23)]),
        ("aa", &[], "aaaaa", &[(0, 2), (2, 4)]),
        ("missing", &[], "cart", &[]),
        ("cart", &[], "", &[]),
        ("é", &[], "aébÉ", &[(1, 3), (4, 6)]),
        ("^", &[UseRegularExpressions], "a\nb\r\nc", &[(0, 0), (2, 2), (5, 5)]),
        ("$", &[UseRegularExpressions], "a\nb\r\nc", &[(1, 1), (3, 3), (6, 6)]),
        ("x*", &[UseRegularExpressions], "axxb", &[(0, 0), (1, 3), (4, 4)]),
        (r"a\r?\nb", &[UseRegularExpressions], "a\nb a\r\nb", &[(0, 3), (4, 8)]),
        ("a.c", &[], "abc a.c", &[(4, 7)]),
        (r"\w+", &[UseRegularExpressions], "one two", &[(0, 3), (4, 7)]),
    ];
    for (searched, options, text, expected) in cases {
        // Arrange
        let search = search_for(searched, options, text).expect("the query is valid");

        // Act
        let found = search.matches(&AtomicBool::new(false)).expect("nobody stopped it");

        // Assert
        assert_eq!((pairs(&found.ranges), found.has_more), (expected.to_vec(), false), "{searched} with {options:?} in {text:?}");
    }
}

/// Covers QUICKFIND-016: a text that goes over many pieces of the snapshot is searched as one, also where a match lies across them.
#[test]
fn matches_when_the_text_is_long_should_find_each_match_wherever_the_text_is_divided() {
    // Arrange
    let text = "needle and hay, ".repeat(20_000);
    let expected: Vec<(usize, usize)> = text.match_indices("needle").map(|(start, found)| (start, start + found.len())).collect();
    let search = search_for("needle", &[], &text).expect("the query is valid");

    // Act
    let found = search.matches(&AtomicBool::new(false)).expect("nobody stopped it");

    // Assert
    assert!(pairs(&found.ranges) == expected, "{} of {} matches, or at other places", found.ranges.len(), expected.len());
}

/// Covers QUICKFIND-016: a search that was stopped says so, so that nobody takes a part of the matches for all of them.
#[test]
fn searching_when_it_is_stopped_should_give_nothing() {
    // Arrange
    let text = "cart ".repeat(1_000);
    let search = search_for("cart", &[], &text).expect("the query is valid");
    let is_stopped = AtomicBool::new(true);

    // Act
    let all = search.matches(&is_stopped);
    let rest = search.matches_after(&range(0, 4), &is_stopped);
    let near = search.matches_near(range(0, 100), &is_stopped);

    // Assert
    assert_eq!((all, rest, near), (None, None, None));
}

/// Covers the edge case "100,000 matches and more" of specs/search/quick-find.md: as many as can be kept are no sign of more.
#[test]
fn matches_when_there_are_as_many_as_can_be_kept_should_tell_whether_there_are_more() {
    for (extra, has_more) in [(0, false), (1, true)] {
        // Arrange
        let text = "a".repeat(MAXIMUM_MATCH_COUNT + extra);
        let search = search_for("a", &[], &text).expect("the query is valid");

        // Act
        let found = search.matches(&AtomicBool::new(false)).expect("nobody stopped it");

        // Assert
        assert_eq!((found.ranges.len(), found.has_more), (MAXIMUM_MATCH_COUNT, has_more), "{extra} more");
        assert_eq!(found.ranges.last(), Some(&range(MAXIMUM_MATCH_COUNT - 1, MAXIMUM_MATCH_COUNT)), "{extra} more");
    }
}

/// Covers the edge case "100,000 matches and more" of specs/search/quick-find.md: the matches after the last one kept can be reached.
#[test]
fn matches_after_when_there_are_more_than_can_be_kept_should_give_those_left_out() {
    // Arrange
    let text = "a".repeat(MAXIMUM_MATCH_COUNT + 3);
    let search = search_for("a", &[], &text).expect("the query is valid");
    let last_kept = range(MAXIMUM_MATCH_COUNT - 1, MAXIMUM_MATCH_COUNT);

    // Act
    let found = search.matches_after(&last_kept, &AtomicBool::new(false)).expect("nobody stopped it");

    // Assert
    let expected: Vec<Range<ByteOffset>> = (0..3).map(|index| range(MAXIMUM_MATCH_COUNT + index, MAXIMUM_MATCH_COUNT + index + 1)).collect();
    assert_eq!(found, FoundMatches { ranges: expected, has_more: false });
}

/// Covers the edge cases of specs/search/quick-find.md: going on after any match gives exactly the rest of the whole list. What stands before the place counts
/// for words and lines, and an empty match is neither given twice nor left out.
#[test]
fn matches_after_when_going_on_from_any_match_should_give_the_rest_of_all_matches() {
    use SearchOption::{MatchWholeWord, UseRegularExpressions};
    let cases: [(&str, &[SearchOption], &str); 10] = [
        ("aa", &[], "aaaaaaa"),
        ("a", &[MatchWholeWord], "a aa a_a a"),
        ("^", &[UseRegularExpressions], "a\n\nb\r\nc\n"),
        ("$", &[UseRegularExpressions], "a\n\nb\r\nc\n"),
        ("^a", &[UseRegularExpressions], "aaa\naa"),
        ("x*", &[UseRegularExpressions], "axxbxéx"),
        ("a|", &[UseRegularExpressions], "aab"),
        (r"\b", &[UseRegularExpressions], "one two"),
        (r"\ba", &[UseRegularExpressions], "aaa a"),
        (r"\Aa", &[UseRegularExpressions], "aaa"),
    ];
    for (searched, options, text) in cases {
        // Arrange
        let search = search_for(searched, options, text).expect("the query is valid");
        let all = search.matches(&AtomicBool::new(false)).expect("nobody stopped it").ranges;
        assert!(!all.is_empty(), "{searched} is not in {text:?}, so nothing is compared");

        for (index, last) in all.iter().enumerate() {
            // Act
            let rest = search.matches_after(last, &AtomicBool::new(false)).expect("nobody stopped it");

            // Assert
            assert_eq!(pairs(&rest.ranges), pairs(&all[index + 1..]), "{searched} in {text:?} after match {index}");
            assert!(!rest.has_more, "{searched} in {text:?} after match {index}");
        }
    }
}

/// Covers QUICKFIND-016: the part on the screen can be marked before the rest is searched. A match that only reaches into the part is on the screen too.
#[test]
fn matches_near_when_a_part_is_visible_should_give_the_matches_that_touch_it() {
    let cases: [(&str, Range<ByteOffset>, Places); 4] = [
        ("cart cart cart", range(5, 9), &[(5, 9)]),
        ("cart cart cart", range(2, 12), &[(0, 4), (5, 9), (10, 14)]),
        ("cart cart cart", range(0, 14), &[(0, 4), (5, 9), (10, 14)]),
        ("cart hay hay cart", range(6, 10), &[]),
    ];
    for (text, visible, expected) in cases {
        // Arrange
        let search = search_for("cart", &[], text).expect("the query is valid");

        // Act
        let found = search.matches_near(visible.clone(), &AtomicBool::new(false)).expect("nobody stopped it");

        // Assert
        assert_eq!(pairs(&found), expected, "{visible:?} of {text:?}");
    }
}

/// Covers QUICKFIND-016 and QUICKFIND-019: what stands before the visible part counts for words and lines there as well.
#[test]
fn matches_near_when_the_part_begins_inside_a_word_should_not_take_its_rest_for_one() {
    use SearchOption::{MatchWholeWord, UseRegularExpressions};
    let cases = [("art", MatchWholeWord, "cart art", range(1, 8), (5, 8)), ("^a", UseRegularExpressions, "ca\na", range(1, 4), (3, 4))];
    for (searched, option, text, visible, expected) in cases {
        // Arrange
        let search = search_for(searched, &[option], text).expect("the query is valid");

        // Act
        let found = search.matches_near(visible, &AtomicBool::new(false)).expect("nobody stopped it");

        // Assert
        assert_eq!(pairs(&found), [expected], "{searched} in {text:?}");
    }
}
