//! Integration tests for the width of the box of Quick Find, which the user changes with the grip (QUICKFIND-043, QUICKFIND-054).

use gpui::{Pixels, px, size};
use serde_json::{Value, json};

use crate::{
    find_box::{BOTTOM_BAR, BOX, OPTION_BUTTONS, PLACE, TEXT, bounds_of, drag_grip, is_same_place, window},
    quick_find_shell::{QUICK_FIND, QuickFindShell},
};

/// The setting that keeps the width.
const WIDTH: &str = "find.box-width";

/// Opens the file `name` in `shell` and the box over it.
///
/// # Errors
///
/// Returns why the file could not be opened.
fn open_box(shell: &QuickFindShell, name: &str) -> Result<String, String> {
    let path = shell.open(name, "cart one\ncart two\n")?;
    shell.run(QUICK_FIND, &[]);
    Ok(path)
}

/// Returns the width of the box as it is drawn.
fn drawn_width(shell: &mut QuickFindShell) -> Pixels {
    bounds_of(shell, BOX).size.width
}

/// Covers QUICKFIND-054: the left edge follows the mouse, the right one stays, and the text and the place take the room.
#[test]
fn grip_when_dragged_should_move_the_left_edge_and_give_the_room_to_the_text_and_the_place() {
    // Arrange
    let mut shell = QuickFindShell::new().expect("the shell can be set up");
    open_box(&shell, "Shop.txt").expect("the file opens");
    let before = [BOX, TEXT, PLACE, OPTION_BUTTONS[0]].map(|part| bounds_of(&mut shell, part));

    for (distance, added) in [(-200.0, 200.0), (80.0, 120.0)] {
        // Act
        drag_grip(&mut shell, distance);

        // Assert
        let after = [BOX, TEXT, PLACE, OPTION_BUTTONS[0]].map(|part| bounds_of(&mut shell, part));
        assert!(is_same_place(after[0].right(), before[0].right()), "{distance}: {before:?}, {after:?}");
        for part in 0..3 {
            assert!(is_same_place(after[part].size.width, before[part].size.width + px(added)), "{distance}, part {part}: {before:?}, {after:?}");
        }
        assert_eq!((after[0].size.height, after[3].size), (before[0].size.height, before[3].size), "{distance}");
    }
}

/// Covers QUICKFIND-054: it is never narrower than at first and never wider than the text area, however far the mouse goes.
#[test]
fn grip_when_dragged_too_far_should_stop_at_the_limits() {
    // Arrange
    let mut shell = QuickFindShell::new().expect("the shell can be set up");
    open_box(&shell, "Shop.txt").expect("the file opens");
    let first = drawn_width(&mut shell);
    let area = bounds_of(&mut shell, BOTTOM_BAR);

    // Act
    drag_grip(&mut shell, 60.0);
    let narrowest = drawn_width(&mut shell);
    drag_grip(&mut shell, -5_000.0);
    let widest = bounds_of(&mut shell, BOX);
    drag_grip(&mut shell, 5_000.0);

    // Assert
    assert_eq!(narrowest, first);
    assert!(widest.left() >= area.left() && widest.size.width > first * 2.0, "{widest:?} over {area:?}");
    assert_eq!(drawn_width(&mut shell), first);
}

/// Covers QUICKFIND-054: a box that was made wide still fits when the window becomes narrow.
#[test]
fn box_when_the_window_becomes_narrow_should_stay_inside_the_text_area() {
    // Arrange
    let mut shell = QuickFindShell::new().expect("the shell can be set up");
    open_box(&shell, "Shop.txt").expect("the file opens");
    let first = drawn_width(&mut shell);
    drag_grip(&mut shell, -900.0);

    // Act
    window(&mut shell).simulate_resize(size(px(800.0), px(600.0)));
    shell.settle();

    // Assert
    let (whole, area) = (bounds_of(&mut shell, BOX), bounds_of(&mut shell, BOTTOM_BAR));
    assert!(whole.left() >= area.left() && whole.right() < area.right() && whole.size.width >= first, "{whole:?} over {area:?}");
}

/// Covers SPLIT-038: in a pane that is narrower than the box, the box gets narrower with it and stays inside.
#[test]
fn box_when_its_pane_is_narrow_should_get_narrower_and_stay_inside_the_pane() {
    // Arrange
    let mut shell = QuickFindShell::new().expect("the shell can be set up");
    shell.open("Shop.txt", "cart one\ncart two\n").expect("the file opens");
    window(&mut shell).simulate_resize(size(px(700.0), px(600.0)));
    shell.run("window.split-editor", &[("direction", "side-by-side"), ("share", "0.7")]);
    shell.run("window.next-split-pane", &[]);

    // Act
    shell.run(QUICK_FIND, &[]);

    // Assert
    let (whole, pane) = (bounds_of(&mut shell, BOX), bounds_of(&mut shell, "editor-pane-right"));
    assert!(whole.size.width > px(0.0) && pane.size.width > px(0.0), "{whole:?} in {pane:?}");
    assert!(whole.left() >= pane.left() && whole.right() <= pane.right(), "{whole:?} in {pane:?}");
    assert!(whole.top() >= pane.top() && whole.bottom() <= pane.bottom(), "{whole:?} in {pane:?}");
}

/// Covers QUICKFIND-043 and QUICKFIND-054: all boxes have the same width, open or opened later, and the state says it for each document.
#[test]
fn grip_when_dragged_should_change_the_width_of_every_box() {
    // Arrange
    let mut shell = QuickFindShell::new().expect("the shell can be set up");
    let first = open_box(&shell, "First.txt").expect("the file opens");
    let second = open_box(&shell, "Second.txt").expect("the file opens");
    let (drawn_before, before) = (drawn_width(&mut shell), shell.box_of(&second)["width"].as_f64().unwrap_or_default());

    // Act
    drag_grip(&mut shell, -150.0);

    // Assert
    let wide = drawn_width(&mut shell);
    let third = open_box(&shell, "Third.txt").expect("the file opens");
    assert_eq!(drawn_width(&mut shell), wide, "opened later");
    shell.run("window.activate-document", &[("path", &first)]);
    assert_eq!(drawn_width(&mut shell), wide, "open already");
    let widths = [&first, &second, &third].map(|path| shell.box_of(path)["width"].as_f64().unwrap_or_default());
    assert!(widths.iter().all(|width| (width - widths[0]).abs() < f64::EPSILON), "{widths:?}");
    assert!((widths[0] - before - f64::from(wide - drawn_before)).abs() < 1.0, "from {before} to {widths:?}, drawn {drawn_before} and {wide}");
}

/// Covers QUICKFIND-043 and QUICKFIND-054: the width is there after a restart.
#[test]
fn quick_find_when_rustide_was_started_again_should_have_the_width_of_before() {
    // Arrange
    let settings = tempfile::tempdir().expect("a temporary folder can be created");
    let mut before = QuickFindShell::with_settings(Some(settings.path())).expect("the shell can be set up");
    open_box(&before, "Shop.txt").expect("the file opens");
    let first = drawn_width(&mut before);
    drag_grip(&mut before, -150.0);
    let wide = drawn_width(&mut before);
    before.quit();

    // Act
    let mut shell = QuickFindShell::with_settings(Some(settings.path())).expect("the shell can be set up");
    open_box(&shell, "Shop.txt").expect("the file opens");

    // Assert
    assert!(wide > first);
    assert_eq!(drawn_width(&mut shell), wide);
}

/// Covers QUICKFIND-043 and AGENTS.md rule 57: the open box follows the setting, and a value that makes no sense gives a box that can be used.
#[test]
fn box_when_the_setting_changes_should_follow_it_within_the_limits() {
    // Arrange
    let mut shell = QuickFindShell::new().expect("the shell can be set up");
    open_box(&shell, "Shop.txt").expect("the file opens");
    let first = drawn_width(&mut shell);
    let area = bounds_of(&mut shell, BOTTOM_BAR);

    for (value, is_wider) in
        [(json!(500), true), (json!(0), false), (json!(-400), false), (json!(1), false), (json!(1.0e9), true), (json!("wide"), false), (Value::Null, false)]
    {
        // Act
        shell.choose_setting(WIDTH, value.clone());

        // Assert
        let whole = bounds_of(&mut shell, BOX);
        assert_eq!(whole.size.width > first, is_wider, "{value}: {whole:?}");
        assert!(whole.size.width >= first && whole.left() >= area.left() && whole.right() < area.right(), "{value}: {whole:?} over {area:?}");
    }
}
