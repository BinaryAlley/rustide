//! The box of Quick Find as the mouse finds it. What the tests had to settle is named here: the debug selectors of its parts, which only tests use.
//!
//! - A button that runs a command is called by it, as in every toolbar: "quick-find.find-next-button".
//! - The menu of Find Next is the menu that all menus are, so its rows are "menu-0-row-0" and so on.
//! - The drawn color of a text cannot be read, so the label of a place that does nothing yet has a name of its own, which says so ([`red_place_row`]).

use std::{cell::RefCell, rc::Rc};

use gpui::{Bounds, Modifiers, MouseButton, Pixels, VisualTestContext, point, px};
use rustide_commands::{Command, CommandError, CommandId, CommandParameter, ParameterKind};
use rustide_user_interface::CommandDispatcher;

use crate::quick_find_shell::QuickFindShell;

/// The whole box with its borders.
pub(crate) const BOX: &str = "quick-find-box";

/// The button that switches to Replace.
pub(crate) const REPLACE_SWITCH: &str = "edit.quick-replace-button";

/// The search text, with the cross and the arrow of its list.
pub(crate) const TEXT: &str = "quick-find-text";

/// The cross in the search text (QUICKFIND-053).
pub(crate) const CLEAR_TEXT: &str = "quick-find-clear-text";

/// The arrow that opens the list of earlier texts.
pub(crate) const TEXT_LIST_BUTTON: &str = "quick-find-text-list-button";

/// The button Find Next.
pub(crate) const FIND_NEXT_BUTTON: &str = "quick-find.find-next-button";

/// The arrow beside Find Next that opens its menu.
pub(crate) const FIND_NEXT_MENU_BUTTON: &str = "quick-find-find-next-menu-button";

/// The button Close.
pub(crate) const CLOSE_BUTTON: &str = "quick-find.close-button";

/// The buttons of the options, from left to right.
pub(crate) const OPTION_BUTTONS: [&str; 3] = ["quick-find-option-matchCase", "quick-find-option-matchWholeWord", "quick-find-option-useRegularExpressions"];

/// The control that says where to search.
pub(crate) const PLACE: &str = "quick-find-place";

/// The arrow at its right end.
pub(crate) const PLACE_ARROW: &str = "quick-find-place-arrow";

/// The grip in the lower left corner (QUICKFIND-054).
pub(crate) const GRIP: &str = "quick-find-grip";

/// The line along the bottom edge that shows the focus.
pub(crate) const FOCUS_LINE: &str = "quick-find-focus-line";

/// The open list of earlier texts.
pub(crate) const TEXT_LIST: &str = "quick-find-text-list";

/// The heading "Search options" in that list.
pub(crate) const TEXT_LIST_HEADING: &str = "quick-find-text-list-heading";

/// The entry "Find In Files..." at its end (QUICKFIND-055).
pub(crate) const FIND_IN_FILES_ROW: &str = "quick-find.find-in-files-row";

/// The open menu of Find Next.
pub(crate) const FIND_NEXT_MENU: &str = "menu-0";

/// The open list of places.
pub(crate) const PLACE_LIST: &str = "quick-find-place-list";

/// The bar below the text of the editor, which is as wide as the text area and its vertical scroll bar.
pub(crate) const BOTTOM_BAR: &str = "editor-bottom-bar";

/// How far apart two edges may be that count as one: borders and rounding.
const TOLERANCE: f32 = 2.5;

/// What the search of Find in Files takes. With `isApart` it leaves the window "Find and Replace" and its results to be added to alone (QUICKFIND-035).
const SEARCH_PARAMETERS: &[CommandParameter] =
    &[parameter("text"), parameter("matchCase"), parameter("matchWholeWord"), parameter("useRegularExpressions"), parameter("lookIn"), parameter("isApart")];

/// What the command takes that changes a choice of Find in Files.
const CHOICE_PARAMETERS: &[CommandParameter] = &[parameter("choice"), parameter("value")];

/// Returns the parameter `name`.
const fn parameter(name: &'static str) -> CommandParameter {
    CommandParameter { name, description: "", kind: ParameterKind::Text, is_required: false }
}

/// The commands of Find in Files that were run.
pub(crate) type CommandsRun = Rc<RefCell<Vec<&'static str>>>;

/// Returns the row `index` of the list of earlier texts.
pub(crate) fn text_row(index: usize) -> &'static str {
    selector(format!("quick-find-text-list-row-{index}"))
}

/// Returns the row `index` of the list of places.
pub(crate) fn place_row(index: usize) -> &'static str {
    selector(format!("quick-find-place-list-row-{index}"))
}

/// Returns the label of the row `index` of the list of places while it is drawn in the red of what is not implemented.
pub(crate) fn red_place_row(index: usize) -> &'static str {
    selector(format!("quick-find-place-list-row-{index}-not-implemented"))
}

/// Returns the row `index` of the menu of Find Next.
pub(crate) fn menu_row(index: usize) -> &'static str {
    selector(format!("menu-0-row-{index}"))
}

/// Returns `text` as a debug selector, which gpui only takes when it lives as long as the program.
fn selector(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

/// Returns the main window of `shell`.
///
/// # Panics
///
/// Panics when there is none, which makes the test fail.
#[expect(clippy::expect_used, reason = "a test that works in the window must fail without one")]
pub(crate) fn window(shell: &mut QuickFindShell) -> &mut VisualTestContext {
    shell.window.as_mut().expect("the shell has no window")
}

/// Returns whether the part `part` is drawn.
pub(crate) fn is_drawn(shell: &mut QuickFindShell, part: &'static str) -> bool {
    window(shell).debug_bounds(part).is_some()
}

/// Returns where the part `part` is drawn.
///
/// # Panics
///
/// Panics when it is not drawn, which makes the test fail.
#[expect(clippy::panic, reason = "a part that is not drawn must fail the test that looks for it")]
pub(crate) fn bounds_of(shell: &mut QuickFindShell, part: &'static str) -> Bounds<Pixels> {
    window(shell).debug_bounds(part).unwrap_or_else(|| panic!("{part} is not drawn"))
}

/// Clicks the middle of the part `part`, and lets what that starts come to its end.
pub(crate) fn click(shell: &mut QuickFindShell, part: &'static str) {
    let middle = bounds_of(shell, part).center();
    window(shell).simulate_click(middle, Modifiers::none());
    shell.settle();
}

/// Drags the grip `distance` pixels to the right, or to the left when that is negative, in several steps.
pub(crate) fn drag_grip(shell: &mut QuickFindShell, distance: f32) {
    let start = bounds_of(shell, GRIP).center();
    let opened = window(shell);
    opened.simulate_mouse_down(start, MouseButton::Left, Modifiers::none());
    for share in [0.1, 0.5, 1.0] {
        opened.simulate_mouse_move(start + point(px(distance * share), px(0.0)), MouseButton::Left, Modifiers::none());
    }
    opened.simulate_mouse_up(start + point(px(distance), px(0.0)), MouseButton::Left, Modifiers::none());
    shell.settle();
}

/// Returns whether `left` and `right` are the same place, but for borders and rounding.
pub(crate) fn is_same_place(left: Pixels, right: Pixels) -> bool {
    f32::from(left - right).abs() <= TOLERANCE
}

/// Registers the commands of Find in Files that Quick Find works with. They only note that they were run.
///
/// # Errors
///
/// Returns that there is such a command already.
pub(crate) fn register_find_in_files(shell: &QuickFindShell) -> Result<CommandsRun, CommandError> {
    let commands_run = CommandsRun::default();
    let commands = [
        Command::new(CommandId::new("edit.find-in-files"), "Find in Files"),
        Command::new(CommandId::new("find-in-files.find-all"), "Find All in Files").with_parameters(SEARCH_PARAMETERS),
        Command::new(CommandId::new("find-in-files.set-choice"), "Set Search Choice").with_parameters(CHOICE_PARAMETERS),
    ];
    for command in commands {
        let (id, noted) = (command.id.as_str(), Rc::clone(&commands_run));
        shell.context.update(|app| {
            CommandDispatcher::register(
                app,
                command,
                Some(Rc::new(move |_, _| {
                    noted.borrow_mut().push(id);
                    Ok(())
                })),
            )
        })?;
    }
    shell.settle();
    Ok(commands_run)
}
