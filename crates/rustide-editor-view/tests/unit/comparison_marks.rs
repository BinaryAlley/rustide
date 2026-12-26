//! Unit tests for [`ComparisonMarks`].

use std::{ops::Range, rc::Rc, sync::atomic::AtomicBool};

use rustide_editor::{ComparedRows, EditorModel, EditorSettings};
use rustide_text::{ComparedSide, LineEnding, TextComparison, WhiteSpaceAtEnds};

use crate::{change_tracking::ScrollBarLayout, comparison_marks::ComparisonMarks};

/// Returns the models of `left` and `right`, whose rows are placed beside each other.
fn models(left: &str, right: &str) -> [EditorModel; 2] {
    let models = [left, right].map(|text| EditorModel::new(text, LineEnding::LineFeed, EditorSettings::default()));
    let [left_text, right_text] = models.each_ref().map(EditorModel::snapshot);
    let comparison = TextComparison::try_new(&left_text, &right_text, WhiteSpaceAtEnds::Counted, &AtomicBool::new(false)).expect("nobody stops the comparison");
    let mut sides = [ComparedSide::Left, ComparedSide::Right].into_iter();
    models.map(|mut model| {
        let side = sides.next().expect("there are two sides");
        model.set_compared_rows(Some(ComparedRows::new(comparison.clone(), side)));
        model
    })
}

/// Returns a bar of 300 pixels for a text of `rows` rows, of which 30 are in view.
const fn layout(rows: usize) -> ScrollBarLayout {
    ScrollBarLayout { rows, visible: 30, track: 300.0, minimum: 3.0 }
}

/// Returns the marks of `model`, which has `rows` rows with those that only the other text has.
fn marks(known: &ComparisonMarks, model: &EditorModel, rows: usize) -> Rc<[Range<f32>]> {
    known.places(model.version(), model.outlining().display_map(), 0.0, layout(rows))
}

/// Covers COMPARE-039: a mark is at the place of its lines, at least 3 px high and higher for more lines, on the side that has lines there.
#[test]
fn places_when_lines_were_added_should_mark_them_at_the_right_only() {
    // Arrange
    let equal = "equal\n".repeat(100);
    let [left, right] = models(&format!("{equal}{equal}"), &format!("{equal}one\n{equal}{}", "more\n".repeat(50)));

    // Act
    let marked = marks(&ComparisonMarks::default(), &right, 252);

    // Assert
    let heights: Vec<f32> = marked.iter().map(|mark| mark.end - mark.start).collect();
    assert!(marks(&ComparisonMarks::default(), &left, 252).is_empty());
    assert!(matches!(heights.as_slice(), [one, many] if (*one - 3.0).abs() < f32::EPSILON && *many > 30.0), "{marked:?}");
    assert!(marked.first().is_some_and(|mark| mark.start > 100.0 && mark.start < 130.0), "row 100 of 252 is at two fifths: {marked:?}");
    assert!(marked.last().is_some_and(|mark| mark.end <= 303.0), "{marked:?}");
}

/// Covers COMPARE-039: marks that would overlap are one, however many differences there are.
#[test]
fn places_when_there_are_many_differences_should_join_those_that_overlap() {
    // Arrange
    let lines = |word: &str| (0..5_000).map(|number| format!("equal {number}\n{word} {number}\n")).collect::<Vec<_>>().concat();
    let [left, right] = models(&lines("old"), &lines("new"));

    // Act
    let marked = [&left, &right].map(|model| marks(&ComparisonMarks::default(), model, 10_001));

    // Assert
    for side in marked {
        assert_eq!(side.len(), 1, "{side:?}");
        assert!(side.iter().all(|mark| mark.start < 10.0 && mark.end > 290.0), "{side:?}");
    }
}

/// Covers COMPARE-039 for a text that lacks the lines of thousands of differences: the one that it has lines of is still marked.
#[test]
fn places_when_most_differences_have_no_lines_here_should_mark_the_one_that_has() {
    // Arrange
    let many = (0..3_000).map(|number| format!("equal {number}\nremoved\n")).collect::<Vec<_>>().concat();
    let few = (0..3_000).map(|number| format!("equal {number}\n")).collect::<Vec<_>>().concat();
    let [_, right] = models(&many, &format!("{few}added\n"));

    // Act
    let marked = marks(&ComparisonMarks::default(), &right, 6_001);

    // Assert
    assert_eq!(marked.len(), 1, "{marked:?}");
    assert!(marked.iter().all(|mark| mark.start > 290.0), "{marked:?}");
}

/// Covers COMPARE-111: nothing is worked out again while the text and the bar are the same, and everything after other differences were found.
#[test]
fn places_when_asked_again_should_return_the_known_ones_until_they_are_cleared() {
    // Arrange
    let [_, right] = models("a\n", "a\nb\n");
    let mut known = ComparisonMarks::default();
    let first = marks(&known, &right, 3);

    // Act
    let again = marks(&known, &right, 3);

    // Assert
    let in_another_bar = marks(&known, &right, 30);
    let back = marks(&known, &right, 3);
    known.clear();
    let cleared = marks(&known, &right, 3);
    assert!(Rc::ptr_eq(&first, &again));
    assert!(!Rc::ptr_eq(&first, &in_another_bar));
    assert!(!Rc::ptr_eq(&back, &cleared) && back == cleared);
}

#[test]
fn places_when_the_text_is_not_compared_should_be_none() {
    // Arrange
    let model = EditorModel::new("a", LineEnding::LineFeed, EditorSettings::default());

    // Act
    let marked = marks(&ComparisonMarks::default(), &model, 1);

    // Assert
    assert!(marked.is_empty());
}
