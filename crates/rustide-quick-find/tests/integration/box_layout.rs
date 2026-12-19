//! Integration tests for the arrangement of the box of Quick Find (QUICKFIND-050). Parts are only compared with each other.

use crate::{
    find_box::{
        BOTTOM_BAR, BOX, CLOSE_BUTTON, FIND_NEXT_BUTTON, FIND_NEXT_MENU_BUTTON, FOCUS_LINE, GRIP, OPTION_BUTTONS, PLACE, PLACE_ARROW, REPLACE_SWITCH, TEXT,
        bounds_of, is_drawn, is_same_place,
    },
    quick_find_shell::{QUICK_FIND, QuickFindShell},
};

/// Returns a shell whose box is open and has the focus.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn opened() -> Result<QuickFindShell, String> {
    let shell = QuickFindShell::new()?;
    shell.open("Shop.txt", "cart one\ncart two\n")?;
    shell.run(QUICK_FIND, &[]);
    Ok(shell)
}

/// Covers QUICKFIND-050: the parts of the first row from left to right, none of them over another.
#[test]
fn box_when_drawn_should_have_the_parts_of_the_first_row_in_their_order() {
    // Arrange
    let mut shell = opened().expect("the box opens");

    // Act
    let parts = [REPLACE_SWITCH, TEXT, FIND_NEXT_BUTTON, FIND_NEXT_MENU_BUTTON, CLOSE_BUTTON].map(|part| (part, bounds_of(&mut shell, part)));

    // Assert
    for pair in parts.windows(2) {
        assert!(pair[0].1.right() <= pair[1].1.left(), "{} is not left of {}: {parts:?}", pair[0].0, pair[1].0);
    }
    let text = parts[1].1;
    for (part, bounds) in parts {
        assert!(text.top() <= bounds.center().y && bounds.center().y <= text.bottom(), "{part} is not in the row of the text: {parts:?}");
    }
}

/// Covers QUICKFIND-050: the second row begins under the search text, and the arrow of the place is under the one of Find Next.
#[test]
fn box_when_drawn_should_have_the_options_and_the_place_below_the_text() {
    // Arrange
    let mut shell = opened().expect("the box opens");
    let [text, menu_button, arrow] = [TEXT, FIND_NEXT_MENU_BUTTON, PLACE_ARROW].map(|part| bounds_of(&mut shell, part));

    // Act
    let [case, word, expressions] = OPTION_BUTTONS.map(|part| bounds_of(&mut shell, part));
    let place = bounds_of(&mut shell, PLACE);

    // Assert
    let row = [case, word, expressions, place];
    assert!(is_same_place(case.left(), text.left()), "{text:?}, {row:?}");
    assert!(row.windows(2).all(|pair| pair[0].right() <= pair[1].left()), "{row:?}");
    assert!(row.iter().all(|bounds| bounds.top() >= text.bottom()), "{text:?}, {row:?}");
    assert!(arrow.left() < menu_button.right() && menu_button.left() < arrow.right(), "{arrow:?} is not under {menu_button:?}");
    assert!(place.left() < arrow.left() && is_same_place(place.right(), arrow.right()), "{place:?}, {arrow:?}");
}

/// Covers QUICKFIND-050 and QUICKFIND-054: the box is over the text and at its right end, beside the scroll bar, and nothing sticks out of it. The grip is in
/// its lower left corner.
#[test]
fn box_when_drawn_should_be_in_the_upper_right_corner_of_the_text_area() {
    // Arrange
    let mut shell = opened().expect("the box opens");

    // Act
    let (whole, below) = (bounds_of(&mut shell, BOX), bounds_of(&mut shell, BOTTOM_BAR));

    // Assert
    assert!(whole.left() > below.center().x && whole.right() < below.right(), "{whole:?} over {below:?}");
    assert!(whole.bottom() < below.top() / 2.0, "{whole:?} over {below:?}");
    let controls = [REPLACE_SWITCH, TEXT, FIND_NEXT_BUTTON, FIND_NEXT_MENU_BUTTON, CLOSE_BUTTON, PLACE, GRIP];
    for part in controls.into_iter().chain(OPTION_BUTTONS) {
        let bounds = bounds_of(&mut shell, part);
        assert!(bounds.left() >= whole.left() && bounds.right() <= whole.right(), "{part}: {bounds:?} in {whole:?}");
        assert!(bounds.top() >= whole.top() && bounds.bottom() <= whole.bottom(), "{part}: {bounds:?} in {whole:?}");
    }
    let grip = bounds_of(&mut shell, GRIP);
    assert!(grip.right() < bounds_of(&mut shell, TEXT).left() && grip.top() > bounds_of(&mut shell, REPLACE_SWITCH).bottom(), "{grip:?} in {whole:?}");
}

/// Covers QUICKFIND-050: the line at the bottom is there only with the focus, and the box does not change its size for it.
#[test]
fn focus_line_when_the_focus_leaves_the_box_should_go_and_leave_the_size() {
    // Arrange
    let mut shell = opened().expect("the box opens");
    let (with_focus, line, place) = (bounds_of(&mut shell, BOX), bounds_of(&mut shell, FOCUS_LINE), bounds_of(&mut shell, PLACE));

    // Act
    shell.focus_document();

    // Assert
    assert!(line.top() >= place.bottom() && line.bottom() <= with_focus.bottom(), "{line:?} in {with_focus:?}");
    assert!(line.size.width >= with_focus.size.width * 0.9, "{line:?} in {with_focus:?}");
    assert!(!is_drawn(&mut shell, FOCUS_LINE));
    assert_eq!(bounds_of(&mut shell, BOX), with_focus);
    shell.run(QUICK_FIND, &[]);
    assert_eq!(bounds_of(&mut shell, FOCUS_LINE), line, "the focus is in the box again");
}
