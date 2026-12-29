//! Integration tests for the window of Quick Watch: its keys, its buttons and its list (VARIABLES-123, VARIABLES-136, THEMEDARK-703).

use gpui::{MouseButton, VisualTestContext};
use rustide_commands::CommandOutcome;
use rustide_debug_adapter::fixtures::FakeDebuggedProgram;
use rustide_user_interface::{READ_PROGRAM_OUTPUT, RUN_PROGRAMS};
use serde_json::{Value, json};

use crate::{
    quick_watch::{CLOSE, OPEN, SET, earlier, expression, is_open, quick_rows, row, run},
    variables_shell::press_on,
    watch_shell::{QUICK_WATCH, WatchShell, count_of, press_keys, run_as_agent, type_text},
    watch_typing::bounds_of,
};

/// The shell with the main window and a paused program that knows some expressions.
struct DialogShell {
    /// The shell.
    watched: WatchShell,
    /// The program.
    program: FakeDebuggedProgram,
    /// The main window.
    main: VisualTestContext,
}

impl DialogShell {
    /// Sets up the shell with the main window.
    ///
    /// # Errors
    ///
    /// Returns what could not be set up.
    fn new() -> Result<Self, String> {
        let (mut watched, program) = WatchShell::paused()?;
        watched.knows_settable("total", "int", &["4"]);
        watched.knows_variable("count", &["7"]);
        watched.knows_call("Count()", &["1", "2", "3"]);
        let main = watched.shell.open_window();
        Ok(Self { watched, program, main })
    }

    /// Opens the dialog with `text` and returns its window.
    ///
    /// # Errors
    ///
    /// Returns that no window opens.
    fn open(&self, text: &str) -> Result<VisualTestContext, String> {
        run(&self.watched, OPEN, &[("expression", text)]);
        self.dialog()
    }

    /// Returns the window of the open dialog.
    ///
    /// # Errors
    ///
    /// Returns that there is none.
    fn dialog(&self) -> Result<VisualTestContext, String> {
        let windows = self.watched.shell.context.windows();
        let window = windows.last().filter(|_| windows.len() == 2).ok_or("the dialog has no window")?;
        let dialog = VisualTestContext::from_window(*window, &self.watched.shell.context);
        dialog.run_until_parked();
        Ok(dialog)
    }

    /// Presses `keys` in `window` and waits until everything is evaluated.
    fn press(&self, window: &mut VisualTestContext, keys: &str) {
        press_keys(window, keys);
        self.watched.settle();
    }

    /// Returns how many windows there are.
    fn window_count(&self) -> usize {
        self.watched.shell.context.windows().len()
    }

    /// Returns the open text box of the list, or null.
    fn text_box(&self) -> Value {
        self.watched.shell.state(QUICK_WATCH).get("textBox").cloned().unwrap_or_default()
    }
}

/// Covers VARIABLES-040 and VARIABLES-123: Ctrl+D, Q opens the dialog. Its box has the focus with everything selected, Enter evaluates and leaves the dialog
/// open, and Esc closes it.
#[test]
fn press_when_the_dialog_is_open_should_evaluate_with_enter_and_close_with_escape() {
    // Arrange
    let mut shown = DialogShell::new().expect("the shell can be set up");
    let mut main = shown.main.clone();
    shown.press(&mut main, "ctrl-d q");
    let opened_by_keys = is_open(&shown.watched.shell);
    run(&shown.watched, CLOSE, &[]);
    let mut dialog = shown.open("total").expect("the dialog opens");

    // Act
    type_text(&mut dialog, "Count()");
    let (typed, before) = (expression(&shown.watched.shell), count_of(&shown.program, "Count()"));
    shown.press(&mut dialog, "enter");
    let once = quick_rows(&shown.watched.shell);
    shown.press(&mut dialog, "enter");
    let twice = quick_rows(&shown.watched.shell);
    let is_still_open = is_open(&shown.watched.shell);
    shown.press(&mut dialog, "escape");

    // Assert
    assert!(opened_by_keys && is_still_open);
    assert_eq!((typed.as_str(), before), ("Count()", 0), "typing replaces what was selected and evaluates nothing");
    assert_eq!((once, twice), (vec![row("Count()", "1")], vec![row("Count()", "2")]));
    assert_eq!((is_open(&shown.watched.shell), shown.window_count()), (false, 1));
    shown.main = main;
}

/// Covers VARIABLES-123: Reevaluate and Add Watch can be clicked and pressed with Alt+R and Alt+W, and Close closes the dialog.
#[test]
fn buttons_when_they_are_pressed_should_do_what_they_say() {
    // Arrange
    let shown = DialogShell::new().expect("the shell can be set up");
    let mut dialog = shown.open("Count()").expect("the dialog opens");

    // Act
    press_on(&mut dialog, "quick-watch-reevaluate", MouseButton::Left, 1);
    shown.watched.settle();
    let by_click = count_of(&shown.program, "Count()");
    shown.press(&mut dialog, "alt-r");
    let by_key = count_of(&shown.program, "Count()");
    press_on(&mut dialog, "quick-watch-add-watch", MouseButton::Left, 1);
    let added_by_click = shown.watched.names();
    shown.press(&mut dialog, "alt-w");
    let added_by_key = shown.watched.names();
    let is_still_open = is_open(&shown.watched.shell);
    press_on(&mut dialog, "quick-watch-close", MouseButton::Left, 1);

    // Assert
    assert_eq!((by_click, by_key), (1, 2));
    assert_eq!((added_by_click.len(), added_by_key.len(), is_still_open), (1, 2, true));
    assert_eq!((count_of(&shown.program, "Count()"), is_open(&shown.watched.shell), shown.window_count()), (2, false, 1));
}

/// Covers VARIABLES-123 and VARIABLES-136: the arrow opens the earlier expressions. Choosing one puts it into the box and evaluates nothing, and Esc closes the
/// list first.
#[test]
fn arrow_when_an_earlier_expression_is_chosen_should_put_it_into_the_box() {
    // Arrange
    let shown = DialogShell::new().expect("the shell can be set up");
    let mut dialog = shown.open("Count()").expect("the dialog opens");
    shown.press(&mut dialog, "enter");
    run(&shown.watched, SET, &[("expression", "count")]);
    shown.press(&mut dialog, "enter");

    // Act
    press_on(&mut dialog, "quick-watch-arrow", MouseButton::Left, 1);
    press_keys(&mut dialog, "escape");
    let is_still_open = is_open(&shown.watched.shell);
    press_on(&mut dialog, "quick-watch-arrow", MouseButton::Left, 1);
    press_on(&mut dialog, "quick-watch-earlier-1", MouseButton::Left, 1);
    shown.watched.settle();
    let chosen = expression(&shown.watched.shell);
    shown.press(&mut dialog, "enter");

    // Assert
    assert_eq!((is_still_open, chosen.as_str()), (true, "Count()"));
    assert_eq!(earlier(&shown.watched.shell), ["Count()", "count"]);
    assert_eq!(count_of(&shown.program, "Count()"), 2, "choosing it ran nothing, and Enter works in the box again");
}

/// Covers VARIABLES-123 and VARIABLES-133: a double click on the value opens its box, in which Esc closes only the box and Enter does not evaluate the
/// expression of the dialog. Tab goes around the controls.
#[test]
fn value_when_it_is_clicked_twice_should_open_its_box_in_the_dialog() {
    // Arrange
    let shown = DialogShell::new().expect("the shell can be set up");
    let mut dialog = shown.open("total").expect("the dialog opens");
    let cell = "quick-watch-row-0-value";

    // Act
    press_on(&mut dialog, cell, MouseButton::Left, 2);
    shown.watched.shell.wait_until(|_| !shown.text_box().is_null());
    let opened = shown.text_box();
    shown.press(&mut dialog, "escape");
    let (closed, is_still_open) = (shown.text_box(), is_open(&shown.watched.shell));
    let asked = count_of(&shown.program, "total");
    shown.press(&mut dialog, "f2");
    shown.watched.shell.wait_until(|_| !shown.text_box().is_null());
    let by_key = shown.text_box();
    shown.press(&mut dialog, "enter");
    shown.press(&mut dialog, "tab tab");
    shown.press(&mut dialog, "escape");

    // Assert
    assert_eq!(opened.get("text"), Some(&json!("4")));
    assert_eq!((closed, is_still_open), (Value::Null, true));
    assert_eq!(by_key.get("column"), Some(&json!("value")));
    assert_eq!(count_of(&shown.program, "total"), asked, "a value that stays as it was sets and evaluates nothing");
    assert!(!is_open(&shown.watched.shell));
}

/// Covers VARIABLES-136: a person who types into the dialog of an agent has it from then on.
#[test]
fn type_when_an_agent_opened_the_dialog_should_give_it_to_the_person() {
    // Arrange
    let shown = DialogShell::new().expect("the shell can be set up");
    let both = [READ_PROGRAM_OUTPUT.name, RUN_PROGRAMS.name];
    run_as_agent(&shown.watched, &both, OPEN, &[("expression", "total")]);
    shown.watched.settle();
    let mut dialog = shown.dialog().expect("the dialog opens");
    let by_agent = run_as_agent(&shown.watched, &both, SET, &[("expression", "count")]);
    let again = run_as_agent(&shown.watched, &both, SET, &[("expression", "total")]);

    // Act
    type_text(&mut dialog, "s");
    let after_typing = run_as_agent(&shown.watched, &both, SET, &[("expression", "count")]);

    // Assert
    assert_eq!((by_agent, again), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert!(matches!(after_typing, CommandOutcome::Failed { .. }), "{after_typing:?}");
    assert_eq!(expression(&shown.watched.shell), "totals");
}

/// Covers VARIABLES-136: Undo acts on the box while the dialog is open, and on nothing of it any more once it has closed.
#[test]
fn undo_when_the_dialog_has_closed_should_not_bring_back_its_text() {
    // Arrange
    let shown = DialogShell::new().expect("the shell can be set up");
    let mut dialog = shown.open("total").expect("the dialog opens");
    type_text(&mut dialog, "count");

    // Act
    for _ in "count".chars() {
        press_keys(&mut dialog, "ctrl-z");
    }
    let undone = expression(&shown.watched.shell);
    type_text(&mut dialog, "s");
    press_keys(&mut dialog, "escape");
    // The system brings the main window to the front, which the platform of the tests leaves out.
    let mut main = shown.main.clone();
    main.update(|window, _| window.activate_window());
    main.run_until_parked();
    let after_closing = shown.watched.shell.run("edit.undo", &[]);
    run(&shown.watched, OPEN, &[("expression", "count")]);

    // Assert
    assert_eq!(undone, "total");
    assert_ne!(after_closing, CommandOutcome::Completed);
    assert_eq!(expression(&shown.watched.shell), "count");
}

/// Covers VARIABLES-123 and THEMEDARK-703: a very long value stays in its column, and the buttons stay where they are.
#[test]
fn value_when_it_is_very_long_should_stay_in_its_column() {
    // Arrange
    let shown = DialogShell::new().expect("the shell can be set up");
    shown.watched.knows_variable("long", &[&"wood ".repeat(20_000)]);
    let mut dialog = shown.open("total").expect("the dialog opens");
    let before = (bounds_of(&mut dialog, "quick-watch-row-0-value"), bounds_of(&mut dialog, "quick-watch-close"));

    // Act
    run(&shown.watched, SET, &[("expression", "long")]);
    shown.press(&mut dialog, "enter");
    let after = (bounds_of(&mut dialog, "quick-watch-row-0-value"), bounds_of(&mut dialog, "quick-watch-close"));

    // Assert
    assert!(quick_rows(&shown.watched.shell).first().is_some_and(|(name, value)| name == "long" && value.starts_with("wood wood")));
    assert_eq!(after, before);
}

/// Covers VARIABLES-123: the dialog closes with its window when the program goes on while a value is typed in it.
#[test]
fn quick_watch_when_the_program_goes_on_should_close_its_window() {
    // Arrange
    let shown = DialogShell::new().expect("the shell can be set up");
    let mut dialog = shown.open("total").expect("the dialog opens");
    press_on(&mut dialog, "quick-watch-row-0-value", MouseButton::Left, 2);
    shown.watched.shell.wait_until(|_| !shown.text_box().is_null());

    // Act
    let ran_on = shown.watched.run_on(&shown.program);

    // Assert
    assert!(ran_on);
    assert_eq!((is_open(&shown.watched.shell), shown.window_count()), (false, 1));
}
