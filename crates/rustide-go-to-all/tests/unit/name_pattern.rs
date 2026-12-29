//! Unit tests for [`NamePattern`].

use std::ops::Range;

use super::{MatchQuality, NamePattern};

/// Returns where each of `marks` begins and ends.
fn pairs(marks: &[Range<usize>]) -> Vec<(usize, usize)> {
    marks.iter().map(|mark| (mark.start, mark.end)).collect()
}

/// Returns how `typed` matches a declaration called `name` in `container`, and the parts of the name that are bold.
fn declaration(typed: &str, name: &str, container: &str) -> Option<(MatchQuality, Vec<(usize, usize)>)> {
    NamePattern::new(typed).match_declaration(name, container).map(|found| (found.quality, pairs(&found.marks)))
}

/// Returns how `typed` matches the file called `name` at `place`, and the bold parts.
fn file(typed: &str, name: &str, place: &str) -> Option<(MatchQuality, Vec<(usize, usize)>)> {
    NamePattern::new(typed).match_file(name, place).map(|found| (found.quality, pairs(&found.marks)))
}

/// Covers GOTOALL-009: the examples of its table.
#[test]
fn match_declaration_when_the_name_fits_should_say_how_and_where() {
    let cases = [
        ("basket", "Basket", MatchQuality::Equal, vec![(0, 6)]),
        (" basket ", "Basket", MatchQuality::Equal, vec![(0, 6)]),
        ("crop", "CropRowPlanner", MatchQuality::Begins, vec![(0, 4)]),
        ("CRP", "CropRowPlanner", MatchQuality::Capitals, vec![(0, 1), (4, 5), (7, 8)]),
        ("rp", "CropRowPlanner", MatchQuality::Capitals, vec![(4, 5), (7, 8)]),
        ("crop", "ICrop", MatchQuality::Contains, vec![(1, 5)]),
        ("row plan", "PlanRows", MatchQuality::Words, vec![(0, 7)]),
        ("plan crop", "CropRowPlanner", MatchQuality::Words, vec![(0, 4), (7, 11)]),
        ("baskte", "Basket", MatchQuality::Similar, Vec::new()),
        ("baskat", "Basket", MatchQuality::Similar, Vec::new()),
    ];
    for (typed, name, quality, marks) in cases {
        // Act
        let found = declaration(typed, name, "");

        // Assert
        assert_eq!(found, Some((quality, marks)), "{typed:?} in {name}");
    }
}

/// Covers GOTOALL-009.
#[test]
fn match_declaration_when_the_name_does_not_fit_should_find_nothing() {
    let cases =
        [("", "Basket"), ("  ", "Basket"), ("xyz", "Basket"), ("row fence", "PlanRows"), ("bsakte", "Basket"), ("adx", "Add"), ("prc", "CropRowPlanner")];
    for (typed, name) in cases {
        // Act
        let found = declaration(typed, name, "Shop");

        // Assert
        assert_eq!(found, None, "{typed:?} in {name}");
    }
}

/// Covers GOTOALL-009: what is before the dot is looked for in what contains the member.
#[test]
fn match_declaration_when_the_text_has_a_dot_should_match_the_container_too() {
    let cases = [
        ("Basket.Add", "Basket", Some((MatchQuality::Equal, vec![(0, 3)]))),
        ("bask.ad", "Shop.Basket", Some((MatchQuality::Begins, vec![(0, 2)]))),
        ("shop.basket.add", "Shop.Basket", Some((MatchQuality::Equal, vec![(0, 3)]))),
        ("basket.", "Basket", Some((MatchQuality::Begins, Vec::new()))),
        ("Basket.Add", "Order", None),
        ("Basket.Add", "", None),
        ("Basket.Remove", "Basket", None),
    ];
    for (typed, container, expected) in cases {
        // Act
        let found = declaration(typed, "Add", container);

        // Assert
        assert_eq!(found, expected, "{typed:?} in {container:?}");
    }
}

/// Covers GOTOALL-009 and GOTOALL-010: a file's name counts without its extension, and its path comes last.
#[test]
fn match_file_when_the_name_or_the_path_fits_should_say_which() {
    let cases = [
        ("basket", "Basket.cs", r"Shop\Basket.cs", Some((MatchQuality::Equal, vec![(0, 6)]))),
        ("basket.cs", "Basket.cs", r"Shop\Basket.cs", Some((MatchQuality::Equal, vec![(0, 9)]))),
        ("harvest.core", "Harvest.Core.csproj", r"Harvest.Core\Harvest.Core.csproj", Some((MatchQuality::Equal, vec![(0, 12)]))),
        ("harvest.core", "Crops.cs", r"Harvest.Core\Crops.cs", Some((MatchQuality::Path, vec![(0, 12)]))),
        ("core/crops", "Crops.cs", r"Harvest.Core\Crops.cs", Some((MatchQuality::Path, vec![(8, 18)]))),
        ("corps", "Crops.cs", "Crops.cs", Some((MatchQuality::Similar, Vec::new()))),
        ("fence", "Crops.cs", r"Harvest.Core\Crops.cs", None),
    ];
    for (typed, name, place, expected) in cases {
        // Act
        let found = file(typed, name, place);

        // Assert
        assert_eq!(found, expected, "{typed:?} in {place}");
    }
}

/// A name can hold any letter, also one whose small letter is longer than itself. The bold parts always begin and end between letters.
#[test]
fn match_declaration_when_letters_take_several_bytes_should_mark_whole_letters() {
    for (typed, name) in
        [("\u{e4}pfel", "\u{c4}pfelKorb"), ("korb", "\u{c4}pfelKorb"), ("\u{130}x", "\u{130}xyz"), ("\u{1f600}", "a\u{1f600}b"), ("\u{c4}k", "\u{c4}pfelKorb")]
    {
        // Act
        let found = declaration(typed, name, "").expect("the name matches");

        // Assert
        assert!(
            !found.1.is_empty() && found.1.iter().all(|(start, end)| name.get(*start..*end).is_some_and(|part| !part.is_empty())),
            "{typed} in {name}: {found:?}"
        );
    }
}

/// Covers GOTOALL-010.
#[test]
fn compare_when_qualities_differ_should_put_the_better_match_first() {
    // Act
    let is_better = [MatchQuality::Equal < MatchQuality::Begins, MatchQuality::Begins < MatchQuality::Contains, MatchQuality::Contains < MatchQuality::Similar];

    // Assert
    assert_eq!(is_better, [true; 3]);
}
