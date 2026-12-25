//! Integration tests for [`rustide_user_interface::MenuStrip`] in the main window: going from one open menu to another with the pointer (MENUBAR-007).

use std::{cell::Cell, rc::Rc};

use gpui::{Bounds, Modifiers, MouseButton, Pixels, Point, point, px};
use rustide_user_interface::ToolWindowInUse;

use crate::{
    document_well::bounds_of,
    file_command_shell::{EXPLORER, OUTPUT},
    focus_after_closing::{FocusShell, Holder},
};

/// The titles of menus that have rows without any feature.
const TITLES: [&str; 3] = ["File", "Edit", "View"];

/// The title of a menu that has no rows without the feature that fills it.
const EMPTY_TITLE: &str = "Git";

/// Returns where the title `title` is drawn.
///
/// # Panics
///
/// Panics when it is not drawn, which makes the test fail.
#[expect(clippy::panic, reason = "a title that is not drawn must fail the test that points at it")]
fn title_bounds(focus_shell: &mut FocusShell, title: &str) -> Bounds<Pixels> {
    bounds_of(&mut focus_shell.window, format!("menu-strip-{title}")).unwrap_or_else(|| panic!("{title} is not drawn"))
}

/// Moves the pointer to `position`.
fn move_to(focus_shell: &mut FocusShell, position: Point<Pixels>) {
    focus_shell.window.simulate_mouse_move(position, None, Modifiers::none());
    focus_shell.window.run_until_parked();
}

/// Moves the pointer onto the title `title`.
fn point_at(focus_shell: &mut FocusShell, title: &str) {
    let position = title_bounds(focus_shell, title).center();
    move_to(focus_shell, position);
}

/// Presses `button` on the title `title` and does not let it go.
fn press_on(focus_shell: &mut FocusShell, title: &str, button: MouseButton) {
    let position = title_bounds(focus_shell, title).center();
    focus_shell.window.simulate_mouse_down(position, button, Modifiers::none());
    focus_shell.window.run_until_parked();
}

/// Lets `button` go on the title `title`.
fn release_on(focus_shell: &mut FocusShell, title: &str, button: MouseButton) {
    let position = title_bounds(focus_shell, title).center();
    focus_shell.window.simulate_mouse_up(position, button, Modifiers::none());
    focus_shell.window.run_until_parked();
}

/// Presses and releases the left button on the title `title`.
fn click(focus_shell: &mut FocusShell, title: &str) {
    press_on(focus_shell, title, MouseButton::Left);
    release_on(focus_shell, title, MouseButton::Left);
}

/// Returns the title of the menu that is open, which the menu's left border is in line with (MENUBAR-008), or `None` when none is.
fn open_title(focus_shell: &mut FocusShell) -> Option<&'static str> {
    let menu = focus_shell.window.debug_bounds("menu-0")?;
    TITLES.into_iter().find(|title| (title_bounds(focus_shell, title).left() - menu.left()).abs() < px(1.0))
}

/// Covers MENUBAR-007: with a menu open, the pointer opens the menu of each title that it comes to, in both directions, and Esc gives the focus back to what
/// had it before the first menu opened. The tool window in use stays the same all along.
#[test]
fn simulate_mouse_move_when_a_menu_is_open_should_open_the_menu_under_the_pointer_and_keep_where_the_user_works() {
    for works_in_document in [false, true] {
        // Arrange
        let mut focus_shell = FocusShell::new().expect("the shell can be set up");
        focus_shell.shell.show(EXPLORER);
        if works_in_document {
            focus_shell.shell.open("first.txt");
        }
        focus_shell.window.run_until_parked();
        let before = (focus_shell.holder(), focus_shell.window.read(ToolWindowInUse::current));
        let change_count = Rc::new(Cell::new(0_usize));
        let counted = Rc::clone(&change_count);
        focus_shell.window.update(|_, app| app.observe_global::<ToolWindowInUse>(move |_| counted.set(counted.get() + 1)).detach());
        click(&mut focus_shell, "File");
        let mut opened = vec![open_title(&mut focus_shell)];

        // Act
        for title in ["Edit", "View", "Edit", "File", "View"] {
            point_at(&mut focus_shell, title);
            opened.push(open_title(&mut focus_shell));
        }
        focus_shell.press("escape");

        // Assert
        let case = format!("in a document: {works_in_document}");
        assert_eq!(opened, ["File", "Edit", "View", "Edit", "File", "View"].map(Some), "{case}");
        assert_eq!(open_title(&mut focus_shell), None, "{case}: Esc closes the menu");
        assert_eq!((focus_shell.holder(), focus_shell.window.read(ToolWindowInUse::current)), before, "{case}");
        assert_eq!(matches!(before.0, Holder::Document(_)), works_in_document, "{case}");
        assert_eq!(change_count.get(), 0, "{case}: the window in use changed meanwhile");
    }
}

/// Covers MENUBAR-007: a press on another title opens its menu before the button is let go, and one on the title of the open menu closes that.
#[test]
fn simulate_mouse_down_when_a_menu_is_open_should_open_the_menu_pressed_or_close_the_open_one() {
    // Arrange
    let mut focus_shell = FocusShell::new().expect("the shell can be set up");
    focus_shell.shell.show(OUTPUT);
    click(&mut focus_shell, "File");

    // Act
    press_on(&mut focus_shell, "View", MouseButton::Left);
    let pressed = open_title(&mut focus_shell);
    release_on(&mut focus_shell, "View", MouseButton::Left);
    let released = open_title(&mut focus_shell);
    press_on(&mut focus_shell, "View", MouseButton::Left);
    let pressed_again = open_title(&mut focus_shell);
    release_on(&mut focus_shell, "View", MouseButton::Left);

    // Assert
    assert_eq!((pressed, released, pressed_again), (Some("View"), Some("View"), None));
    assert_eq!(open_title(&mut focus_shell), None, "the release opens nothing");
    assert_eq!(focus_shell.holder(), Holder::ToolWindow(OUTPUT));
}

/// Covers MENUBAR-007: the right button on a title closes the open menu, as everywhere outside it.
#[test]
fn simulate_mouse_down_when_the_right_button_is_pressed_on_a_title_should_close_the_open_menu() {
    for title in ["File", "Edit"] {
        // Arrange
        let mut focus_shell = FocusShell::new().expect("the shell can be set up");
        click(&mut focus_shell, "File");
        let before = open_title(&mut focus_shell);

        // Act
        press_on(&mut focus_shell, title, MouseButton::Right);

        // Assert
        assert_eq!((before, open_title(&mut focus_shell)), (Some("File"), None), "{title}");
    }
}

/// Covers MENUBAR-007: the pointer changes nothing on the empty part of the bar and on the rows of the menu.
#[test]
fn simulate_mouse_move_when_the_pointer_is_on_no_other_title_should_leave_the_menu_open() {
    // Arrange
    let mut focus_shell = FocusShell::new().expect("the shell can be set up");
    click(&mut focus_shell, "Edit");
    let title = title_bounds(&mut focus_shell, "Edit").center();
    let window_width = focus_shell.window.update(|window, _| window.viewport_size().width);
    let row = focus_shell.window.debug_bounds("menu-0-row-1").expect("the menu has rows").center();
    let places = [("the empty part of the bar", point(window_width - px(20.0), title.y)), ("a row", row), ("its own title", title)];

    for (name, position) in places {
        // Act
        move_to(&mut focus_shell, position);

        // Assert
        assert_eq!(open_title(&mut focus_shell), Some("Edit"), "{name}");
    }
}

/// Covers MENUBAR-007: a submenu that is open goes with its menu.
#[test]
fn simulate_mouse_move_when_a_submenu_is_open_should_close_it_with_its_menu() {
    // Arrange
    let mut focus_shell = FocusShell::new().expect("the shell can be set up");
    click(&mut focus_shell, "File");
    let submenu_row = focus_shell.window.debug_bounds("menu-0-row-0").expect("the first row of the File menu is New").center();
    move_to(&mut focus_shell, submenu_row);
    let was_open = focus_shell.window.debug_bounds("menu-1").is_some();

    // Act
    point_at(&mut focus_shell, "Edit");

    // Assert
    assert!(was_open, "the submenu opens");
    assert_eq!((open_title(&mut focus_shell), focus_shell.window.debug_bounds("menu-1")), (Some("Edit"), None));
}

/// Covers MENUBAR-007 and AGENTS.md rule 30: a title whose menu has no rows says so, and no menu is open then. The focus is back where it was.
#[test]
fn simulate_mouse_move_when_the_menu_under_the_pointer_has_no_rows_should_say_so_and_leave_no_menu_open() {
    // Arrange
    let mut focus_shell = FocusShell::new().expect("the shell can be set up");
    focus_shell.shell.show(EXPLORER);
    click(&mut focus_shell, "File");
    let before = focus_shell.shell.status();

    // Act
    point_at(&mut focus_shell, EMPTY_TITLE);

    // Assert
    let status = focus_shell.shell.status();
    assert!(before != status && status.contains(EMPTY_TITLE), "{status}");
    assert_eq!(focus_shell.window.debug_bounds("menu-0"), None);
    assert_eq!(focus_shell.holder(), Holder::ToolWindow(EXPLORER));
    point_at(&mut focus_shell, "Edit");
    assert_eq!(open_title(&mut focus_shell), None, "without an open menu the pointer opens none");
}

/// Covers MENUBAR-007: without an open menu the pointer opens none.
#[test]
fn simulate_mouse_move_when_no_menu_is_open_should_open_none() {
    // Arrange
    let mut focus_shell = FocusShell::new().expect("the shell can be set up");

    for title in TITLES {
        // Act
        point_at(&mut focus_shell, title);

        // Assert
        assert_eq!(open_title(&mut focus_shell), None, "{title}");
    }
}
