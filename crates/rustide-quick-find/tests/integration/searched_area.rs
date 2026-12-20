//! Integration tests for how the area looks that a search is limited to (QUICKFIND-034, QUICKFIND-038, THEMEDARK-328). It is the same for a selection and for a
//! block, so most of the tests select lines. The widths of letters are only compared with each other.

use gpui::{Bounds, Quad, ScaledPixels};
use rustide_theme::{Theme, ThemeColor};
use rustide_user_interface::to_color;

use crate::{
    marks::Marks,
    painted_border::has_border_around,
    quick_find_shell::{CLOSE, FIND_NEXT, QUICK_FIND, QuickFindShell},
};

/// The fill of the area (THEMEDARK-328): 80% of 255 is 204.
const FILL: ThemeColor = ThemeColor::rgba(0x0F, 0x20, 0x2D, 0xCC);

/// The border of the area (THEMEDARK-328).
const BORDER: ThemeColor = ThemeColor::rgb(0x81, 0x85, 0x8D);

/// The text of the document. The second line is empty.
const SHOP: &str = "cart 1 cart 2\n\ncart three\ncart 4 cart 5\n";

/// How far apart two edges may be that count as one: borders and rounding.
const TOLERANCE: f32 = 2.5;

/// Returns a shell whose box searches for `cart` in the text from "cart 2" to "cart 4".
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn opened() -> Result<QuickFindShell, String> {
    let mut shell = QuickFindShell::new()?;
    shell.open("Shop.txt", SHOP)?;
    shell.find("cart");
    shell.run(CLOSE, &[]);
    shell.select(7..32);
    shell.run(QUICK_FIND, &[]);
    shell.focus_document();
    shell.press("ctrl-home");
    Ok(shell)
}

/// Returns everything that the window of `shell` paints.
fn painted(shell: &mut QuickFindShell) -> Vec<Quad> {
    shell.window.as_mut().map_or_default(|window| window.update(|drawn, _| drawn.painted_quads()))
}

/// Returns the rectangles of the area, from top to bottom.
fn area(shell: &mut QuickFindShell) -> Vec<Quad> {
    let fill = to_color(FILL);
    let mut lines: Vec<Quad> = painted(shell).into_iter().filter(|quad| quad.background.as_solid() == Some(fill)).collect();
    lines.sort_by(|left, right| left.bounds.top().as_f32().total_cmp(&right.bounds.top().as_f32()));
    lines
}

/// Returns whether `left` and `right` are the same, but for borders and rounding.
fn is_same(left: f32, right: f32) -> bool {
    (left - right).abs() <= TOLERANCE
}

/// Covers QUICKFIND-038: each line has a rectangle of its own. The first begins where the area does, the others at column 1. Each ends one letter behind its
/// text, so that an empty line has one as wide as a letter, and the last one ends where the area does.
#[test]
fn searched_area_when_drawn_should_have_a_rectangle_for_each_line() {
    // Arrange
    let mut shell = opened().expect("the box opens");

    // Act
    let lines = area(&mut shell);

    // Assert
    assert_eq!(lines.len(), 4, "{lines:?}");
    let [left, width] = [|bounds: &Bounds<ScaledPixels>| bounds.left().as_f32(), |bounds: &Bounds<ScaledPixels>| bounds.size.width.as_f32()]
        .map(|read| lines.iter().map(|line| read(&line.bounds)).collect::<Vec<f32>>());
    let letter = width[1];
    assert!(letter > TOLERANCE, "the empty line has no rectangle: {lines:?}");
    for (number, (first_column, letter_count)) in [(7.0, 7.0), (0.0, 1.0), (0.0, 11.0), (0.0, 6.0)].into_iter().enumerate() {
        assert!(is_same(left[number], left[1] + first_column * letter), "line {number} begins at {}: {left:?}", left[number]);
        assert!((width[number] - letter_count * letter).abs() <= TOLERANCE * 2.0, "line {number} is {} wide: {width:?}", width[number]);
    }
    let tops: Vec<f32> = lines.iter().map(|line| line.bounds.top().as_f32()).collect();
    for (pair, line) in tops.windows(2).zip(&lines) {
        assert!(is_same(pair[1] - pair[0], line.bounds.size.height.as_f32()), "{line:?} is not as high as its line: {tops:?}");
    }
}

/// Covers QUICKFIND-038 and THEMEDARK-328: every rectangle has a thin border on all sides.
#[test]
fn searched_area_when_drawn_should_have_a_border_around_every_line() {
    // Arrange
    let mut shell = opened().expect("the box opens");

    // Act
    let (lines, all) = (area(&mut shell), painted(&mut shell));

    // Assert
    assert!(!lines.is_empty(), "no area is drawn");
    for line in lines {
        assert!(has_border_around(&all, &line.bounds, to_color(BORDER), TOLERANCE), "{line:?} has no border");
    }
}

/// Covers QUICKFIND-038 and THEMEDARK-328: the marks of the matches and the selected match are drawn over the area, and the area under the whole text has no
/// mark of its own in the scroll bar.
#[test]
fn searched_area_when_matches_are_marked_should_be_below_them() {
    // Arrange
    let mut shell = opened().expect("the box opens");
    shell.run(FIND_NEXT, &[]);

    // Act
    let (lines, all) = (area(&mut shell), painted(&mut shell));

    // Assert
    let colors = Theme::dark().colors;
    for (color, count) in [(to_color(colors.find_match), 2), (to_color(colors.find_match_selected), 1)] {
        // What is painted later lies over what was painted before.
        let is_area_behind =
            |quads: &[Quad], mark: &Quad| quads.iter().any(|quad| quad.background.as_solid() == Some(to_color(FILL)) && quad.bounds.intersects(&mark.bounds));
        let marks = all.iter().enumerate().filter(|(_, quad)| quad.background.as_solid() == Some(color));
        let over = marks.filter(|(place, mark)| {
            let (before, after) = all.split_at(*place);
            is_area_behind(before, mark) && !is_area_behind(after, mark)
        });
        assert!(over.count() >= count, "{color:?} over {lines:?} in {all:?}");
    }
    let middle = all.iter().map(|quad| quad.bounds.right().as_f32()).fold(0.0, f32::max) / 2.0;
    assert!(lines.iter().all(|line| line.bounds.right().as_f32() < middle), "{lines:?}");
}

/// Covers QUICKFIND-034 and QUICKFIND-038: the area goes away with its place and with the box, and the marks outside come back with the document.
#[test]
fn searched_area_when_it_is_given_up_should_go_away() {
    for closes in [true, false] {
        // Arrange
        let mut shell = opened().expect("the box opens");
        let before = (area(&mut shell).len(), Marks::of(&mut shell).matches);

        // Act
        if closes {
            shell.run(CLOSE, &[]);
        } else {
            shell.choose("place", "current-document");
        }

        // Assert
        assert_eq!(before, (4, 3), "closed: {closes}");
        assert_eq!((area(&mut shell).len(), Marks::of(&mut shell).matches), (0, if closes { 0 } else { 5 }), "closed: {closes}");
    }
}

/// Covers QUICKFIND-038: a block has the same look, here a paragraph, which ends at an empty line.
#[test]
fn searched_area_when_a_block_is_searched_should_have_a_rectangle_for_each_of_its_lines() {
    // Arrange
    let mut shell = opened().expect("the box opens");
    shell.place_caret(16);
    let before = area(&mut shell).len();

    // Act
    shell.choose("place", "current-block");

    // Assert
    assert_eq!((before, area(&mut shell).len()), (4, 2));
}

/// Covers QUICKFIND-034: a rectangle has an area in each of its lines, as wide as the selected letters. A line that does not reach its columns has none.
#[test]
fn searched_area_when_a_rectangle_is_searched_should_be_as_wide_as_its_letters() {
    // Arrange
    let mut shell = QuickFindShell::new().expect("the shell can be set up");
    shell.open("Shop.txt", SHOP).expect("the file opens");
    shell.find("cart");
    shell.run(CLOSE, &[]);
    shell.focus_document();
    shell.press("ctrl-home shift-alt-down shift-alt-down shift-alt-right shift-alt-right shift-alt-right shift-alt-right");

    // Act
    shell.run(QUICK_FIND, &[]);

    // Assert
    let lines = area(&mut shell);
    let color = to_color(Theme::dark().colors.find_match);
    let marks: Vec<Quad> = painted(&mut shell).into_iter().filter(|quad| quad.background.as_solid() == Some(color)).collect();
    assert_eq!(lines.len(), 2, "the empty line has an area, or one is missing: {lines:?}");
    for line in &lines {
        let is_around = |mark: &Quad| {
            let (area, word) = (line.bounds, mark.bounds);
            is_same(area.left().as_f32(), word.left().as_f32()) && is_same(area.right().as_f32(), word.right().as_f32()) && area.intersects(&word)
        };
        assert!(marks.iter().any(is_around), "{line:?} is not as wide as one of {marks:?}");
    }
}
