//! Integration tests for [`WindowActivation`], with each kind of window that Rustide opens.

use gpui::{AnyWindowHandle, AppContext as _, Entity, Subscription, TestAppContext, VisualTestContext};
use rustide_user_interface::{FLOAT, PathDialog, WindowActivation};

use crate::{
    feature_dialogs::{FeatureDialogs, windows_besides},
    file_command_shell::{EXPLORER, FileCommandShell},
};

/// Counts how often a window has become active.
struct Counter {
    /// How often.
    count: usize,
    /// Keeps it counting.
    subscription: Option<Subscription>,
}

impl Counter {
    /// Creates a counter that counts from now on.
    fn new(context: &mut TestAppContext) -> Entity<Self> {
        context.new(|counter_context| {
            let subscription = WindowActivation::observe(counter_context, |counter: &mut Self, _| counter.count += 1);
            Self { count: 0, subscription: Some(subscription) }
        })
    }
}

/// Makes `window` active, or inactive, as `is_active` says.
fn change(window: &mut VisualTestContext, is_active: bool) {
    if is_active {
        window.update(|active, _| active.activate_window());
        window.run_until_parked();
    } else {
        window.deactivate_window();
    }
}

#[test]
fn observe_when_any_window_becomes_active_should_call_back_until_dropped() {
    // Arrange
    let mut shell = FileCommandShell::new().expect("the shell can be set up");
    let mut main = shell.open_window();
    let main_handle: AnyWindowHandle = main.update(|window, _| window.window_handle());
    shell.show(EXPLORER);
    shell.run(FLOAT.as_str(), &[("toolWindow", EXPLORER.as_str())]);
    let mut floating = windows_besides(&[main_handle], &shell.context);
    let known = shell.context.windows();
    let dialogs = shell.context.update(FeatureDialogs::register).expect("the command is new");
    shell.context.update(|app| dialogs.open("Choose", app)).expect("there is a main window");
    shell.context.run_until_parked();
    let mut dialog = windows_besides(&known, &shell.context);
    assert_eq!((floating.len(), dialog.len()), (1, 1), "each window is open");
    let mut windows = vec![("the main window", main), ("a floating window", floating.remove(0)), ("a dialog", dialog.remove(0))];
    for (_, window) in &mut windows {
        change(window, false);
    }
    let counter = Counter::new(&mut shell.context);
    let count = |context: &TestAppContext| counter.read_with(context, |counted, _| counted.count);
    let is_any_active = |context: &TestAppContext| context.read(WindowActivation::is_any_active);

    for (number, (name, window)) in (1..).zip(&mut windows) {
        // Act
        let before = is_any_active(&shell.context);
        change(window, true);
        let (while_active, number_so_far) = (is_any_active(&shell.context), count(&shell.context));
        change(window, false);

        // Assert
        assert_eq!((before, while_active, number_so_far), (false, true, number), "{name}");
        assert_eq!(count(&shell.context), number, "{name}: leaving it is no activation");
    }
    let subscription = counter.update(&mut shell.context, |counted, _| counted.subscription.take());
    drop(subscription);
    if let Some((_, window)) = windows.first_mut() {
        change(window, true);
    }
    assert_eq!(count(&shell.context), 3, "nobody asks any more");
}

/// Returns whether `window` is active.
fn is_active(window: &mut VisualTestContext) -> bool {
    window.update(|shown, _| shown.is_window_active())
}

/// Covers DEBUGRUN-004: while the user works in another program the main window comes to the front, and the keyboard focus in it stays where it was.
#[test]
fn bring_to_front_when_no_window_is_active_should_activate_the_main_window_and_keep_its_focus() {
    // Arrange
    let mut shell = FileCommandShell::new().expect("the shell can be set up");
    let mut main = shell.open_window();
    let typed_in = main.update(|window, app| {
        let handle = app.focus_handle();
        window.focus(&handle, app);
        handle
    });
    change(&mut main, false);

    // Act
    shell.context.update(WindowActivation::bring_to_front);
    shell.context.run_until_parked();

    // Assert
    assert!(is_active(&mut main));
    assert!(main.update(|window, _| typed_in.is_focused(window)), "the focus has moved");
}

/// Covers DEBUGRUN-004: while the user works in a floating window, the main window does not take the keys from it.
#[test]
fn bring_to_front_when_a_floating_window_is_active_should_change_nothing() {
    // Arrange
    let mut shell = FileCommandShell::new().expect("the shell can be set up");
    let mut main = shell.open_window();
    let main_handle: AnyWindowHandle = main.update(|window, _| window.window_handle());
    shell.show(EXPLORER);
    shell.run(FLOAT.as_str(), &[("toolWindow", EXPLORER.as_str())]);
    let mut floating = windows_besides(&[main_handle], &shell.context).remove(0);
    change(&mut floating, true);

    // Act
    shell.context.update(WindowActivation::bring_to_front);
    shell.context.run_until_parked();

    // Assert
    assert_eq!((is_active(&mut floating), is_active(&mut main)), (true, false));
}

/// Covers DEBUGRUN-004: while a dialog waits, it is what comes to the front, since the main window takes no keys then.
#[test]
fn bring_to_front_when_a_dialog_is_open_should_activate_the_dialog() {
    // Arrange
    let mut shell = FileCommandShell::new().expect("the shell can be set up");
    let mut main = shell.open_window();
    let known = shell.context.windows();
    let dialogs = shell.context.update(FeatureDialogs::register).expect("the command is new");
    shell.context.update(|app| dialogs.open("Choose", app)).expect("there is a main window");
    shell.context.run_until_parked();
    let mut dialog = windows_besides(&known, &shell.context).remove(0);
    // The test platform leaves the main window active when another one opens.
    change(&mut dialog, false);
    change(&mut main, false);

    // Act
    shell.context.update(WindowActivation::bring_to_front);
    shell.context.run_until_parked();

    // Assert
    assert_eq!((is_active(&mut dialog), is_active(&mut main)), (true, false));
}

/// Covers DEBUGRUN-004: while a file picker of the operating system is open the user works there, though no window of Rustide is active; once it is
/// answered, the main window can come again.
#[test]
fn bring_to_front_when_a_file_picker_is_open_should_wait_until_it_is_answered() {
    // Arrange
    let mut shell = FileCommandShell::new().expect("the shell can be set up");
    let mut main = shell.open_window();
    change(&mut main, false);
    shell.context.update(|app| PathDialog::File("Open").ask(app, |_, _| Ok(())));
    shell.context.run_until_parked();

    // Act
    shell.context.update(WindowActivation::bring_to_front);
    shell.context.run_until_parked();
    let while_open = is_active(&mut main);
    shell.context.simulate_path_prompt_response(|_| None);
    shell.context.run_until_parked();
    shell.context.update(WindowActivation::bring_to_front);
    shell.context.run_until_parked();

    // Assert
    assert_eq!((while_open, is_active(&mut main)), (false, true));
}

/// Covers DEBUGRUN-004: a Rustide without a window has nothing to bring to the front.
#[test]
fn bring_to_front_when_there_is_no_window_should_open_none() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");

    // Act
    shell.context.update(WindowActivation::bring_to_front);
    shell.context.run_until_parked();

    // Assert
    assert_eq!(shell.context.windows(), []);
}
