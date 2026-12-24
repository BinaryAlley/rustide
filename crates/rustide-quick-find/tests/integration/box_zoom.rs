//! Integration tests for the zoom of the box, which is that of the editor it lies over (QUICKFIND-039). Sizes are only compared with those at 100%.

use gpui::{Bounds, Pixels, px};
use serde_json::Value;

use crate::{
    find_box::{
        BOTTOM_BAR, BOX, CLOSE_BUTTON, FIND_NEXT_BUTTON, FIND_NEXT_MENU, FIND_NEXT_MENU_BUTTON, OPTION_BUTTONS, PLACE, PLACE_LIST, TEXT, TEXT_LIST,
        TEXT_LIST_BUTTON, bounds_of, click, drag_grip, place_row, text_row,
    },
    quick_find_shell::{FIND_NEXT, QUICK_FIND, QuickFindShell},
    replace_shell::{NEW_TEXT, QUICK_REPLACE},
    tooltips::tooltip_bounds,
};

/// The zooms of the tests, each with its command and how large the box is beside that at 100%.
const ZOOMS: [(&str, f32); 2] = [("editor.zoom-200", 2.0), ("editor.zoom-50", 0.5)];

/// The zoom that a document has at first.
const NO_ZOOM: &str = "editor.zoom-100";

/// Returns a shell with the document `Shop.txt`, whose box was opened by `command` and has an earlier text.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn opened(command: &'static str) -> Result<QuickFindShell, String> {
    let shell = QuickFindShell::new()?;
    shell.open("Shop.txt", "cart one\ncart two\n")?;
    shell.find("cart");
    shell.run(FIND_NEXT, &[]);
    shell.run(command, &[]);
    Ok(shell)
}

/// Returns whether `zoomed` is `factor` times as wide and as high as `plain`, but for borders and rounding.
fn is_scaled(zoomed: Bounds<Pixels>, plain: Bounds<Pixels>, factor: f32) -> bool {
    let is_near = |size: Pixels, wanted: Pixels| (size - wanted).abs() <= px(3.0) + wanted * 0.05;
    is_near(zoomed.size.width, plain.size.width * factor) && is_near(zoomed.size.height, plain.size.height * factor)
}

/// Returns the width of the box in the state.
fn width(shell: &QuickFindShell) -> f64 {
    shell.active_box().get("width").and_then(Value::as_f64).unwrap_or_default()
}

/// Covers QUICKFIND-039: the box and its parts follow the zoom while it is open, and it stays at the right end of the editor. Opened later it is the same.
#[test]
fn box_when_the_editor_is_zoomed_should_grow_and_shrink_with_it() {
    let parts = [BOX, TEXT, NEW_TEXT, FIND_NEXT_BUTTON, CLOSE_BUTTON, OPTION_BUTTONS[0], PLACE];
    for (zoom, factor) in ZOOMS {
        // Arrange
        let mut shell = opened(QUICK_REPLACE).expect("the box opens");
        let plain = parts.map(|part| bounds_of(&mut shell, part));

        // Act
        shell.run(zoom, &[]);

        // Assert
        let zoomed = parts.map(|part| bounds_of(&mut shell, part));
        for (number, part) in parts.into_iter().enumerate() {
            assert!(is_scaled(zoomed[number], plain[number], factor), "{zoom}, {part}: {:?} beside {:?}", zoomed[number], plain[number]);
        }
        assert!((zoomed[0].right() - plain[0].right()).abs() < px(3.0), "{zoom}: {:?} beside {:?}", zoomed[0], plain[0]);
        shell.press("escape");
        shell.run(QUICK_REPLACE, &[]);
        assert_eq!(parts.map(|part| bounds_of(&mut shell, part)), zoomed, "{zoom}: opened anew");
        shell.run(NO_ZOOM, &[]);
        assert_eq!(parts.map(|part| bounds_of(&mut shell, part)), plain, "{zoom}: back at 100%");
    }
}

/// Covers QUICKFIND-039: the lists of the box grow and shrink with it, and so does the menu of Find Next.
#[test]
fn lists_when_the_editor_is_zoomed_should_grow_and_shrink_with_it() {
    for (zoom, factor) in ZOOMS {
        for (opener, parts) in
            [(TEXT_LIST_BUTTON, [TEXT_LIST, text_row(0)]), (PLACE, [PLACE_LIST, place_row(0)]), (FIND_NEXT_MENU_BUTTON, [FIND_NEXT_MENU, "menu-0-row-0"])]
        {
            // Arrange
            let mut shell = opened(QUICK_FIND).expect("the box opens");
            click(&mut shell, opener);
            let plain = parts.map(|part| bounds_of(&mut shell, part));
            shell.press("escape");
            shell.run(zoom, &[]);

            // Act
            click(&mut shell, opener);

            // Assert
            for (part, at_first) in parts.into_iter().zip(plain) {
                let zoomed = bounds_of(&mut shell, part);
                assert!(is_scaled(zoomed, at_first, factor), "{zoom}, {part}: {zoomed:?} beside {at_first:?}");
            }
        }
    }
}

/// Covers QUICKFIND-039: a tooltip of the box has the zoom too, and is as before when the zoom is taken back.
#[test]
fn tooltip_when_the_editor_is_zoomed_should_grow_and_shrink_with_it() {
    for (zoom, factor) in ZOOMS {
        for part in [CLOSE_BUTTON, OPTION_BUTTONS[0], TEXT] {
            // Arrange
            let mut shell = opened(QUICK_FIND).expect("the box opens");
            let plain = tooltip_bounds(&mut shell, part).expect("the control has a tooltip");

            // Act
            shell.run(zoom, &[]);

            // Assert
            let zoomed = tooltip_bounds(&mut shell, part).expect("the control has a tooltip");
            assert!(is_scaled(zoomed, plain, factor), "{zoom}, {part}: {zoomed:?} beside {plain:?}");
            shell.run(NO_ZOOM, &[]);
            let after = tooltip_bounds(&mut shell, part).expect("the control has a tooltip");
            assert_eq!(after.size, plain.size, "{zoom}, {part}: back at 100%");
        }
    }
}

/// Covers QUICKFIND-039 and QUICKFIND-054: the width that is kept is the one at 100%, also when the grip is dragged in a zoomed editor. Another editor shows it
/// by its own zoom.
#[test]
fn grip_when_dragged_in_a_zoomed_editor_should_keep_the_width_at_100_percent() {
    // Arrange
    let mut shell = opened(QUICK_FIND).expect("the box opens");
    let (plain, kept) = (bounds_of(&mut shell, BOX), width(&shell));
    shell.run("editor.zoom-200", &[]);
    let kept_while_zoomed = width(&shell);

    // Act
    drag_grip(&mut shell, -100.0);

    // Assert
    let (zoomed, kept_after) = (bounds_of(&mut shell, BOX), width(&shell));
    assert!((kept_while_zoomed - kept).abs() < 0.5, "{kept} became {kept_while_zoomed} by the zoom");
    assert!((kept_after - kept - 50.0).abs() <= 2.0, "{kept} became {kept_after} by 100 px at 200%");
    assert!((zoomed.size.width - (plain.size.width * 2.0 + px(100.0))).abs() <= px(4.0), "{zoomed:?} beside {plain:?}");
    shell.open("Other.txt", "cart\n").expect("the file opens");
    // It opens at the zoom that was set last (EDITOR-139).
    shell.run(NO_ZOOM, &[]);
    shell.run(QUICK_FIND, &[]);
    let other = bounds_of(&mut shell, BOX);
    assert!((other.size.width - (plain.size.width + px(50.0))).abs() <= px(3.0), "{other:?} beside {plain:?}");
    assert!((other.size.height - plain.size.height).abs() <= px(1.0), "the zoom of one editor is not that of the other: {other:?} beside {plain:?}");
}

/// Covers QUICKFIND-039 and QUICKFIND-054: however large the zoom, the box does not leave the editor.
#[test]
fn box_when_the_zoom_leaves_no_room_should_stay_in_the_editor() {
    // Arrange
    let mut shell = opened(QUICK_FIND).expect("the box opens");
    shell.choose("width", "700");
    let plain = bounds_of(&mut shell, BOX);

    // Act
    shell.run("editor.zoom-400", &[]);

    // Assert
    let (zoomed, editor) = (bounds_of(&mut shell, BOX), bounds_of(&mut shell, BOTTOM_BAR));
    assert!(zoomed.size.width > plain.size.width, "{zoomed:?} beside {plain:?}");
    assert!(zoomed.left() >= editor.left() - px(1.0) && zoomed.right() <= editor.right() + px(1.0), "{zoomed:?} in {editor:?}");
}
