//! Behavior tests for the windows that a build brings forward (specs/build/building.md, BUILD-050 to BUILD-052, and BUILDBASE-004), with stand-ins for the
//! Output window and the Error List. Every other test of this crate runs without those windows, which shows that building works without them.

use std::io;

use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_host_protocol::BuildOutcome;
use rustide_user_interface::{
    AUTO_HIDE, CLOSE_TOOL_WINDOW, CommandDispatcher, DOCK_TOOL_WINDOW, FLOAT, RUN_PROGRAMS, SHOW_TOOL_WINDOW, Setting, SettingsRegistry, SolutionBuilds,
    ToolWindowId,
    fixtures::{switch_agent_permissions_on, switch_mcp},
};
use serde_json::{Value, json};

use crate::{
    build_shell::{BUILD_SOLUTION, BuildShell, CANCEL, PlayedBuild},
    stand_in_windows::{ERROR_LIST, EXPLORER, OUTPUT, add_windows, is_in_sight, window_in_use},
};

/// The setting that shows the Output window when a build starts (OPTPROJ-001).
const SHOW_OUTPUT: &str = "build.show-output-window-on-start";

/// The setting that shows the Error List when a build fails (OPTPROJ-001).
const SHOW_ERROR_LIST: &str = "build.show-error-list-on-failure";

/// Where a window is before a build brings it forward.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    /// Behind another tab of its group.
    Behind,
    /// Closed, after it was docked.
    Closed,
    /// Closed, after it floated in a window of its own.
    ClosedWhileFloating,
}

/// Runs the docking command `command` for the tool window `id`.
fn run_for(shell: &BuildShell, command: &'static str, id: ToolWindowId) {
    shell.run_with(command, &CommandArguments::default().with("toolWindow", id.as_str()));
}

/// Brings `id` to `place`, and the user back to the explorer.
fn put(shell: &BuildShell, id: ToolWindowId, place: Place) {
    let other = if id == OUTPUT { ERROR_LIST } else { OUTPUT };
    match place {
        Place::Behind => run_for(shell, SHOW_TOOL_WINDOW.as_str(), other),
        Place::Closed => run_for(shell, CLOSE_TOOL_WINDOW.as_str(), id),
        Place::ClosedWhileFloating => {
            run_for(shell, FLOAT.as_str(), id);
            run_for(shell, CLOSE_TOOL_WINDOW.as_str(), id);
        }
    }
    run_for(shell, SHOW_TOOL_WINDOW.as_str(), EXPLORER);
}

/// Returns the number of the group that holds `id`, and whether it floats: where the window is, or was when it was closed.
fn place_of(shell: &BuildShell, id: ToolWindowId) -> (Option<u32>, bool) {
    shell.context.read(|app| {
        let layout = shell.docking.read(app).layout();
        (layout.group_of(id).map(|group| group.id.0), layout.is_floating(id))
    })
}

/// Gives the setting `name` the value `value`, as the user chose it.
fn choose(shell: &BuildShell, name: &'static str, value: bool) {
    let setting = Setting { name, default: Value::Null, description: "The test's own view of it." };
    shell.context.update(|app| SettingsRegistry::set(app, &setting, json!(value)));
}

/// Returns a shell with a solution and the windows, as [`add_windows`] places them.
///
/// # Errors
///
/// Returns why it could not be set up.
fn shell_with_windows() -> Result<BuildShell, String> {
    let shell = BuildShell::new()?;
    add_windows(&shell)?;
    Ok(shell)
}

/// Covers BUILD-050, BUILD-052 and BUILDBASE-004: the Output window comes to the front of its group where it is or last was, and the user stays where they
/// work.
#[test]
fn build_solution_when_the_output_window_is_out_of_sight_should_bring_it_forward_without_the_focus() {
    for place in [Place::Behind, Place::Closed, Place::ClosedWhileFloating] {
        // Arrange
        let shell = shell_with_windows().expect("the shell can be set up");
        put(&shell, OUTPUT, place);
        let (place_before, was_in_sight) = (place_of(&shell, OUTPUT), is_in_sight(&shell, OUTPUT));

        // Act
        let _build = shell.start_build().expect("the build starts");

        // Assert
        assert!(!was_in_sight, "{place:?}");
        assert!(shell.wait_until_shown(|waiting| is_in_sight(waiting, OUTPUT)), "{place:?}: the window was not shown");
        shell.settle();
        assert_eq!(place_of(&shell, OUTPUT), place_before, "{place:?}");
        assert_eq!(window_in_use(&shell), Some(EXPLORER), "{place:?}");
    }
}

/// Covers BUILD-051, BUILD-052 and BUILDBASE-004.
#[test]
fn build_when_it_fails_should_bring_the_error_list_forward_without_the_focus() {
    for place in [Place::Behind, Place::Closed, Place::ClosedWhileFloating] {
        // Arrange
        let shell = shell_with_windows().expect("the shell can be set up");
        put(&shell, ERROR_LIST, place);
        let place_before = place_of(&shell, ERROR_LIST);
        let mut build = shell.start_build().expect("the build starts");

        // Act
        build.send_response(BuildOutcome::Failed, [1, 1, 0, 0]).expect("the engine reads");

        // Assert
        assert_eq!(shell.wait_for_end(), "failed");
        assert!(shell.wait_until_shown(|waiting| is_in_sight(waiting, ERROR_LIST)), "{place:?}: the window was not shown");
        shell.settle();
        assert_eq!(place_of(&shell, ERROR_LIST), place_before, "{place:?}");
        assert_eq!(window_in_use(&shell), Some(EXPLORER), "{place:?}");
    }
}

/// Covers BUILD-052: both windows are tabs of one group here, so each of them covers the other when it comes forward. The focus goes on from the one that was
/// in use, because nobody can work in a window that cannot be seen.
#[test]
fn build_when_the_window_in_use_is_covered_should_move_the_focus_to_the_one_shown() {
    // Arrange
    let shell = shell_with_windows().expect("the shell can be set up");
    run_for(&shell, SHOW_TOOL_WINDOW.as_str(), ERROR_LIST);

    // Act
    let mut build = shell.start_build().expect("the build starts");
    let after_start = shell.wait_until_shown(|waiting| window_in_use(waiting) == Some(OUTPUT));
    build.send_response(BuildOutcome::Failed, [0, 1, 0, 0]).expect("the engine reads");
    shell.wait_for_end();
    let after_failure = shell.wait_until_shown(|waiting| window_in_use(waiting) == Some(ERROR_LIST));

    // Assert
    assert_eq!((after_start, after_failure), (true, true), "in use: {:?}", window_in_use(&shell));
}

/// Starts a build as the first step of a run of tests that `origin` started, and returns it as the host sees it. The user has MCP and Run Programs on from
/// then on, because an agent's build is asked again right before its process starts (MCPOPTIONS-066).
///
/// # Errors
///
/// Returns what did not happen.
fn start_build_of_run(shell: &BuildShell, origin: CommandOrigin) -> io::Result<PlayedBuild> {
    let outcome = shell.context.update(|app| {
        switch_mcp(app, true);
        switch_agent_permissions_on(app, &[RUN_PROGRAMS.name]);
        CommandDispatcher::run_for(app, origin, |origin_app| {
            SolutionBuilds::as_step(origin_app, |step_app| CommandDispatcher::run(CommandId::new(BUILD_SOLUTION), &CommandArguments::default(), step_app))
        })
    });
    shell.context.run_until_parked();
    match outcome {
        CommandOutcome::Started { .. } => shell.take_started_build(),
        other @ (CommandOutcome::Completed
        | CommandOutcome::Failed { .. }
        | CommandOutcome::Asked { .. }
        | CommandOutcome::NotImplemented { .. }
        | CommandOutcome::Unknown) => Err(io::Error::other(format!("the build did not start: {other:?}"))),
    }
}

/// Returns the name of the output that the Output window shows.
fn chosen_output(shell: &BuildShell) -> Value {
    shell.state("output.text").get("selected").cloned().unwrap_or_default()
}

/// Covers TESTEXP-032 of specs/test/test-explorer.md with BUILD-050: the build that a run of tests begins with chooses its output and shows no window, whoever
/// started the run. When it fails, the Error List comes forward, with the focus when a person started the run and without it when an agent did. The build
/// after it, which somebody starts by itself, shows the Output window again.
#[test]
fn build_when_it_is_a_step_of_a_test_run_should_show_only_the_error_list_and_only_when_it_fails() {
    let agent = CommandOrigin::Agent(None);
    let cases = [
        (CommandOrigin::User, BuildOutcome::Failed, true, ERROR_LIST),
        (CommandOrigin::User, BuildOutcome::Succeeded, false, EXPLORER),
        (CommandOrigin::User, BuildOutcome::Cancelled, false, EXPLORER),
        (agent, BuildOutcome::Failed, true, EXPLORER),
        (agent, BuildOutcome::Succeeded, false, EXPLORER),
    ];
    for (origin, outcome, shows_error_list, in_use_at_the_end) in cases {
        // Arrange
        let shell = shell_with_windows().expect("the shell can be set up");
        for id in [OUTPUT, ERROR_LIST] {
            run_for(&shell, CLOSE_TOOL_WINDOW.as_str(), id);
        }
        let in_sight = || [OUTPUT, ERROR_LIST].map(|id| is_in_sight(&shell, id));

        // Act
        let mut build = start_build_of_run(&shell, origin).expect("the build starts");
        shell.settle();
        let while_running = (in_sight(), window_in_use(&shell), chosen_output(&shell));
        build.send_response(outcome, [0, 1, 0, 0]).expect("the engine reads");
        shell.wait_for_end();
        shell.settle();
        let at_the_end = (in_sight(), window_in_use(&shell));
        run_for(&shell, SHOW_TOOL_WINDOW.as_str(), EXPLORER);
        let _next = shell.start_build().expect("the next build starts");
        let is_output_shown_next = shell.wait_until_shown(|waiting| is_in_sight(waiting, OUTPUT));

        // Assert
        let case = format!("{origin:?}, {outcome:?}");
        assert_eq!(while_running, ([false, false], Some(EXPLORER), json!("Build")), "{case}");
        assert_eq!(at_the_end, ([false, shows_error_list], Some(in_use_at_the_end)), "{case}");
        assert!(is_output_shown_next, "{case}: a build by itself shows the Output window");
    }
}

/// Covers TESTEXP-032: when the window that the person works in is a tab of the same group, the Error List comes in front of it after the failed build of
/// their own run, and stays behind it after that of an agent's run. Nothing comes forward at all while the setting is off.
#[test]
fn build_when_the_build_of_a_test_run_fails_should_cover_the_window_in_use_only_for_the_person_who_ran_the_tests() {
    let cases = [
        ("a person's run", CommandOrigin::User, true, [true, false], ERROR_LIST),
        ("an agent's run", CommandOrigin::Agent(None), true, [false, true], EXPLORER),
        ("a person's run with the setting off", CommandOrigin::User, false, [false, true], EXPLORER),
    ];
    for (case, origin, is_setting_on, expected, in_use_at_the_end) in cases {
        // Arrange
        let shell = shell_with_windows().expect("the shell can be set up");
        choose(&shell, SHOW_ERROR_LIST, is_setting_on);
        let group = place_of(&shell, ERROR_LIST).0.expect("the Error List has a group");
        let arguments = CommandArguments::default().with("toolWindow", EXPLORER.as_str()).with("target", format!("group:{group}:center"));
        shell.run_with(DOCK_TOOL_WINDOW.as_str(), &arguments);
        run_for(&shell, SHOW_TOOL_WINDOW.as_str(), EXPLORER);

        // Act
        let mut build = start_build_of_run(&shell, origin).expect("the build starts");
        build.send_response(BuildOutcome::Failed, [0, 1, 0, 0]).expect("the engine reads");
        let ended_as = shell.wait_for_end();
        shell.settle();

        // Assert
        assert_eq!(ended_as, "failed", "{case}");
        assert_eq!([ERROR_LIST, EXPLORER].map(|id| is_in_sight(&shell, id)), expected, "{case}");
        assert_eq!(window_in_use(&shell), Some(in_use_at_the_end), "{case}");
    }
}

/// Covers BUILD-051 with BUILDBASE-057: a build whose process ends unexpectedly has failed too, and its reason stands in the Error List.
#[test]
fn build_when_its_process_stops_should_bring_the_error_list_forward() {
    // Arrange
    let shell = shell_with_windows().expect("the shell can be set up");
    put(&shell, ERROR_LIST, Place::Closed);
    let build = shell.start_build().expect("the build starts");

    // Act
    build.process.exit();

    // Assert
    assert_eq!(shell.wait_for_end(), "failed");
    assert!(shell.wait_until_shown(|waiting| is_in_sight(waiting, ERROR_LIST)), "the window was not shown");
}

/// Covers BUILD-051: after success, with warnings too, and after cancelling no window is shown, so the Output window stays in front.
#[test]
fn build_when_it_does_not_fail_should_leave_the_windows_alone() {
    for (outcome, counts) in [(BuildOutcome::Succeeded, [2, 0, 0, 0]), (BuildOutcome::Cancelled, [1, 0, 0, 1])] {
        // Arrange
        let shell = shell_with_windows().expect("the shell can be set up");
        let mut build = shell.start_build().expect("the build starts");
        let was_shown = shell.wait_until_shown(|waiting| is_in_sight(waiting, OUTPUT));
        if outcome == BuildOutcome::Cancelled {
            shell.run(CANCEL);
        }

        // Act
        build.send_response_with(outcome, counts, [0, 4]).expect("the engine reads");
        shell.wait_for_end();
        shell.settle();

        // Assert
        assert!(was_shown, "{outcome:?}");
        assert_eq!((is_in_sight(&shell, OUTPUT), is_in_sight(&shell, ERROR_LIST)), (true, false), "{outcome:?}");
    }
}

/// Returns the auto-hidden window that is slid out, after checking that both windows of building are still auto-hidden.
fn slid_out_while_hidden(shell: &BuildShell) -> Option<ToolWindowId> {
    shell.context.read(|app| {
        let service = shell.docking.read(app);
        assert!([OUTPUT, ERROR_LIST].iter().all(|id| service.layout().is_auto_hidden(*id)), "a window is no longer auto-hidden");
        service.slid_out()
    })
}

/// Covers BUILD-050, BUILD-051, BUILDBASE-004 and OPTPROJ-001: an auto-hidden Output window slides out when the build starts and stays out after its end,
/// unless the build failed and the Error List takes its place. Each does so only while its setting is on, and neither takes the focus.
#[test]
fn build_when_the_windows_are_auto_hidden_should_slide_out_the_ones_that_the_settings_name() {
    let cases = [
        (true, true, BuildOutcome::Failed, Some(OUTPUT), Some(ERROR_LIST)),
        (true, true, BuildOutcome::Succeeded, Some(OUTPUT), Some(OUTPUT)),
        (true, false, BuildOutcome::Failed, Some(OUTPUT), Some(OUTPUT)),
        (false, true, BuildOutcome::Failed, None, Some(ERROR_LIST)),
        (false, false, BuildOutcome::Failed, None, None),
    ];
    for (shows_output, shows_error_list, outcome, while_running, at_the_end) in cases {
        // Arrange
        let shell = shell_with_windows().expect("the shell can be set up");
        choose(&shell, SHOW_OUTPUT, shows_output);
        choose(&shell, SHOW_ERROR_LIST, shows_error_list);
        run_for(&shell, AUTO_HIDE.as_str(), OUTPUT);
        let before = slid_out_while_hidden(&shell);

        // Act
        let mut build = shell.start_build().expect("the build starts");
        shell.wait_until_shown(|waiting| slid_out_while_hidden(waiting) == while_running);
        shell.settle();
        let out_while_running = slid_out_while_hidden(&shell);
        build.send_response(outcome, [0, 1, 0, 0]).expect("the engine reads");
        shell.wait_for_end();
        shell.wait_until_shown(|waiting| slid_out_while_hidden(waiting) == at_the_end);
        shell.settle();

        // Assert
        let case = format!("output: {shows_output}, error list: {shows_error_list}, {outcome:?}");
        assert_eq!((before, out_while_running, slid_out_while_hidden(&shell)), (None, while_running, at_the_end), "{case}");
        assert_eq!(window_in_use(&shell), Some(EXPLORER), "{case}");
    }
}

/// Covers BUILD-052: only one auto-hidden window can be out at a time, so the focus goes on from the one that was in use to the one that takes its place.
#[test]
fn build_when_the_window_in_use_is_slid_out_should_move_the_focus_to_the_one_that_takes_its_place() {
    // Arrange
    let shell = shell_with_windows().expect("the shell can be set up");
    for id in [EXPLORER, OUTPUT] {
        run_for(&shell, AUTO_HIDE.as_str(), id);
    }
    run_for(&shell, SHOW_TOOL_WINDOW.as_str(), EXPLORER);
    let state = |shown: &BuildShell| (slid_out_while_hidden(shown), window_in_use(shown));
    let before = state(&shell);

    // Act
    let mut build = shell.start_build().expect("the build starts");
    let after_start = shell.wait_until_shown(|waiting| state(waiting) == (Some(OUTPUT), Some(OUTPUT)));
    build.send_response(BuildOutcome::Failed, [0, 1, 0, 0]).expect("the engine reads");
    shell.wait_for_end();
    let after_failure = shell.wait_until_shown(|waiting| state(waiting) == (Some(ERROR_LIST), Some(ERROR_LIST)));

    // Assert
    assert_eq!(before, (Some(EXPLORER), Some(EXPLORER)));
    assert_eq!((after_start, after_failure), (true, true), "out and in use: {:?}", state(&shell));
}

/// Covers BUILD-051 and BUILD-052: the Output window that is out slides in when the docked Error List at the same edge is shown, so that the errors can be
/// seen. The focus goes on to the list from the Output window, and from a window that the list covers; a user who works at another edge keeps it.
#[test]
fn build_when_it_fails_with_the_error_list_docked_under_the_output_window_should_slide_that_in() {
    for (case, user_in, is_beside_the_list, in_use_at_the_end) in [
        ("in the Output window", OUTPUT, false, ERROR_LIST),
        ("in a window at another edge", EXPLORER, false, EXPLORER),
        ("in a tab in front of the list", EXPLORER, true, ERROR_LIST),
    ] {
        // Arrange
        let shell = shell_with_windows().expect("the shell can be set up");
        let dock = |id: ToolWindowId, target: &str| {
            shell.run_with(DOCK_TOOL_WINDOW.as_str(), &CommandArguments::default().with("toolWindow", id.as_str()).with("target", target))
        };
        dock(OUTPUT, "edge:bottom");
        if is_beside_the_list {
            let group = place_of(&shell, ERROR_LIST).0.expect("the Error List has a group");
            dock(EXPLORER, &format!("group:{group}:center"));
        }
        run_for(&shell, AUTO_HIDE.as_str(), OUTPUT);
        run_for(&shell, SHOW_TOOL_WINDOW.as_str(), user_in);
        let out_and_in_use = |shown: &BuildShell| (shown.context.read(|app| shown.docking.read(app).slid_out()), window_in_use(shown));

        // Act
        let mut build = shell.start_build().expect("the build starts");
        shell.wait_until_shown(|waiting| is_in_sight(waiting, OUTPUT));
        shell.settle();
        let while_running = out_and_in_use(&shell);
        build.send_response(BuildOutcome::Failed, [0, 1, 0, 0]).expect("the engine reads");
        shell.wait_for_end();
        shell.wait_until_shown(|waiting| is_in_sight(waiting, ERROR_LIST) && !is_in_sight(waiting, OUTPUT));
        shell.settle();

        // Assert
        assert_eq!(while_running, (Some(OUTPUT), Some(user_in)), "{case}: while it runs");
        assert_eq!(out_and_in_use(&shell), (None, Some(in_use_at_the_end)), "{case}: after it failed");
        assert!(is_in_sight(&shell, ERROR_LIST), "{case}: the list is not shown");
    }
}

/// Covers BUILD-021 and BUILD-050: a build that does not start, because a file cannot be saved, shows no window, neither before nor after that is known.
#[test]
fn build_solution_when_a_file_cannot_be_saved_should_show_no_window() {
    // Arrange
    let shell = shell_with_windows().expect("the shell can be set up");
    for id in [OUTPUT, ERROR_LIST] {
        run_for(&shell, CLOSE_TOOL_WINDOW.as_str(), id);
    }
    let in_sight = || [OUTPUT, ERROR_LIST].map(|id| is_in_sight(&shell, id));
    let (_path, saved) = shell.open_changed_document("Customer.cs");

    // Act
    shell.run(BUILD_SOLUTION);
    let while_saving = in_sight();
    saved.try_send(Err("the disk is full".to_owned())).expect("the document waits");
    shell.settle();

    // Assert
    assert_eq!(shell.current()["state"], json!("notStarted"));
    assert_eq!((while_saving, in_sight()), ([false; 2], [false; 2]));
}

/// Covers BUILD-043 and BUILD-051: nothing of a build is shown any more once its solution is closed, so it brings no window forward when it ends.
#[test]
fn close_when_a_build_runs_should_keep_its_failure_from_showing_the_error_list() {
    // Arrange
    let shell = shell_with_windows().expect("the shell can be set up");
    let mut build = shell.start_build().expect("the build starts");
    let was_shown = shell.wait_until_shown(|waiting| is_in_sight(waiting, OUTPUT));

    // Act
    shell.close_solution();
    // Whether the engine still reads what the stopped build says is up to it.
    drop(build.send_response(BuildOutcome::Failed, [0, 1, 0, 0]));
    let has_ended = build.process.wait_until_closed();
    shell.settle();

    // Assert
    assert_eq!((was_shown, has_ended, is_in_sight(&shell, ERROR_LIST)), (true, true, false));
}

/// Covers BUILD-050, BUILD-051, OPTIONS-079 and OPTPROJ-001: both settings are registered.
#[test]
fn register_build_when_called_should_register_the_settings_of_the_windows() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");

    // Act
    let settings = shell.context.read(SettingsRegistry::settings);

    // Assert
    for name in [SHOW_OUTPUT, SHOW_ERROR_LIST] {
        let description = settings.iter().find(|(registered, _)| *registered == name).map(|(_, description)| *description);
        assert!(description.is_some_and(|text| !text.is_empty()), "{name} is not registered with a description: {settings:?}");
    }
}

/// Covers BUILD-050, BUILD-051, OPTIONS-079 and OPTPROJ-001: each setting decides about its window only, and a change counts for the next build. That both are
/// on by default is what the other tests show.
#[test]
fn build_when_a_setting_is_off_should_not_bring_that_window_forward() {
    // Arrange
    let shell = shell_with_windows().expect("the shell can be set up");

    for (shows_output, shows_error_list) in [(false, false), (true, false), (false, true), (true, true)] {
        choose(&shell, SHOW_OUTPUT, shows_output);
        choose(&shell, SHOW_ERROR_LIST, shows_error_list);
        for id in [OUTPUT, ERROR_LIST] {
            run_for(&shell, CLOSE_TOOL_WINDOW.as_str(), id);
        }

        // Act
        let mut build = shell.start_build().expect("the build starts");
        shell.wait_until_shown(|waiting| is_in_sight(waiting, OUTPUT) || !shows_output);
        shell.settle();
        let while_running = [OUTPUT, ERROR_LIST].map(|id| is_in_sight(&shell, id));
        build.send_response(BuildOutcome::Failed, [0, 1, 0, 0]).expect("the engine reads");
        shell.wait_for_end();
        shell.wait_until_shown(|waiting| is_in_sight(waiting, ERROR_LIST) || !shows_error_list);
        shell.settle();

        // Assert
        let case = format!("output: {shows_output}, error list: {shows_error_list}");
        assert_eq!(while_running, [shows_output, false], "{case}");
        // The Error List comes in front of the Output window, which is therefore in sight only when it alone was shown.
        let expected = [shows_output && !shows_error_list, shows_error_list];
        assert_eq!([OUTPUT, ERROR_LIST].map(|id| is_in_sight(&shell, id)), expected, "{case}");
    }
}
