//! Integration tests for [`DockingService::bring_forward_beside_user`] when the window it brings is hidden at the edge where the user works in a docked one
//! (TESTEXP-032 of specs/test/test-explorer.md).

use gpui::TestAppContext;
use rustide_commands::{CommandArguments, CommandOutcome};
use rustide_user_interface::{AUTO_HIDE, CommandDispatcher, DOCK_TOOL_WINDOW, DockingService, SHOW_TOOL_WINDOW};

use crate::docking::{EXPLORER, OUTPUT, docked_tool_windows, run_for};

/// Covers TESTEXP-032: what an agent started stays where it is when it would cover the window that the person works in, also when it is hidden at the edge at
/// which that one is docked. This fails: it slides out over the window that the person works in.
#[test]
fn bring_forward_beside_user_when_it_would_slide_out_over_the_docked_window_in_use_should_change_nothing() {
    // Arrange
    let context = TestAppContext::single();
    let docking = docked_tool_windows(&context).expect("the commands are new");
    let arguments = CommandArguments::default().with("toolWindow", EXPLORER.as_str()).with("target", "edge:bottom");
    let moved = context.update(|app| CommandDispatcher::run(DOCK_TOOL_WINDOW, &arguments, app));
    let hidden = run_for(&context, AUTO_HIDE, OUTPUT);
    run_for(&context, SHOW_TOOL_WINDOW, EXPLORER);
    let state = || context.read(|app| docking.read(app).to_json());
    let before = state();
    let slid_out_before = context.read(|app| docking.read(app).slid_out());

    // Act
    let result = context.update(|app| docking.update(app, |service: &mut DockingService, inner| service.bring_forward_beside_user(OUTPUT, inner)));
    context.run_until_parked();

    // Assert
    assert_eq!((moved, hidden), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert_eq!((result, slid_out_before), (Ok(()), None));
    assert_eq!(context.read(|app| docking.read(app).active()), Some(EXPLORER));
    assert_eq!(context.read(|app| docking.read(app).slid_out()), None, "it lies over the window that the person works in");
    assert_eq!(state(), before);
}
