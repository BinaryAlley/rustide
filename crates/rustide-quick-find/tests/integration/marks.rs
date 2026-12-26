//! Integration tests for what Quick Find shows on the text: the marks behind the matches and in the scroll bar (QUICKFIND-004, QUICKFIND-014, QUICKFIND-018,
//! QUICKFIND-053). What marks look like and how they move is tested with the text editor; here only how many there are and in which color of the theme.

use gpui::{Bounds, ScaledPixels};
use rustide_theme::{Theme, ThemeColor, ThemeColors};
use rustide_user_interface::to_color;

use crate::quick_find_shell::{CLOSE, FIND_NEXT, QuickFindShell, lines_with};

/// What ends a search, by the commands of the user.
type Ending = fn(&QuickFindShell);

/// How many marks are painted. A color that the theme also uses for something else, such as the selection, counts there too, so tests compare with a text
/// that has no box over it ([`Marks::without_a_box`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Marks {
    /// Behind the text, for all matches but the selected one.
    pub(crate) matches: usize,
    /// Behind the text, for the selected match.
    selected: usize,
    /// In the scroll bar.
    pub(crate) in_scroll_bar: usize,
}

impl Marks {
    /// Counts what is painted in these colors over the document of `shell`, with its text and its selection, where no box was ever open.
    ///
    /// # Errors
    ///
    /// Returns why the document could not be opened.
    fn without_a_box(shell: &QuickFindShell) -> Result<Self, String> {
        let mut other = QuickFindShell::new()?;
        other.open("Plain.txt", &shell.text())?;
        other.select(shell.selection());
        Ok(Self::of(&mut other))
    }

    /// Counts the marks that the window of `shell` shows now. The text of the tests is in its left half, and the scroll bar at its right edge.
    pub(crate) fn of(shell: &mut QuickFindShell) -> Self {
        let Some(window) = &mut shell.window else { return Self { matches: 0, selected: 0, in_scroll_bar: 0 } };
        let quads = window.update(|drawn, _| drawn.painted_quads());
        let middle = quads.iter().map(|quad| quad.bounds.right().as_f32()).fold(0.0, f32::max) / 2.0;
        let bounds_in = |color: fn(&ThemeColors) -> ThemeColor| -> Vec<Bounds<ScaledPixels>> {
            let wanted = to_color(color(&Theme::dark().colors));
            quads.iter().filter(|quad| quad.background.as_solid() == Some(wanted)).map(|quad| quad.bounds).collect()
        };
        let is_in_text = |bounds: &&Bounds<ScaledPixels>| bounds.left().as_f32() < middle;
        Self {
            matches: bounds_in(|colors| colors.find_match).iter().filter(is_in_text).count(),
            selected: bounds_in(|colors| colors.find_match_selected).iter().filter(is_in_text).count(),
            in_scroll_bar: bounds_in(|colors| colors.find_match_scroll_bar).iter().filter(|bounds| !is_in_text(bounds)).count(),
        }
    }
}

/// Covers QUICKFIND-010 and QUICKFIND-014: every match in view is marked while the user types, and those out of view in the scroll bar.
#[test]
fn set_choice_when_the_text_is_found_should_mark_every_match() {
    // Arrange
    let mut shell = QuickFindShell::new().expect("the shell can be set up");
    shell.open("Long.txt", &lines_with(900, "hay", &[(2, "needle needle"), (4, "Needle"), (500, "needle"), (899, "needle")])).expect("the file opens");
    let before = Marks::of(&mut shell);

    // Act
    shell.find("needle");

    // Assert
    let marks = Marks::of(&mut shell);
    assert_eq!((before.matches, before.in_scroll_bar), (0, 0));
    assert_eq!((marks.matches, marks.selected), (3, before.selected), "{marks:?}");
    assert!(marks.in_scroll_bar >= 3, "one near the start, one in the middle and one at the end: {marks:?}");
}

/// Covers QUICKFIND-013 and QUICKFIND-014: the match that is selected looks different from the others.
#[test]
fn find_next_when_a_match_is_selected_should_mark_it_in_its_own_color() {
    // Arrange
    let mut shell = QuickFindShell::new().expect("the shell can be set up");
    shell.open("Shop.txt", "cart\n\ncart\n\ncart\n").expect("the file opens");
    shell.find("cart");

    // Act
    shell.run(FIND_NEXT, &[]);

    // Assert
    let marks = Marks::of(&mut shell);
    let plain = Marks::without_a_box(&shell).expect("the text can be shown without a box");
    assert_eq!(marks.selected, plain.selected + 1, "{marks:?}, without a box {plain:?}");
    assert!((2..=3).contains(&marks.matches), "the two others at least: {marks:?}");
    let colors = Theme::dark().colors;
    assert_ne!(to_color(colors.find_match), to_color(colors.find_match_selected));
}

/// Covers QUICKFIND-004, QUICKFIND-013, QUICKFIND-015 and QUICKFIND-053: nothing stays marked that the box does not look for any more.
#[test]
fn marks_when_the_search_ends_should_go_away() {
    let endings: [(&str, Ending); 5] = [
        ("the box closes", |shell| {
            shell.run(CLOSE, &[]);
        }),
        ("the text is emptied", |shell| shell.choose("text", "")),
        ("the text is found nowhere", |shell| shell.choose("text", "bicycle")),
        ("the option finds nothing", |shell| {
            shell.choose("text", "c.rt");
            shell.choose("useRegularExpressions", "true");
            shell.choose("useRegularExpressions", "false");
        }),
        ("the expression is wrong", |shell| {
            shell.choose("useRegularExpressions", "true");
            shell.choose("text", "(");
        }),
    ];
    for (case, end) in endings {
        // Arrange
        let mut shell = QuickFindShell::new().expect("the shell can be set up");
        shell.open("Shop.txt", "cart\n\ncart\n").expect("the file opens");
        shell.find("cart");
        shell.run(FIND_NEXT, &[]);
        let before = Marks::of(&mut shell);

        // Act
        end(&shell);

        // Assert
        let plain = Marks::without_a_box(&shell).expect("the text can be shown without a box");
        assert_ne!(before, plain, "{case}");
        assert_eq!(Marks::of(&mut shell), plain, "{case}");
    }
}

/// Covers QUICKFIND-018: a match that is typed while the box is open is marked, and one that is taken apart is not any more.
#[test]
fn insert_text_when_the_box_is_open_should_mark_what_is_found_then() {
    for (typed, offset, expected) in [("cart ", 0, 3), ("-", 2, 1)] {
        // Arrange
        let mut shell = QuickFindShell::new().expect("the shell can be set up");
        shell.open("Shop.txt", "cart\n\ncart\n").expect("the file opens");
        shell.find("cart");
        shell.place_caret(offset);

        // Act
        shell.run("editor.insert-text", &[("text", typed)]);

        // Assert
        assert_eq!(Marks::of(&mut shell).matches, expected, "{typed:?}");
    }
}
