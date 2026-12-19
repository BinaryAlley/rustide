//! Behavior tests for what the taskbar button shows of a build (specs/build/building.md, BUILD-055), read from the state `shell.taskbar-button`, which says
//! what was last asked of the system. No taskbar is needed.

use std::cell::RefCell;

use gpui::{AnyWindowHandle, App, VisualTestContext};
use rustide_commands::CommandArguments;
use rustide_host_protocol::{BuildOutcome, ProjectBuildOutcome, SkipReason};
use rustide_user_interface::{FLOAT, StatusMessage};
use serde_json::{Value, json};

use crate::{
    build_shell::{BUILD_SOLUTION, BuildShell, CANCEL, PlayedBuild},
    stand_in_windows::{OUTPUT, add_windows},
};

/// Does something after a build has failed while the user worked in another program.
type AfterFailure = fn(&BuildShell, &mut VisualTestContext);

/// What the taskbar button shows of `shell` right now.
fn button(shell: &BuildShell) -> Value {
    shell.state("shell.taskbar-button")
}

/// The state of a button that shows nothing.
fn nothing() -> Value {
    json!({ "shows": "nothing" })
}

/// The state of a button with the moving band that has no share.
fn band() -> Value {
    json!({ "shows": "withoutShare" })
}

/// The state of a button that shows how many of `total` are `completed`, as an error if it `has_failed`.
fn share(completed: u64, total: u64, has_failed: bool) -> Value {
    json!({ "shows": "share", "completed": completed, "total": total, "hasFailed": has_failed })
}

/// Returns whether `state` is that of a button that is full and shows an error.
fn is_full_error(state: &Value) -> bool {
    let number = |name| state.get(name).and_then(Value::as_u64);
    state.get("hasFailed") == Some(&json!(true)) && number("total").is_some_and(|total| total > 0) && number("completed") == number("total")
}

/// Returns how many projects the bar in the status bar counts as ended, and of how many; `None` while there is no bar.
fn bar(shell: &BuildShell) -> Option<(u64, u64)> {
    let status_bar = shell.state("shell.status-bar");
    let shown = status_bar.get("items")?.as_array()?.iter().find_map(|item| item.get("progress"))?;
    Some((shown.get("completed")?.as_u64()?, shown.get("total")?.as_u64()?))
}

/// Lets `shell` work until `is_met` holds, and returns what the button showed meanwhile, one after the other without repetitions. The last is what it shows at
/// the first moment at which `is_met` holds.
///
/// # Errors
///
/// Returns what the button showed when it never holds.
fn shown_until(shell: &BuildShell, is_met: impl Fn(&BuildShell) -> bool) -> Result<Vec<Value>, Vec<Value>> {
    let seen: RefCell<Vec<Value>> = RefCell::default();
    let has_happened = shell.wait_until_shown(|waiting| {
        let now = button(waiting);
        if seen.borrow().last() != Some(&now) {
            seen.borrow_mut().push(now);
        }
        is_met(waiting)
    });
    if has_happened { Ok(seen.into_inner()) } else { Err(seen.into_inner()) }
}

/// Lets `shell` work until both the bar in the status bar and the button show `expected`, and returns what the button showed meanwhile. What the state says of
/// the bar can be ahead of what is drawn by a frame (BUILDBASE-030), so the button may still show what it showed before.
///
/// # Errors
///
/// Returns what the button showed when the two never show that.
fn until_both_show(shell: &BuildShell, expected: &Value) -> Result<Vec<Value>, Vec<Value>> {
    let number = |name| expected.get(name).and_then(Value::as_u64);
    let progress = number("completed").zip(number("total"));
    shown_until(shell, |waiting| bar(waiting) == progress && button(waiting) == *expected)
}

/// Starts a build of three projects of which the first has ended with `first_outcome`, and waits until the bar counts it.
///
/// # Errors
///
/// Returns what did not happen.
fn start_building(shell: &BuildShell, first_outcome: ProjectBuildOutcome) -> Result<PlayedBuild, String> {
    let mut build = shell.start_build().map_err(|error| error.to_string())?;
    build
        .send_started(3)
        .and_then(|()| build.send_project_started(1, "Shop.Core"))
        .and_then(|()| build.send_project_finished(1, "Shop.Core", first_outcome))
        .map_err(|error| error.to_string())?;
    if !shell.wait_until_shown(|waiting| bar(waiting) == Some((1, 3))) {
        return Err("the first project is not counted".to_owned());
    }
    shell.settle();
    Ok(build)
}

/// Opens the main window of `shell`, with the tool window `output` in a window of its own, and returns both. Neither is active.
///
/// # Errors
///
/// Returns what did not happen.
fn open_windows(shell: &mut BuildShell) -> Result<[VisualTestContext; 2], String> {
    add_windows(shell)?;
    let mut main = shell.open_window();
    shell.run_with(FLOAT.as_str(), &CommandArguments::default().with("toolWindow", OUTPUT.as_str()));
    let main_handle: AnyWindowHandle = main.update(|window, _| window.window_handle());
    let others: Vec<AnyWindowHandle> = shell.context.read(|app| app.windows().into_iter().filter(|handle| *handle != main_handle).collect());
    let [floating_handle] = others.as_slice() else { return Err(format!("{} windows float", others.len())) };
    let mut floating = VisualTestContext::from_window(*floating_handle, &shell.context);
    for window in [&mut main, &mut floating] {
        window.deactivate_window();
    }
    Ok([main, floating])
}

/// Makes `window` the active window, as a click on it does.
fn activate(window: &mut VisualTestContext) {
    window.update(|activated, _| activated.activate_window());
    window.run_until_parked();
}

/// Covers BUILD-055: nothing shows while a build is young and it is not known how much there is to do, then the band, and then the share for good, also while
/// nothing is heard of the build.
#[test]
fn taskbar_button_when_the_amount_is_not_known_should_show_a_band_after_a_moment_and_only_until_there_is_a_share() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");
    let before = button(&shell);

    // Act
    let mut build = shell.start_build().expect("the build starts");
    let at_start = button(&shell);
    let until_band = shown_until(&shell, |waiting| button(waiting) == band());
    build.send_started(3).expect("the engine reads");
    let with_amount = until_both_show(&shell, &share(0, 3, false));
    shell.settle();

    // Assert
    assert_eq!((before, at_start), (nothing(), nothing()));
    assert_eq!(until_band, Ok(vec![nothing(), band()]), "nothing else shows on the way");
    assert!(with_amount.as_ref().is_ok_and(|seen| !seen.contains(&nothing())), "the band stays until the share comes: {with_amount:?}");
    assert_eq!(button(&shell), share(0, 3, false), "the band does not come back");
}

/// Covers BUILD-055: files that take long to save count as work of an unknown amount too, and a build that did not start leaves nothing.
#[test]
fn taskbar_button_when_files_are_saved_first_should_show_the_band_until_one_could_not_be_saved() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");
    let (_path, saved) = shell.open_changed_document("Customer.cs");

    // Act
    shell.run(BUILD_SOLUTION);
    let at_start = button(&shell);
    let until_band = shown_until(&shell, |waiting| button(waiting) == band());
    saved.try_send(Err("the disk is full".to_owned())).expect("the document waits for it");
    let end = shell.wait_for_end();
    let at_end = button(&shell);
    shell.settle();

    // Assert
    assert_eq!((at_start, until_band), (nothing(), Ok(vec![nothing(), band()])));
    assert_eq!((end.as_str(), at_end, button(&shell)), ("notStarted", nothing(), nothing()));
}

/// Covers BUILD-055: a build that is over within the first second does not flicker in the taskbar, whatever it found to do.
#[test]
fn taskbar_button_when_a_build_ends_before_it_knows_what_to_do_should_never_show_anything() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");
    let mut build = shell.start_build().expect("the build starts");
    let at_start = button(&shell);

    // Act
    build.send_response_with(BuildOutcome::Succeeded, [0; 4], [0, 0]).expect("the engine reads");
    let seen = shown_until(&shell, |waiting| waiting.status_bar().starts_with("Build succeeded"));
    shell.settle();

    // Assert
    assert_eq!((at_start, seen), (nothing(), Ok(vec![nothing()])));
    assert_eq!(button(&shell), nothing(), "nothing comes later");
}

/// Covers BUILD-055: the button has the same share as the bar in the status bar at every moment, from the first on, and turns to the error state with the first
/// project that fails, while the share goes on growing.
#[test]
fn taskbar_button_when_projects_are_built_should_show_the_share_of_the_bar_and_an_error_from_the_first_failure_on() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");
    let outcomes = [
        (ProjectBuildOutcome::Succeeded, false),
        (ProjectBuildOutcome::UpToDate, false),
        (ProjectBuildOutcome::Failed, true),
        (ProjectBuildOutcome::Succeeded, true),
        (ProjectBuildOutcome::Skipped { reason: SkipReason::NotInConfiguration }, true),
    ];
    let mut build = shell.start_build().expect("the build starts");

    // Act
    build.send_started(6).expect("the engine reads");
    let at_first = until_both_show(&shell, &share(0, 6, false));

    // Assert
    assert!(at_first.as_ref().is_ok_and(|seen| !seen.contains(&band())), "the band is skipped when the amount is known soon: {at_first:?}");
    let mut before = share(0, 6, false);
    for (number, (outcome, has_failed)) in (1_u32..).zip(outcomes) {
        let name = format!("Project{number}");
        let expected = share(number.into(), 6, has_failed);
        build.send_project_started(number, &name).expect("the engine reads");
        build.send_project_finished(number, &name, outcome).expect("the engine reads");
        let seen = until_both_show(&shell, &expected);
        assert!(seen.as_ref().is_ok_and(|shown| shown.iter().all(|state| [&before, &expected].contains(&state))), "{name}: {seen:?}");
        before = expected;
    }
}

/// Covers BUILD-055: nothing changes while a build is being cancelled, not even the color, and once it is cancelled nothing shows, at that moment.
#[test]
fn taskbar_button_when_a_build_is_cancelled_should_keep_the_share_until_it_has_ended() {
    for (outcome, has_failed) in [(ProjectBuildOutcome::Succeeded, false), (ProjectBuildOutcome::Failed, true)] {
        // Arrange
        let shell = BuildShell::new().expect("the shell can be set up");
        let mut build = start_building(&shell, outcome).expect("the build starts");

        // Act
        shell.run(CANCEL);
        let while_cancelling = (shell.status_bar(), button(&shell));
        build.send_response(BuildOutcome::Cancelled, [1, 0, 0, 2]).expect("the engine reads");
        let until_end = shown_until(&shell, |waiting| waiting.status_bar() == "Build cancelled");
        shell.settle();

        // Assert
        assert_eq!(while_cancelling, ("Cancelling build...".to_owned(), share(1, 3, has_failed)), "failed before: {has_failed}");
        let seen = until_end.expect("the build is cancelled");
        assert_eq!(seen.last(), Some(&nothing()), "failed before: {has_failed}: {seen:?}");
        assert!(seen.iter().all(|shown| [nothing(), share(1, 3, has_failed)].contains(shown)), "failed before: {has_failed}: {seen:?}");
        assert_eq!(button(&shell), nothing(), "failed before: {has_failed}");
    }
}

/// Covers BUILD-055: a build that succeeded leaves the button at once, although the user works in another program.
#[test]
fn taskbar_button_when_a_build_has_succeeded_should_show_nothing_at_once() {
    for (counts, message_counts) in [([3, 0, 0, 0], [0, 0]), ([1, 0, 2, 0], [0, 4]), ([0, 0, 3, 0], [0, 0])] {
        // Arrange
        let mut shell = BuildShell::new().expect("the shell can be set up");
        let _windows = open_windows(&mut shell).expect("the windows open");
        let mut build = start_building(&shell, ProjectBuildOutcome::Succeeded).expect("the build starts");
        let before = button(&shell);

        // Act
        build.send_response_with(BuildOutcome::Succeeded, counts, message_counts).expect("the engine reads");
        let until_end = shown_until(&shell, |waiting| waiting.status_bar().starts_with("Build succeeded"));
        shell.settle();

        // Assert
        assert_eq!(before, share(1, 3, false), "{counts:?}");
        assert_eq!(until_end.map(|seen| seen.last().cloned()), Ok(Some(nothing())), "{counts:?}");
        assert_eq!(button(&shell), nothing(), "{counts:?}");
    }
}

/// Covers BUILD-055: who works in Rustide sees the failure there, in whichever of its windows that is, so the button shows nothing more.
#[test]
fn taskbar_button_when_a_build_fails_while_a_window_is_active_should_show_nothing_at_once() {
    for (case, index) in [("the main window", 0), ("a floating window", 1)] {
        // Arrange
        let mut shell = BuildShell::new().expect("the shell can be set up");
        let mut windows = open_windows(&mut shell).expect("the windows open");
        let mut build = start_building(&shell, ProjectBuildOutcome::Failed).expect("the build starts");
        activate(&mut windows[index]);
        let before = button(&shell);

        // Act
        build.send_response(BuildOutcome::Failed, [1, 1, 0, 1]).expect("the engine reads");
        let until_end = shown_until(&shell, |waiting| waiting.status_bar().starts_with("Build failed"));
        let has_windows = windows.map(|mut window| window.update(|active, _| active.is_window_active()));
        windows_go_inactive(&shell);

        // Assert
        assert_eq!(before, share(1, 3, true), "{case}: while the build runs the button shows it all the same");
        assert!(has_windows.contains(&true), "{case} is active: {has_windows:?}");
        assert_eq!(until_end.map(|seen| seen.last().cloned()), Ok(Some(nothing())), "{case}");
        assert_eq!(button(&shell), nothing(), "{case}: it was seen, so nothing comes when the user goes to another program");
    }
}

/// Makes every window of `shell` inactive, as going to another program does, and lets a few seconds pass.
fn windows_go_inactive(shell: &BuildShell) {
    for handle in shell.context.read(App::windows) {
        VisualTestContext::from_window(handle, &shell.context).deactivate_window();
    }
    shell.settle();
}

/// Covers BUILD-055: who works in another program sees the full button in red, however far the build came, and for as long as nothing else happens. A window
/// that becomes active, the next build and closing the solution each take it away.
#[test]
fn taskbar_button_when_a_build_fails_while_no_window_is_active_should_stay_red_until_it_is_seen_or_out_of_date() {
    let cases: [(&str, AfterFailure); 4] = [
        ("the main window becomes active", |_, main| activate(main)),
        ("a floating window becomes active", |shell, main| {
            let main_handle: AnyWindowHandle = main.update(|window, _| window.window_handle());
            let floating = shell.context.read(|app| app.windows().into_iter().find(|handle| *handle != main_handle));
            if let Some(handle) = floating {
                activate(&mut VisualTestContext::from_window(handle, &shell.context));
            }
        }),
        ("the next build starts", |shell, _| drop(shell.run(BUILD_SOLUTION))),
        ("the solution is closed", |shell, _| shell.close_solution()),
    ];
    for (case, act) in cases {
        // Arrange
        let mut shell = BuildShell::new().expect("the shell can be set up");
        let [mut main, _floating] = open_windows(&mut shell).expect("the windows open");
        let mut build = start_building(&shell, ProjectBuildOutcome::Failed).expect("the build starts");
        build.send_response(BuildOutcome::Failed, [1, 1, 0, 1]).expect("the engine reads");
        let until_end = shown_until(&shell, |waiting| waiting.status_bar().starts_with("Build failed"));
        shell.context.update(|app| StatusMessage::set(app, "Another feature says something"));
        shell.settle();
        let after_a_while = button(&shell);

        // Act
        act(&shell, &mut main);
        let is_over = shell.wait_until_shown(|waiting| button(waiting) == nothing());

        // Assert
        let at_end = until_end.ok().and_then(|seen| seen.last().cloned());
        assert!(at_end.as_ref().is_some_and(is_full_error), "{case}: at the end: {at_end:?}");
        assert_eq!(Some(&after_a_while), at_end.as_ref(), "{case}: it stays");
        assert!(is_over, "{case}: the button still shows {}", button(&shell));
    }
}

/// Covers BUILD-055 and BUILDBASE-057: a build whose process stops has failed, also before it was known how many projects there are, and the button is full
/// then too.
#[test]
fn taskbar_button_when_the_process_of_a_build_stops_should_be_full_and_red() {
    // Arrange
    let mut shell = BuildShell::new().expect("the shell can be set up");
    let _windows = open_windows(&mut shell).expect("the windows open");
    let build = shell.start_build().expect("the build starts");

    // Act
    build.process.exit();
    let end = shell.wait_for_end();
    let has_turned_red = shell.wait_until_shown(|waiting| is_full_error(&button(waiting)));

    // Assert
    assert_eq!(end, "failed");
    assert!(has_turned_red, "the button shows {}", button(&shell));
}

/// Covers BUILD-055 and BUILD-043: nothing of a build shows any more once its solution is closed, and how it ends later does not turn the button red.
#[test]
fn taskbar_button_when_the_solution_is_closed_during_a_build_should_show_nothing_from_then_on() {
    // Arrange
    let mut shell = BuildShell::new().expect("the shell can be set up");
    let _windows = open_windows(&mut shell).expect("the windows open");
    let mut build = start_building(&shell, ProjectBuildOutcome::Failed).expect("the build starts");
    let before = button(&shell);

    // Act
    shell.close_solution();
    let after_closing = button(&shell);
    // Whether the engine still reads what the stopped build says is up to it.
    drop(build.send_response(BuildOutcome::Failed, [1, 1, 0, 1]));
    let has_ended = build.process.wait_until_closed();
    shell.settle();

    // Assert
    assert_eq!((before, after_closing), (share(1, 3, true), nothing()));
    assert!(has_ended, "the process of the closed solution was not ended");
    assert_eq!(button(&shell), nothing());
}
