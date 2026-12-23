//! Integration tests for [`ModalDialog`]: what its contract promises to a feature, and what happens when a feature does not keep to it.

use std::{cell::Cell, rc::Rc};

use gpui::{AnyWindowHandle, App, Bounds, Empty, KeyUpEvent, Keystroke, Modifiers, MouseButton, Pixels, TestAppContext, VisualTestContext, point, px, size};
use rustide_user_interface::{ActiveTheme, DialogButton, DialogGiveUp, ModalDialog};

use crate::{
    feature_dialogs::{BUTTONS, FeatureDialogs, usual_size, windows_besides},
    file_command_shell::{EXPLORER, FileCommandShell},
};

/// The shell with its main window and a feature that has dialogs.
struct DialogShell {
    /// The shell.
    shell: FileCommandShell,
    /// The main window.
    main: VisualTestContext,
    /// What happened to the dialogs.
    dialogs: FeatureDialogs,
    /// The windows that are no dialogs.
    known: Vec<AnyWindowHandle>,
}

impl DialogShell {
    /// Sets up the shell and opens its main window.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    fn new() -> Result<Self, String> {
        let mut shell = FileCommandShell::new()?;
        let main = shell.open_window();
        let dialogs = shell.context.update(FeatureDialogs::register).map_err(|error| error.to_string())?;
        let known = shell.context.windows();
        Ok(Self { shell, main, dialogs, known })
    }

    /// Returns the app.
    const fn context(&self) -> &TestAppContext {
        &self.shell.context
    }

    /// Opens a dialog for each of `titles`, all in one step, and lets their windows open.
    fn open<const COUNT: usize>(&self, titles: [&'static str; COUNT]) -> [Option<ModalDialog>; COUNT] {
        let opened = self.context().update(|app| titles.map(|title| self.dialogs.open(title, app)));
        self.context().run_until_parked();
        opened
    }

    /// Closes `dialog` and lets that settle.
    fn close(&self, dialog: Option<ModalDialog>) {
        if let Some(dialog) = dialog {
            self.context().update(|app| dialog.close(app));
        }
        self.context().run_until_parked();
    }

    /// Returns the windows of the dialogs, in the order in which they opened.
    fn windows(&self) -> Vec<VisualTestContext> {
        windows_besides(&self.known, self.context())
    }

    /// Returns the titles of the dialogs whose windows are open, in the order in which they opened.
    fn titles(&self) -> Vec<String> {
        self.windows().iter_mut().filter_map(VisualTestContext::window_title).collect()
    }

    /// Clicks the toolbar button of the main window that saves every changed document.
    fn save_all_by_mouse(&mut self) {
        if let Some(button) = self.main.debug_bounds("file.save-all-button") {
            self.main.simulate_click(button.center(), Modifiers::none());
        }
        self.main.run_until_parked();
    }
}

/// Returns the handle of `window`.
fn handle_of(window: &mut VisualTestContext) -> AnyWindowHandle {
    window.update(|window, _| window.window_handle())
}

/// Returns where `window` is on the screen.
fn bounds_of(window: &mut VisualTestContext) -> Bounds<Pixels> {
    window.update(|window, _| window.bounds())
}

/// Returns where the button labelled `label` is drawn in `window`. gpui looks elements up by static text, so a test leaks a few short strings.
fn button_in(window: &mut VisualTestContext, label: &str) -> Option<Bounds<Pixels>> {
    window.debug_bounds(Box::leak(format!("dialog-button-{label}").into_boxed_str()))
}

/// Clicks the first button of the dialog in `window`, then presses Enter in it.
fn use_dialog(window: &mut VisualTestContext) {
    let [first, _] = BUTTONS;
    if let Some(button) = button_in(window, first) {
        window.simulate_click(button.center(), Modifiers::none());
    }
    window.simulate_keystrokes("enter");
    window.run_until_parked();
}

#[test]
fn open_when_called_should_return_before_the_window_is_there_and_then_show_what_the_feature_gave() {
    // Arrange
    let mut shell = DialogShell::new().expect("the shell can be set up");
    let main = handle_of(&mut shell.main);

    // Act
    let (dialog, count_at_once, built_at_once) = shell.context().update(|app| {
        let opened = shell.dialogs.open("About", app);
        (opened, app.windows().len(), shell.dialogs.built_count())
    });
    shell.context().run_until_parked();

    // Assert
    assert!(dialog.is_some());
    assert_eq!((count_at_once, built_at_once), (shell.known.len(), 0));
    assert_eq!((shell.titles(), shell.dialogs.built_count()), (vec!["About".to_owned()], 1));
    assert_eq!(shell.dialogs.measured_in(), [main], "texts are measured in the window that it opens over");
    let bounds = bounds_of(&mut shell.windows().remove(0));
    assert_eq!((bounds.size, bounds.center()), (usual_size(), bounds_of(&mut shell.main).center()));
    assert_eq!(shell.dialogs.given_up(), Vec::<&str>::new());
}

/// Covers QUESTION-032: a dialog is centered over the dialog that is open, whatever window is active.
#[test]
fn open_when_a_dialog_is_open_should_center_over_that_one_and_measure_in_it() {
    // Arrange
    let mut shell = DialogShell::new().expect("the shell can be set up");
    let other = shell.shell.context.open_window(size(px(600.0), px(400.0)), |_, _| Empty);
    other.update(&mut shell.shell.context, |_, window, _| window.activate_window()).expect("the window is open");
    shell.context().run_until_parked();
    shell.known = shell.context().windows();
    let [first] = shell.open(["First"]);
    let mut first_window = shell.windows().remove(0);
    let (first_handle, first_center) = (handle_of(&mut first_window), bounds_of(&mut first_window).center());
    let main_center = bounds_of(&mut shell.main).center();
    shell.main.update(|window, _| window.activate_window());
    shell.context().run_until_parked();

    // Act
    let [second] = shell.open(["Second"]);

    // Assert
    assert!(first.is_some() && second.is_some());
    assert_ne!(first_center, main_center, "the test needs windows in different places");
    let mut windows = shell.windows();
    assert_eq!(windows.len(), 2);
    assert_eq!(bounds_of(&mut windows[1]).center(), first_center);
    assert_eq!(shell.dialogs.measured_in(), [other.into(), first_handle]);
}

/// Covers QUESTION-031: a dialog is never higher than the screen.
#[test]
fn open_when_the_dialog_is_higher_than_the_screen_should_make_it_as_high_as_fits() {
    // Arrange
    let shell = DialogShell::new().expect("the shell can be set up");
    let screen = shell.context().read(|app| app.primary_display().map(|display| display.bounds())).expect("there is a screen");

    for height in [screen.size.height + px(1.0), px(100_000.0)] {
        // Act
        let wanted = size(px(400.0), height);
        let dialog = shell.context().update(|app| shell.dialogs.open_with("High", wanted, Rc::new(|_: &mut App| {}), app));
        shell.context().run_until_parked();

        // Assert
        let mut window = shell.windows().pop().expect("the dialog opens");
        let bounds = bounds_of(&mut window);
        assert!(bounds.size.height <= screen.size.height && bounds.size.height > px(0.0), "{height:?}: {bounds:?} on {screen:?}");
        assert_eq!(bounds.size.width, wanted.width);
        shell.close(dialog);
    }
}

/// Covers QUESTION-021: giving up only calls the feature's function, by the close button and by Esc, once each time.
#[test]
fn open_when_the_user_gives_up_should_call_the_function_and_leave_the_window_open() {
    // Arrange
    let shell = DialogShell::new().expect("the shell can be set up");
    shell.open(["First"]);
    let mut window = shell.windows().remove(0);
    let close_button = window.debug_bounds("dialog-close").expect("the title bar has a close button");
    let accept = button_in(&mut window, BUTTONS[0]).expect("the content is drawn");

    // Act
    window.simulate_click(close_button.center(), Modifiers::none());
    window.run_until_parked();
    let after_click = shell.dialogs.given_up();
    window.simulate_keystrokes("escape");
    window.run_until_parked();

    // Assert
    assert_eq!(after_click, ["First"]);
    assert_eq!(shell.dialogs.given_up(), ["First", "First"]);
    assert_eq!(shell.titles(), ["First"], "only the feature closes it");
    assert!(close_button.bottom() <= accept.top(), "the content is below the title bar: {close_button:?}, {accept:?}");
}

/// Covers QUESTION-035: of several dialogs only the last one takes clicks and keys, and each one does again once those above it are closed.
#[test]
fn close_when_dialogs_are_over_dialogs_should_give_clicks_and_keys_to_the_one_below() {
    // Arrange
    let mut shell = DialogShell::new().expect("the shell can be set up");
    let document = shell.shell.open("below-dialogs.txt");
    shell.shell.change(&document);
    let mut dialogs: Vec<Option<ModalDialog>> = shell.open(["First", "Second", "Third"]).into();
    let mut reached = Vec::new();

    // Act
    while let Some(last) = dialogs.pop() {
        for mut window in shell.windows() {
            use_dialog(&mut window);
        }
        shell.save_all_by_mouse();
        reached.push((shell.titles().len(), shell.dialogs.take_pressed(), shell.shell.changes_and_saves(&document)));
        shell.close(last);
    }
    shell.save_all_by_mouse();

    // Assert
    let twice = |title: &str| vec![format!("{title}: {}", BUTTONS[0]); 2];
    let untouched = Some((true, 0));
    assert_eq!(reached, [(3, twice("Third"), untouched), (2, twice("Second"), untouched), (1, twice("First"), untouched)]);
    assert_eq!(shell.shell.changes_and_saves(&document), Some((false, 1)), "the main window takes clicks again when no dialog is left");
}

/// Misuse: the feature must close the dialogs above first. When it does not, they stay, and nothing is blocked for good.
#[test]
fn close_when_a_dialog_is_still_over_it_should_leave_that_one_usable() {
    // Arrange
    let mut shell = DialogShell::new().expect("the shell can be set up");
    let document = shell.shell.open("wrong-order.txt");
    shell.shell.change(&document);
    let [first, second] = shell.open(["First", "Second"]);

    // Act
    shell.close(first);

    // Assert
    assert_eq!(shell.titles(), ["Second"]);
    use_dialog(&mut shell.windows().remove(0));
    assert_eq!(shell.dialogs.take_pressed().len(), 2, "the dialog above takes the click and the key");
    shell.save_all_by_mouse();
    assert_eq!(shell.shell.changes_and_saves(&document), Some((true, 0)), "and the main window still waits for it");
    shell.close(second);
    shell.save_all_by_mouse();
    assert_eq!(shell.shell.changes_and_saves(&document), Some((false, 1)));
}

/// Misuse: closing a dialog again does nothing, also not to a later one.
#[test]
fn close_when_the_dialog_is_closed_already_should_do_nothing() {
    // Arrange
    let shell = DialogShell::new().expect("the shell can be set up");
    let [first] = shell.open(["First"]);
    shell.close(first);
    shell.close(first);
    let after_twice = shell.titles();
    let [second] = shell.open(["Second"]);

    // Act
    shell.close(first);

    // Assert
    assert!(first.is_some() && first != second, "{first:?}, {second:?}");
    assert_eq!((after_twice, shell.titles()), (Vec::new(), vec!["Second".to_owned()]));
    assert_eq!(shell.dialogs.given_up(), Vec::<&str>::new());
}

/// A dialog can be closed from the moment it was asked for, also while others wait for their windows before and after it.
#[test]
fn close_when_several_dialogs_are_being_opened_should_leave_out_only_that_one() {
    for (closed, expected) in [(0, ["Second", "Third"]), (1, ["First", "Third"]), (2, ["First", "Second"])] {
        // Arrange
        let shell = DialogShell::new().expect("the shell can be set up");

        // Act
        let opened = shell.context().update(|app| {
            let dialogs = ["First", "Second", "Third"].map(|title| shell.dialogs.open(title, app));
            dialogs[closed].expect("there is a main window").close(app);
            dialogs
        });
        shell.context().run_until_parked();

        // Assert
        assert_eq!(shell.titles(), expected, "closed: {closed}");
        use_dialog(shell.windows().last_mut().expect("two are open"));
        assert_eq!(shell.dialogs.take_pressed().len(), 2, "closed: {closed}: the last one takes clicks and keys");
        for dialog in opened.into_iter().rev() {
            shell.close(dialog);
        }
        assert_eq!(shell.titles(), Vec::<String>::new(), "closed: {closed}");
        assert_eq!(shell.dialogs.given_up(), Vec::<&str>::new(), "closed: {closed}: closing is not giving up");
    }
}

/// What the dialog is about can be over while its view is being created.
#[test]
fn close_when_the_view_is_being_created_should_leave_no_window() {
    // Arrange
    let mut shell = DialogShell::new().expect("the shell can be set up");
    let dialog: Rc<Cell<Option<ModalDialog>>> = Rc::default();
    let closed = Rc::clone(&dialog);
    let give_up: DialogGiveUp = Rc::new(|_: &mut App| {});

    // Act
    let opened = shell.context().update(|app| {
        ModalDialog::open(
            app,
            "Over Already".into(),
            give_up,
            |_, _| usual_size(),
            move |_, context| {
                if let Some(opening) = closed.get() {
                    opening.close(context);
                }
                Empty
            },
        )
        .expect("nothing keeps the dialog from opening")
    });
    dialog.set(opened);
    shell.context().run_until_parked();

    // Assert
    assert!(opened.is_some());
    assert_eq!(shell.titles(), Vec::<String>::new());
    let [next] = shell.open(["Next"]);
    assert!(next.is_some());
    assert_eq!(shell.titles(), ["Next"], "the next dialog opens as usual");
    assert_eq!(shell.dialogs.measured_in(), [handle_of(&mut shell.main)]);
}

/// Covers QUESTION-027, for a dialog over a dialog too. Which window is at the front is up to the operating system, which gpui's test platform does not
/// imitate.
#[test]
fn close_when_dialogs_are_over_dialogs_should_leave_the_focus_in_each_window_where_it_was() {
    // Arrange
    let mut shell = DialogShell::new().expect("the shell can be set up");
    shell.shell.show(EXPLORER);
    let focus = shell.shell.explorer_focus();
    let was_focused = shell.main.update(|window, _| focus.is_focused(window));
    let [first] = shell.open(["First"]);
    let mut first_window = shell.windows().remove(0);
    first_window.simulate_keystrokes("tab");
    let [second] = shell.open(["Second"]);

    // Act
    shell.close(second);
    first_window.simulate_keystrokes("enter");
    let pressed = shell.dialogs.take_pressed();
    shell.close(first);

    // Assert
    assert_eq!(pressed, [format!("First: {}", BUTTONS[1])], "the focus is still on the second button");
    assert!(was_focused && shell.main.update(|window, _| focus.is_focused(window)));
}

/// The usual way: giving up changes the state, which closes the dialog while its own window handles the click or key. A dialog can also open another one over
/// itself before it gives up.
#[test]
fn open_when_giving_up_closes_the_dialog_or_opens_another_should_do_that() {
    for (way, opens_another) in [("key", false), ("click", false), ("key", true), ("click", true)] {
        // Arrange
        let shell = DialogShell::new().expect("the shell can be set up");
        let dialog: Rc<Cell<Option<ModalDialog>>> = Rc::default();
        let (given_up, dialogs) = (Rc::clone(&dialog), shell.dialogs.clone());
        let and_then: DialogGiveUp = Rc::new(move |app: &mut App| {
            if opens_another {
                dialogs.open("Really?", app);
            } else if let Some(open) = given_up.take() {
                open.close(app);
            }
        });
        dialog.set(shell.context().update(|app| shell.dialogs.open_with("First", usual_size(), and_then, app)));
        shell.context().run_until_parked();
        let mut window = shell.windows().remove(0);

        // Act
        if way == "key" {
            window.simulate_keystrokes("escape");
        } else {
            let close_button = window.debug_bounds("dialog-close").expect("the title bar has a close button");
            window.simulate_click(close_button.center(), Modifiers::none());
        }
        shell.context().run_until_parked();

        // Assert
        let expected: &[&str] = if opens_another { &["First", "Really?"] } else { &[] };
        assert_eq!(shell.titles(), expected, "{way}, opens another: {opens_another}");
        assert_eq!(shell.dialogs.given_up(), ["First"], "{way}, opens another: {opens_another}");
    }
}

/// A press in a window that waits brings the dialog to the front.
#[test]
fn simulate_mouse_down_when_the_window_waits_for_a_dialog_should_bring_the_last_dialog_to_the_front() {
    // Arrange
    let mut shell = DialogShell::new().expect("the shell can be set up");
    shell.open(["First", "Second"]);
    let mut windows = shell.windows();
    let last = handle_of(&mut windows[1]);
    let mut first = windows.remove(0);

    for waiting in [&mut shell.main, &mut first] {
        waiting.update(|window, _| window.activate_window());
        waiting.run_until_parked();
        let center = waiting.update(|window, _| point(window.viewport_size().width / 2.0, window.viewport_size().height / 2.0));
        let active_before = waiting.read(App::active_window);

        // Act
        waiting.simulate_mouse_down(center, MouseButton::Left, Modifiers::none());
        waiting.run_until_parked();

        // Assert
        assert_ne!(active_before, Some(last));
        assert_eq!(waiting.read(App::active_window), Some(last));
    }
}

/// A button is pressed by a key only as the dialog decides: once for each press, and not when a key is released that was down when the dialog opened.
#[test]
fn simulate_event_when_a_button_has_the_focus_should_press_it_once_for_each_key_press() {
    for key in ["enter", "space"] {
        // Arrange
        let shell = DialogShell::new().expect("the shell can be set up");
        shell.open(["First"]);
        let mut window = shell.windows().remove(0);
        let release = || KeyUpEvent { keystroke: Keystroke { key: key.to_owned(), ..Keystroke::default() } };

        // Act
        window.simulate_event(release());
        window.run_until_parked();
        let after_old_key = shell.dialogs.take_pressed();
        window.simulate_keystrokes(key);
        window.simulate_event(release());
        window.run_until_parked();

        // Assert
        assert_eq!(after_old_key, Vec::<String>::new(), "{key}");
        assert_eq!(shell.dialogs.take_pressed(), [format!("First: {}", BUTTONS[0])], "{key}");
    }
}

/// A button runs its own command, and is as wide as its label needs, which the feature can ask for before.
#[test]
fn simulate_click_when_a_dialog_button_is_clicked_should_run_its_command_and_be_as_wide_as_it_says() {
    // Arrange
    let shell = DialogShell::new().expect("the shell can be set up");
    shell.open(["First"]);
    let mut window = shell.windows().remove(0);
    let drawn = BUTTONS.map(|label| button_in(&mut window, label).expect("the button is drawn"));
    let widths = window.update(|window, app| BUTTONS.map(|label| DialogButton::width(label, &ActiveTheme::of(app), window)));

    // Act
    for button in drawn {
        window.simulate_click(button.center(), Modifiers::none());
    }

    // Assert
    assert_eq!(shell.dialogs.take_pressed(), BUTTONS.map(|label| format!("First: {label}")));
    for (button, width) in drawn.iter().zip(widths) {
        assert!((button.size.width - width).abs() < px(1.0), "{button:?} is not {width:?} wide");
    }
    assert!(drawn[0].right() <= drawn[1].left() && widths[1] > widths[0], "{drawn:?}");
}

/// Without a main window nothing opens, also when there was one before.
#[test]
fn open_when_the_main_window_is_closed_should_open_nothing() {
    // Arrange
    let mut shell = DialogShell::new().expect("the shell can be set up");
    shell.main.update(|window, _| window.remove_window());
    shell.context().run_until_parked();

    // Act
    let dialogs = shell.open(["First"]);

    // Assert
    assert_eq!((dialogs, shell.titles(), shell.dialogs.given_up()), ([None], Vec::new(), Vec::new()));
}

/// The window that the dialog was to open over can be gone by then. The feature's function is called, so the feature does not wait for something that nobody
/// sees.
#[test]
fn open_when_the_windows_close_before_the_dialog_opens_should_give_up_once() {
    // Arrange
    let mut shell = DialogShell::new().expect("the shell can be set up");
    let main = handle_of(&mut shell.main);

    // Act
    let dialog = shell.context().update(|app| {
        let opened = shell.dialogs.open("First", app);
        main.update(app, |_, window, _| window.remove_window()).expect("the main window is open");
        opened
    });
    shell.context().run_until_parked();

    // Assert
    assert!(dialog.is_some());
    assert_eq!((shell.titles(), shell.dialogs.given_up()), (Vec::new(), vec!["First"]));
    shell.close(dialog);
    assert_eq!(shell.dialogs.given_up(), ["First"], "closing it afterwards does nothing more");
}

/// Covers OPTIONS-012: the size can be changed only when the feature said so, and never starts larger than the screen.
#[test]
fn open_resizable_when_called_should_open_a_window_that_the_user_can_resize() {
    // Arrange
    let shell = DialogShell::new().expect("the shell can be set up");
    shell.open(["Fixed"]);
    let huge = size(px(100_000.0), px(100_000.0));

    // Act
    let dialog = shell.context().update(|app| {
        let smallest = size(px(200.0), px(100.0));
        ModalDialog::open_resizable(app, "Resizable".into(), Rc::new(|_: &mut App| {}), smallest, move |_, _| huge, |_, _| Empty)
            .expect("nothing keeps the dialog from opening")
    });
    shell.context().run_until_parked();

    // Assert
    assert!(dialog.is_some());
    let resizable: Vec<bool> = shell.windows().iter_mut().map(|window| window.update(|drawn, _| drawn.is_resizable())).collect();
    assert_eq!(resizable, [false, true]);
    let screen = shell.context().read(|app| app.primary_display().map(|display| display.bounds())).expect("there is a screen");
    let opened = bounds_of(&mut shell.windows().remove(1)).size;
    assert!(opened.width <= screen.size.width && opened.height <= screen.size.height, "{opened:?} on {screen:?}");
}

/// Covers OPTIONS-004: the window is the active one again, and a dialog that is closed leaves the others as they are.
#[test]
fn bring_to_front_when_another_window_is_active_should_activate_the_dialog() {
    // Arrange
    let mut shell = DialogShell::new().expect("the shell can be set up");
    let [first] = shell.open(["First"]);
    let first = first.expect("the dialog opens");
    let first_handle = handle_of(&mut shell.windows().remove(0));
    let main = handle_of(&mut shell.main);
    let active_after = |activated: &mut DialogShell| {
        activated.main.update(|window, _| window.activate_window());
        activated.context().run_until_parked();
        activated.context().update(|app| first.bring_to_front(app));
        activated.context().run_until_parked();
        activated.context().read(App::active_window)
    };

    // Act
    let while_open = active_after(&mut shell);
    shell.close(Some(first));
    let after_closing = active_after(&mut shell);

    // Assert
    assert_eq!((while_open, after_closing), (Some(first_handle), Some(main)));
}
