//! Integration tests for what leaving a tool window for the document leaves alone (DOCK-059): a press of Esc that was meant for something else, a drag, and the
//! program that the user works in.

use gpui::{KeyDownEvent, Keystroke, Modifiers, MouseButton, VisualTestContext, point, px};
use rustide_commands::CommandOutcome;

use crate::{
    feature_dialogs::{FeatureDialogs, windows_besides},
    file_command_shell::EXPLORER,
    focus_after_closing::{FocusShell, Holder},
};

/// Goes to the active document.
const GO_TO_DOCUMENT: &str = "window.go-to-active-document";

/// Returns the shell with a document and with the focus in the explorer.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn in_explorer() -> Result<FocusShell, String> {
    let focus_shell = FocusShell::new()?;
    focus_shell.shell.open("first.txt");
    focus_shell.shell.show(EXPLORER);
    Ok(focus_shell)
}

/// Returns how wide the explorer is drawn in `window`, in whole pixels, or `None` when it is not.
fn explorer_width(window: &mut VisualTestContext) -> Option<i32> {
    #[expect(clippy::cast_possible_truncation, reason = "no window is wider than an integer can say")]
    window.debug_bounds(EXPLORER.as_str()).map(|bounds| f32::from(bounds.size.width).round() as i32)
}

/// Covers DOCK-059: without a document the command refuses and says why, whoever runs it.
#[test]
fn go_to_active_document_when_no_document_is_open_should_refuse_and_say_why() {
    // Arrange
    let mut focus_shell = FocusShell::new().expect("the shell can be set up");
    focus_shell.shell.show(EXPLORER);

    // Act
    let outcome = focus_shell.shell.run(GO_TO_DOCUMENT, &[]);

    // Assert
    assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains("no document is open")), "{outcome:?}");
    assert_eq!(focus_shell.holder(), Holder::ToolWindow(EXPLORER));
}

/// Covers DOCK-059: an Esc that is held down was meant for what it closed first, so only a new press goes to the document.
#[test]
fn escape_when_it_is_held_down_should_not_go_to_the_document() {
    for is_held in [true, false] {
        // Arrange
        let mut focus_shell = in_explorer().expect("the shell can be set up");
        let keystroke = Keystroke::parse("escape").expect("Esc is a key");

        // Act
        focus_shell.window.simulate_event(KeyDownEvent { keystroke, is_held, prefer_character_input: false });

        // Assert
        assert_eq!(focus_shell.holder() == Holder::ToolWindow(EXPLORER), is_held);
    }
}

/// Covers DOCK-059: an agent can run the command while the user works in another program, which keeps the keys.
#[test]
fn go_to_active_document_when_another_program_is_in_front_should_leave_it_there() {
    // Arrange
    let mut focus_shell = in_explorer().expect("the shell can be set up");
    focus_shell.window.deactivate_window();

    // Act
    let outcome = focus_shell.shell.run(GO_TO_DOCUMENT, &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert!(!focus_shell.window.update(|window, _| window.is_window_active()), "Rustide took the keys from the other program");
    assert!(matches!(focus_shell.holder(), Holder::Document(_)), "the focus of the main window is elsewhere");
}

/// Covers DOCK-059: an agent can run the command while a dialog waits for the user, which keeps the keys.
#[test]
fn go_to_active_document_when_a_dialog_is_open_should_leave_it_in_front() {
    // Arrange
    let focus_shell = in_explorer().expect("the shell can be set up");
    let known = focus_shell.shell.context.windows();
    let dialogs = focus_shell.shell.context.update(FeatureDialogs::register).expect("the command is new");
    focus_shell.shell.context.update(|app| dialogs.open("Choose", app)).expect("there is a main window");
    focus_shell.shell.context.run_until_parked();
    let mut opened = windows_besides(&known, &focus_shell.shell.context);
    let dialog = opened.first_mut().expect("the dialog is open");
    dialog.update(|window, _| window.activate_window());
    dialog.run_until_parked();

    // Act
    let outcome = focus_shell.shell.run(GO_TO_DOCUMENT, &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert!(dialog.update(|window, _| window.is_window_active()), "the main window took the keys from the dialog");
}

/// Covers DOCK-059 and DOCK-019: a drag of a splitter has Esc first too. The panes stay as large as they are, and no line follows the pointer any longer.
#[test]
fn escape_when_a_splitter_is_dragged_should_end_the_drag_first() {
    // Arrange
    let mut focus_shell = in_explorer().expect("the shell can be set up");
    let mut window = focus_shell.window.clone();
    let explorer = window.debug_bounds(EXPLORER.as_str()).expect("the explorer is drawn");
    let documents = window.debug_bounds("document-area").expect("the documents are drawn");
    let is_explorer_at_the_right = explorer.left() > documents.left();
    let gap = if is_explorer_at_the_right { (documents.right(), explorer.left()) } else { (explorer.right(), documents.left()) };
    let splitter = point((gap.0 + gap.1) / 2.0, documents.center().y);
    let inwards = if is_explorer_at_the_right { px(-40.0) } else { px(40.0) };
    let at_first = explorer_width(&mut window);
    window.simulate_mouse_down(splitter, MouseButton::Left, Modifiers::none());
    window.simulate_mouse_move(splitter + point(inwards, px(0.0)), Some(MouseButton::Left), Modifiers::none());
    window.run_until_parked();
    let while_dragged = (explorer_width(&mut window), focus_shell.holder());
    let line_while_dragged = window.debug_bounds("splitter-line");

    // Act
    window.simulate_keystrokes("escape");
    window.simulate_mouse_move(splitter + point(inwards * 2.0, px(0.0)), Some(MouseButton::Left), Modifiers::none());
    window.run_until_parked();
    let after_the_drag = (explorer_width(&mut window), focus_shell.holder());
    let line_afterwards = window.debug_bounds("splitter-line");
    window.simulate_mouse_up(splitter + point(inwards * 2.0, px(0.0)), MouseButton::Left, Modifiers::none());
    window.run_until_parked();

    // Assert
    assert!(line_while_dragged.is_some(), "the splitter was not dragged");
    assert_eq!(line_afterwards, None, "the line is gone");
    assert_eq!(while_dragged.0, at_first, "the panes keep their sizes during the drag");
    assert_eq!(after_the_drag, while_dragged);
    assert_eq!(explorer_width(&mut window), at_first, "letting go after Esc resizes nothing");
}
