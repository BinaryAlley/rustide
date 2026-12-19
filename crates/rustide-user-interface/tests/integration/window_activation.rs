//! Integration tests for [`WindowActivation`], with each kind of window that Rustide opens.

use gpui::{AnyWindowHandle, AppContext as _, Entity, Subscription, TestAppContext, VisualTestContext};
use rustide_user_interface::{FLOAT, WindowActivation};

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
