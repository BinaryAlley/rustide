//! Integration tests for the margin left of the line numbers as a feature takes it over with [`IndicatorMargin`] (BREAKPOINT-001, BREAKPOINT-010,
//! BREAKPOINT-015, BREAKPOINT-020).

use std::{cell::RefCell, collections::BTreeSet, path::PathBuf, rc::Rc, sync::Arc, time::Duration};

use gpui::{
    AnyView, AppContext as _, Bounds, Context, InteractiveElement as _, IntoElement, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, Render,
    Styled as _, Window, div, px,
};
use rustide_commands::{CommandId, MenuItem};
use rustide_editor::fixtures::FakeStructureProvider;
use rustide_user_interface::{IndicatorMargin, RegistrationError, register_indicator_margin};
use serde_json::{Value, json};

use crate::text_surface_shell::SurfaceShell;

/// Longer than the pointer has to rest until a box opens.
const BOX_WAIT: Duration = Duration::from_secs(2);

/// The debug selector of the box.
const BOX: &str = "margin-box";

/// The box of the stand-in feature.
struct MarginBox;

impl Render for MarginBox {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        div().w(px(100.0)).h(px(20.0)).debug_selector(|| BOX.to_owned())
    }
}

/// The presses that the margin has told of: the name of the file and the line.
pub(crate) type Presses = Rc<RefCell<Vec<(PathBuf, u32)>>>;

/// Returns a margin that notes presses in `presses`, and has a box and a menu beside line 2.
pub(crate) fn margin(presses: &Presses) -> IndicatorMargin {
    let noted = Rc::clone(presses);
    IndicatorMargin {
        pointed_icon: "show-next-statement",
        press: Rc::new(move |path, line, _| noted.borrow_mut().push((path.to_path_buf(), line))),
        menu: Rc::new(|_, line, _| if line == 2 { vec![MenuItem::Command(CommandId::new("edit.select-all"))] } else { Vec::new() }),
        lines_with_box: Rc::new(|_, _| BTreeSet::from([2])),
        open_box: Rc::new(|_, _, app| AnyView::from(app.new(|_| MarginBox))),
    }
}

/// Opens a file of three lines whose language knows where a program can pause, with the margin registered. Returns the shell, the file and the presses.
fn shell_with_margin() -> Result<(SurfaceShell, PathBuf, Presses), String> {
    let mut shell = SurfaceShell::new("first.txt", "nothing")?;
    let presses = Presses::default();
    let registered = margin(&presses);
    shell.fixture.context.update(|app| register_indicator_margin(app, registered)).map_err(|error| error.to_string())?;
    shell.fixture.register_structure_provider(|path| path.extension().is_some_and(|extension| extension == "shop"), Arc::new(FakeStructureProvider));
    let path = shell.fixture.open("Cart.shop", "one;\ntwo;\nthree;\n")?;
    shell.draw();
    Ok((shell, path, presses))
}

/// Returns where the margin beside `line` is, when it takes the pointer.
fn cell(shell: &mut SurfaceShell, line: u32) -> Option<Bounds<Pixels>> {
    let selector: &'static str = match line {
        1 => "editor-indicator-margin-1",
        2 => "editor-indicator-margin-2",
        3 => "editor-indicator-margin-3",
        _ => return None,
    };
    shell.window.debug_bounds(selector)
}

/// Presses `button` in the margin beside `line`.
fn press(shell: &mut SurfaceShell, line: u32, button: MouseButton) {
    let position = cell(shell, line).map_or_default(|bounds| bounds.center());
    shell.window.simulate_mouse_move(position, None, Modifiers::none());
    shell.window.simulate_event(MouseDownEvent { position, modifiers: Modifiers::none(), button, click_count: 1, first_mouse: false });
    shell.window.simulate_event(MouseUpEvent { position, modifiers: Modifiers::none(), button, click_count: 1 });
    shell.draw();
}

/// Covers BREAKPOINT-001: a press in the margin tells the file and the line, and leaves the caret and the selection alone.
#[test]
fn margin_when_it_is_pressed_should_tell_the_line_and_select_nothing() {
    // Arrange
    let (mut shell, path, presses) = shell_with_margin().expect("the shell can be set up");
    let before = shell.fixture.state().get("caret").cloned();

    // Act
    press(&mut shell, 3, MouseButton::Left);
    press(&mut shell, 1, MouseButton::Left);

    // Assert
    assert_eq!(*presses.borrow(), [(path.clone(), 3), (path, 1)]);
    assert_eq!(shell.fixture.state().get("caret").cloned(), before, "the caret stays");
}

/// Covers BREAKPOINT-015: the box opens beside a line that has one while the pointer rests there, and nowhere else.
#[test]
fn margin_when_the_pointer_rests_on_a_line_with_a_box_should_open_it() {
    // Arrange
    let (mut shell, _, _) = shell_with_margin().expect("the shell can be set up");
    let mut opens = |line: u32| {
        let position = cell(&mut shell, line).map_or_default(|bounds| bounds.center());
        shell.window.simulate_mouse_move(position, None, Modifiers::none());
        shell.fixture.context.executor().advance_clock(BOX_WAIT);
        shell.draw();
        shell.window.debug_bounds(BOX).is_some()
    };

    // Act
    let opened = (opens(1), opens(2));

    // Assert
    assert_eq!(opened, (false, true));
}

/// Covers BREAKPOINT-020: a right click opens the rows of the feature, and nothing where it has none.
#[test]
fn margin_when_it_is_right_clicked_should_open_the_menu_only_where_there_are_rows() {
    // Arrange
    let (mut shell, _, presses) = shell_with_margin().expect("the shell can be set up");
    let menu = |shown: &SurfaceShell| shown.fixture.state().get("isContextMenuOpen").and_then(Value::as_bool);

    // Act
    press(&mut shell, 1, MouseButton::Right);
    let without_rows = menu(&shell);
    press(&mut shell, 2, MouseButton::Right);
    let with_rows = menu(&shell);

    // Assert
    assert_eq!((without_rows, with_rows), (Some(false), Some(true)), "state: {}", shell.fixture.state());
    assert!(presses.borrow().is_empty(), "a right click is no press");
}

/// Covers BREAKPOINT-016: in a file of a language that does not say where a program can pause the margin takes nothing.
#[test]
fn margin_when_the_language_knows_no_pause_places_should_not_be_there() {
    // Arrange
    let (mut shell, _, _) = shell_with_margin().expect("the shell can be set up");
    let in_known_language = cell(&mut shell, 1).is_some();

    // Act
    shell.fixture.open("notes.txt", "one\ntwo\n").expect("the file can be opened");
    shell.draw();

    // Assert
    assert!(in_known_language);
    assert_eq!(cell(&mut shell, 1), None);
}

/// Covers EDITOR-003: with its setting off there is no margin that takes the pointer, and it is back when the setting is on again.
#[test]
fn margin_when_its_setting_is_off_should_not_be_there() {
    // Arrange
    let (mut shell, _, _) = shell_with_margin().expect("the shell can be set up");

    // Act
    let mut is_there = |is_on: bool| {
        shell.fixture.choose_setting("editor.indicator-margin", json!(is_on));
        shell.draw();
        cell(&mut shell, 1).is_some()
    };
    let (off, on) = (is_there(false), is_there(true));

    // Assert
    assert_eq!((off, on), (false, true));
}

/// Covers [`register_indicator_margin`]: a press can mean only one thing, so a second feature is refused.
#[test]
fn register_indicator_margin_when_one_is_registered_should_fail() {
    // Arrange
    let (shell, _, presses) = shell_with_margin().expect("the shell can be set up");

    // Act
    let second = shell.fixture.context.update(|app| register_indicator_margin(app, margin(&presses)));

    // Assert
    assert!(matches!(second, Err(RegistrationError::IndicatorMarginTaken)), "{second:?}");
}
