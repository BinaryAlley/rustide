//! Behavior tests for what the status bar shows of a build (specs/build/building.md, BUILD-021, BUILD-041, BUILD-053, BUILD-054 and BUILD-073), read as
//! automation reads it and drawn in a headless main window.

use std::{cell::Cell, rc::Rc};

use async_channel::Sender;
use gpui::{App, Bounds, Modifiers, Pixels, VisualTestContext, px, size};
use rustide_commands::CommandArguments;
use rustide_host_protocol::{BuildOutcome, ProjectBuildOutcome, SkipReason};
use rustide_user_interface::{GroupPlace, SHOW_TOOL_WINDOW, StatusBarGroup, StatusBarItem, StatusBarSide, StatusMessage, register_status_bar_group};
use serde_json::{Value, json};

use crate::{
    build_shell::{BUILD_SOLUTION, BuildShell, CANCEL, PlayedBuild},
    stand_in_windows::{ERROR_LIST, EXPLORER, OUTPUT, add_windows, window_in_use},
};

/// What the text says from the moment a build is asked for until its first project starts.
const STARTING: &str = "Build started...";

/// What another feature says in the status bar.
const OTHER_MESSAGE: &str = "Another feature says something";

/// The item of another feature, which is as important as one that informs all the time can be.
const OTHER_ITEM: &str = "test.branch";

/// Ends a build whose files are still being saved; it gets what says how saving ended.
type EndWhileSaving = fn(&BuildShell, &Sender<Result<(), String>>);

/// Returns the items of the status bar.
fn items(shell: &BuildShell) -> Vec<Value> {
    shell.state("shell.status-bar").get("items").and_then(Value::as_array).cloned().unwrap_or_default()
}

/// Returns how many projects the progress bar counts as ended, and of how many; `None` while there is no progress bar.
fn progress(shell: &BuildShell) -> Option<(u64, u64)> {
    let items = items(shell);
    let shown = items.iter().find_map(|item| item.get("progress"))?;
    Some((shown.get("completed")?.as_u64()?, shown.get("total")?.as_u64()?))
}

/// Returns whether the cross that cancels can be clicked; `None` while there is no cross.
fn cross(shell: &BuildShell) -> Option<bool> {
    items(shell).iter().find(|item| item.get("command") == Some(&json!(CANCEL)))?.get("isEnabled")?.as_bool()
}

/// Returns the command that a click on the text runs.
fn command_of_text(shell: &BuildShell) -> Value {
    shell.state("shell.status-bar").get("command").cloned().unwrap_or_default()
}

/// Returns the text of the status bar without its running time, and that time in seconds; `None` when the text has no time of the form `(0:41)` before the name
/// of the project.
fn text_and_seconds(shell: &BuildShell) -> Option<(String, u32)> {
    let status = shell.status_bar();
    let (counts, (time, name)) = status.split_once(" (").and_then(|(counts, rest)| Some((counts, rest.split_once("): ")?)))?;
    let (minutes, seconds) = time.split_once(':').filter(|(_, seconds)| seconds.len() == 2)?;
    Some((format!("{counts}: {name}"), minutes.parse::<u32>().ok()? * 60 + seconds.parse::<u32>().ok().filter(|count| *count < 60)?))
}

/// Waits until the text of the status bar is `expected` with a running time before the name of the project, and returns whether that happened.
fn wait_for_text(shell: &BuildShell, expected: &str) -> bool {
    shell.wait_until_shown(|waiting| text_and_seconds(waiting).is_some_and(|(text, _)| text == expected))
}

/// Starts a build of three projects, of which the first is being built, and waits until the status bar says so.
///
/// # Errors
///
/// Returns what did not happen.
fn start_building(shell: &BuildShell) -> Result<PlayedBuild, String> {
    let mut build = shell.start_build().map_err(|error| error.to_string())?;
    build.send_started(3).and_then(|()| build.send_project_started(1, "Shop.Core")).map_err(|error| error.to_string())?;
    let is_shown = wait_for_text(shell, "Building 1 of 3: Shop.Core");
    if is_shown { Ok(build) } else { Err(format!("the status bar says: {}", shell.status_bar())) }
}

/// Lets `window` draw what changed, and returns where the elements with the debug selectors `selectors` are drawn.
pub(crate) fn draw_and_find<const COUNT: usize>(window: &mut VisualTestContext, selectors: [&'static str; COUNT]) -> [Option<Bounds<Pixels>>; COUNT] {
    window.run_until_parked();
    selectors.map(|selector| window.debug_bounds(selector))
}

/// Lets `window` draw everything anew, and returns the places in the status bar that a build must not move, in pixels from the left edge of the window: where
/// the text, the progress bar and the cross begin, where the item of the branch ends, which itself changes its width, and where that of the repository begins.
/// `None` stands for what is not drawn.
fn fixed_places(window: &mut VisualTestContext) -> [Option<Pixels>; 5] {
    window.update(|drawn, _| drawn.refresh());
    let selectors = [
        "status-bar-message",
        "build.progress-status-bar-item",
        "build.cancel-status-bar-item",
        "test.branch-status-bar-item",
        "test.repository-status-bar-item",
    ];
    let [text, bar, cross, branch, repository] = draw_and_find(window, selectors);
    let left = |bounds: Option<Bounds<Pixels>>| bounds.map(|drawn| drawn.left());
    [left(text), left(bar), left(cross), branch.map(|drawn| drawn.right()), left(repository)]
}

/// Clicks the middle of the element with the debug selector `selector`; nothing happens when it is not drawn.
fn click(window: &mut VisualTestContext, selector: &'static str) {
    if let [Some(bounds)] = draw_and_find(window, [selector]) {
        window.simulate_click(bounds.center(), Modifiers::none());
        window.run_until_parked();
    }
}

/// Covers BUILD-053, BUILD-054 and BUILD-073: the text says which project is worked on, counting every project that has ended however it ended, and the
/// progress bar is filled by their share. Both are there from the moment the command has run.
#[test]
fn status_bar_when_a_build_runs_should_say_how_far_it_is() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");
    let before = (progress(&shell), cross(&shell));
    let not_chosen = ProjectBuildOutcome::Skipped { reason: SkipReason::NotInConfiguration };
    let projects = [
        ("Shop.Core", ProjectBuildOutcome::Succeeded),
        ("Shop.Tests", ProjectBuildOutcome::UpToDate),
        ("Shop.Old", not_chosen),
        ("Shop.Web", ProjectBuildOutcome::Failed),
    ];

    // Act
    let mut build = shell.start_build().expect("the build starts");

    // Assert
    assert_eq!(before, (None, None), "nothing is shown without a build");
    assert_eq!((shell.status_bar().as_str(), command_of_text(&shell)), (STARTING, json!("view.output")));
    assert_eq!((progress(&shell).map(|(completed, _)| completed), cross(&shell)), (Some(0), Some(true)));
    build.send_started(12).expect("the engine reads");
    assert!(shell.wait_until_shown(|waiting| progress(waiting) == Some((0, 12))), "the number of projects is not shown: {:?}", progress(&shell));
    assert_eq!(shell.status_bar(), STARTING, "no project has started yet");
    for (number, (name, outcome)) in (1_u32..).zip(projects) {
        build.send_project_started(number, name).expect("the engine reads");
        let expected = format!("Building {number} of 12: {name}");
        assert!(wait_for_text(&shell, &expected), "expected {expected}, not {}", shell.status_bar());
        assert_eq!((progress(&shell), cross(&shell)), (Some((u64::from(number) - 1, 12)), Some(true)), "{name}");
        assert_eq!(command_of_text(&shell), json!("view.output"), "{name}");
        build.send_project_finished(number, name, outcome).expect("the engine reads");
        let is_counted = shell.wait_until_shown(|waiting| progress(waiting) == Some((u64::from(number), 12)));
        assert!(is_counted, "{name} is not counted: {:?}", progress(&shell));
    }
}

/// Covers BUILD-053, BUILD-054 and MAINWIN-046 to MAINWIN-048: from the moment a build is asked for until it has ended, the progress bar and the cross stay
/// where they are, whatever the text says and however wide the items of Git get. The text and those items stay where they are too, also when the build begins
/// and ends.
#[test]
fn status_bar_when_a_whole_build_runs_should_move_nothing() {
    let long_name = "Shop.Infrastructure.Persistence.Of.Orders.And.Customers.In.Several.Databases.IntegrationTests";
    // In a narrow window the gap after the cross is so small that a wider item would have to push it.
    for (width, first_branch, next_branch) in [(1_600.0, "main", "release"), (700.0, "release", "main")] {
        // Arrange
        let mut shell = BuildShell::new().expect("the shell can be set up");
        let branch = Rc::new(Cell::new(first_branch));
        let shown_branch = Rc::clone(&branch);
        let git_items = move |_: &App| {
            let shown = StatusBarItem::new(shown_branch.get()).with_id("test.branch").with_priority(40);
            vec![shown, StatusBarItem::new("Shop").with_id("test.repository").with_priority(30)]
        };
        let git = StatusBarGroup { id: "test.git", side: StatusBarSide::Right, place: GroupPlace::new(100), items: Rc::new(git_items) };
        shell.context.update(|app| register_status_bar_group(app, git)).expect("the id is new");
        let mut window = shell.open_window();
        window.simulate_resize(size(px(width), px(600.0)));
        let idle = fixed_places(&mut window);

        // Act
        let mut build = shell.start_build().expect("the build starts");
        let mut moments = vec![(shell.status_bar(), fixed_places(&mut window))];
        build.send_started(12).expect("the engine reads");
        for (number, name) in (1_u32..=10).zip(["Web", long_name].into_iter().cycle()) {
            build.send_project_started(number, name).expect("the engine reads");
            let expected = format!("Building {number} of 12: {name}");
            assert!(wait_for_text(&shell, &expected), "{width} px wide: expected {expected}, not {}", shell.status_bar());
            branch.set(if number % 3 == 0 { first_branch } else { next_branch });
            moments.push((shell.status_bar(), fixed_places(&mut window)));
            build.send_project_finished(number, name, ProjectBuildOutcome::Succeeded).expect("the engine reads");
            let is_counted = shell.wait_until_shown(|waiting| progress(waiting) == Some((u64::from(number), 12)));
            assert!(is_counted, "{width} px wide: {name} is not counted: {:?}", progress(&shell));
            moments.push((shell.status_bar(), fixed_places(&mut window)));
        }
        shell.context.update(|app| StatusMessage::set(app, OTHER_MESSAGE));
        moments.push((OTHER_MESSAGE.to_owned(), fixed_places(&mut window)));
        shell.run(CANCEL);
        moments.push((shell.status_bar(), fixed_places(&mut window)));
        build.send_response(BuildOutcome::Cancelled, [10, 0, 0, 2]).expect("the engine reads");
        shell.wait_for_end();
        let has_ended = shell.wait_until_shown(|waiting| waiting.status_bar() == "Build cancelled");
        let ended = fixed_places(&mut window);

        // Assert
        let [text, no_bar, no_cross, branch_end, repository] = idle;
        let [_, bar, cross, ..] = moments[0].1;
        assert_eq!((no_bar, no_cross), (None, None), "{width} px wide: nothing runs at first");
        assert!(idle.iter().flatten().count() == 3 && bar.is_some() && cross.is_some(), "{width} px wide: something is not drawn: {idle:?} {moments:?}");
        for (status, places) in moments {
            assert_eq!(places, [text, bar, cross, branch_end, repository], "{width} px wide: while the status bar says: {status}");
        }
        assert!(has_ended, "{width} px wide: the status bar says: {}", shell.status_bar());
        assert_eq!(ended, idle, "{width} px wide: after the build");
    }
}

/// Covers BUILD-053: with several projects at the same time the text names the one that started last, whichever ends first.
#[test]
fn status_bar_when_projects_are_built_at_the_same_time_should_name_the_one_that_started_last() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");
    let mut build = start_building(&shell).expect("the build starts");

    // Act
    build.send_project_started(3, "Shop.Web").expect("the engine reads");
    let while_both_run = wait_for_text(&shell, "Building 1 of 3: Shop.Web");
    build.send_project_finished(3, "Shop.Web", ProjectBuildOutcome::Succeeded).expect("the engine reads");
    let after_one_ended = wait_for_text(&shell, "Building 2 of 3: Shop.Web");

    // Assert
    assert_eq!((while_both_run, after_one_ended), (true, true), "the status bar says: {}", shell.status_bar());
}

/// Covers BUILD-053: the first number is never more than the second, also after the last project has ended and while the build still goes on.
#[test]
fn status_bar_when_every_project_has_ended_should_not_count_one_more() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");
    let mut build = start_building(&shell).expect("the build starts");

    // Act
    for (number, name) in [(1, "Shop.Core"), (2, "Shop.Tests"), (3, "Shop.Web")] {
        build.send_project_finished(number, name, ProjectBuildOutcome::Succeeded).expect("the engine reads");
    }
    let is_full = shell.wait_until_shown(|waiting| progress(waiting) == Some((3, 3)));
    shell.settle();

    // Assert
    assert!(is_full, "the progress is {:?}", progress(&shell));
    assert_eq!(text_and_seconds(&shell).map(|(text, _)| text).as_deref(), Some("Building 3 of 3: Shop.Core"));
}

/// Covers BUILD-054: the cross has no text of its own, so its tooltip says what it does and which keys do the same.
#[test]
fn status_bar_when_a_build_runs_should_give_the_cross_a_tooltip() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");

    // Act
    let _build = shell.start_build().expect("the build starts");

    // Assert
    let tooltip = items(&shell).iter().find(|item| item.get("command") == Some(&json!(CANCEL))).and_then(|item| item.get("tooltip")).cloned();
    assert_eq!(tooltip, Some(json!("Cancel Build (Ctrl+Break)")));
}

/// Covers BUILD-053: the running time goes on by itself, also while the tools say nothing.
#[test]
fn status_bar_when_nothing_is_heard_of_a_build_should_go_on_counting_the_seconds() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");
    let _build = start_building(&shell).expect("the build starts");
    let (text, seconds) = text_and_seconds(&shell).expect("the time is shown");

    // Act
    let went_on = shell.wait_until_shown(|waiting| text_and_seconds(waiting).is_some_and(|(_, later)| later > seconds));

    // Assert
    assert!(went_on, "the status bar still says: {}", shell.status_bar());
    assert_eq!(text_and_seconds(&shell).map(|(text_then, _)| text_then), Some(text));
}

/// Covers BUILD-053, BUILD-054 and BUILD-073: how each build ended, what a click on that shows, and that progress and cross are gone.
#[test]
fn status_bar_when_a_build_has_ended_should_say_how() {
    let cases = [
        (BuildOutcome::Succeeded, [3, 0, 0, 0], [0, 0], "Build succeeded", "view.output"),
        (BuildOutcome::Succeeded, [1, 0, 2, 0], [0, 0], "Build succeeded", "view.output"),
        (BuildOutcome::Succeeded, [1, 0, 2, 0], [0, 4], "Build succeeded, 4 warnings", "view.output"),
        (BuildOutcome::Succeeded, [1, 0, 2, 0], [0, 1], "Build succeeded, 1 warning", "view.output"),
        (BuildOutcome::Succeeded, [0, 0, 3, 0], [0, 0], "Build succeeded, everything is up to date", "view.output"),
        (BuildOutcome::Succeeded, [0, 0, 2, 1], [0, 0], "Build succeeded, everything is up to date", "view.output"),
        (BuildOutcome::Succeeded, [0, 0, 3, 0], [0, 2], "Build succeeded, 2 warnings", "view.output"),
        (BuildOutcome::Succeeded, [1, 0, 0, 2], [0, 0], "Build succeeded", "view.output"),
        (BuildOutcome::Succeeded, [0, 0, 0, 0], [0, 0], "Build succeeded, there was nothing to build", "view.output"),
        (BuildOutcome::Succeeded, [0, 0, 0, 3], [0, 0], "Build succeeded, there was nothing to build", "view.output"),
        (BuildOutcome::Failed, [1, 1, 0, 1], [0, 3], "Build failed", "view.error-list"),
        (BuildOutcome::Failed, [1, 1, 0, 1], [2, 5], "Build failed, 2 errors", "view.error-list"),
        (BuildOutcome::Failed, [1, 1, 0, 1], [1, 0], "Build failed, 1 error", "view.error-list"),
    ];
    for (outcome, counts, message_counts, expected_text, expected_command) in cases {
        // Arrange
        let shell = BuildShell::new().expect("the shell can be set up");
        let mut build = start_building(&shell).expect("the build starts");

        // Act
        build.send_response_with(outcome, counts, message_counts).expect("the engine reads");
        shell.wait_for_end();

        // Assert
        assert!(shell.wait_until_shown(|waiting| waiting.status_bar() == expected_text), "expected {expected_text}, not {}", shell.status_bar());
        assert_eq!(command_of_text(&shell), json!(expected_command), "{expected_text}");
        assert_eq!((progress(&shell), cross(&shell)), (None, None), "{expected_text}");
    }
}

/// Covers BUILD-041, BUILD-053 and BUILD-054: the text changes at once, the progress stays as far as it is, and the cross stays too but cannot be clicked
/// again.
#[test]
fn status_bar_when_a_build_is_cancelled_should_say_so_at_once() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");
    let mut build = start_building(&shell).expect("the build starts");
    build.send_project_finished(1, "Shop.Core", ProjectBuildOutcome::Succeeded).expect("the engine reads");
    shell.wait_until_shown(|waiting| progress(waiting) == Some((1, 3)));

    // Act
    shell.run(CANCEL);

    // Assert
    assert_eq!(shell.status_bar(), "Cancelling build...");
    assert_eq!((progress(&shell), cross(&shell)), (Some((1, 3)), Some(false)));
    build.send_response(BuildOutcome::Cancelled, [1, 0, 0, 2]).expect("the engine reads");
    assert_eq!(shell.wait_for_end(), "cancelled");
    assert!(shell.wait_until_shown(|waiting| waiting.status_bar() == "Build cancelled"), "the status bar says: {}", shell.status_bar());
    assert_eq!(command_of_text(&shell), json!("view.output"));
    assert_eq!((progress(&shell), cross(&shell)), (None, None));
}

/// Covers BUILD-021, BUILD-030 and BUILD-053: the build counts from the first moment, also while files are being saved, and what cannot be saved is said in the
/// place of its text and stays there.
#[test]
fn status_bar_when_files_are_saved_first_should_show_the_build_from_the_start() {
    let cannot_save: EndWhileSaving = |_, saved| drop(saved.try_send(Err("the disk is full".to_owned())));
    let cancel: EndWhileSaving = |shell, _| drop(shell.run(CANCEL));
    for (end, expected) in [(cannot_save, ["Customer.cs", "the disk is full"]), (cancel, ["Build cancelled", ""])] {
        // Arrange
        let shell = BuildShell::new().expect("the shell can be set up");
        let (_path, saved) = shell.open_changed_document("Customer.cs");

        // Act
        shell.run(BUILD_SOLUTION);
        let while_saving = (shell.status_bar(), progress(&shell).is_some(), cross(&shell));
        end(&shell, &saved);
        shell.wait_for_end();
        shell.settle();

        // Assert
        assert_eq!(while_saving, (STARTING.to_owned(), true, Some(true)), "{expected:?}");
        let status = shell.status_bar();
        assert!(expected.iter().all(|part| status.contains(part)), "expected {expected:?}, not {status}");
        assert_eq!((progress(&shell), cross(&shell)), (None, None), "{expected:?}");
    }
}

/// Covers BUILD-053: while a build runs the text is that of the build, so a message of another feature shows for a moment only.
#[test]
fn status_bar_when_another_message_comes_during_a_build_should_show_the_build_again() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");
    let _build = start_building(&shell).expect("the build starts");
    shell.settle();

    // Act
    shell.context.update(|app| StatusMessage::set(app, OTHER_MESSAGE));

    // Assert
    assert!(wait_for_text(&shell, "Building 1 of 3: Shop.Core"), "the status bar says: {}", shell.status_bar());
    assert_eq!(command_of_text(&shell), json!("view.output"));
}

/// Covers BUILD-053: the result stays by itself, gives way to the next message for good, and is followed by the next build's text.
#[test]
fn status_bar_when_a_build_has_ended_should_keep_the_result_until_the_next_message() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");
    let mut build = start_building(&shell).expect("the build starts");
    build.send_response_with(BuildOutcome::Succeeded, [3, 0, 0, 0], [0, 0]).expect("the engine reads");
    shell.wait_until_shown(|waiting| waiting.status_bar() == "Build succeeded");

    // Act
    shell.settle();
    let after_a_while = shell.status_bar();
    shell.context.update(|app| StatusMessage::set(app, OTHER_MESSAGE));
    shell.settle();
    let after_another_message = (shell.status_bar(), command_of_text(&shell));
    let _next = shell.start_build().expect("the next build starts");

    // Assert
    assert_eq!(after_a_while, "Build succeeded");
    assert_eq!(after_another_message, (OTHER_MESSAGE.to_owned(), Value::Null));
    assert_eq!((shell.status_bar().as_str(), command_of_text(&shell)), (STARTING, json!("view.output")));
}

/// Covers BUILD-043: nothing of a build is shown any more once its solution is closed, and how it ends does not disturb what the status bar says of the next
/// one.
#[test]
fn status_bar_when_the_solution_is_closed_during_a_build_should_show_nothing_of_it_later() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");
    let mut build = start_building(&shell).expect("the build starts");

    // Act
    shell.close_solution();
    let after_closing = (text_and_seconds(&shell), progress(&shell), cross(&shell));
    shell.open_solution().expect("a solution can be opened");
    let _next = shell.start_build().expect("the next build starts");
    // Whether the engine still reads what the stopped build says is up to it.
    drop(build.send_response(BuildOutcome::Cancelled, [0, 0, 0, 3]));
    let has_ended = build.process.wait_until_closed();
    shell.settle();

    // Assert
    assert_eq!(after_closing, (None, None, None));
    assert!(has_ended, "the process of the closed solution was not ended");
    assert_eq!((shell.status_bar().as_str(), cross(&shell)), (STARTING, Some(true)));
}

/// Covers BUILD-054: the text, the progress bar and the cross stand in this order, the cross cancels, and the text shows the window that says more: the Output
/// window, or the Error List after a failure.
#[test]
fn click_when_a_build_is_shown_should_cancel_it_or_show_the_window_that_says_more() {
    // Arrange
    let mut shell = BuildShell::new().expect("the shell can be set up");
    add_windows(&shell).expect("the windows can be added");
    let mut window = shell.open_window();
    let mut failing = start_building(&shell).expect("the build starts");

    // Act
    let places = draw_and_find(&mut window, ["status-bar-message", "build.progress-status-bar-item", "build.cancel-status-bar-item"]);
    click(&mut window, "status-bar-message");
    let window_while_running = window_in_use(&shell);
    failing.send_response(BuildOutcome::Failed, [0, 1, 0, 2]).expect("the engine reads");
    shell.wait_until_shown(|waiting| command_of_text(waiting) == json!("view.error-list"));
    // The Error List came in front of the Output window, which was in use, and has the focus already (BUILD-052).
    shell.run_with(SHOW_TOOL_WINDOW.as_str(), &CommandArguments::default().with("toolWindow", EXPLORER.as_str()));
    click(&mut window, "status-bar-message");
    let window_after_failure = window_in_use(&shell);
    let _cancelled = start_building(&shell).expect("the next build starts");
    click(&mut window, "build.cancel-status-bar-item");

    // Assert
    let [Some(text), Some(bar), Some(cross)] = places else { panic!("something is not drawn: {places:?}") };
    assert!(text.right() <= bar.left() && bar.right() <= cross.left(), "text {text:?}, progress bar {bar:?}, cross {cross:?}");
    assert!(bar.size.width > cross.size.width, "the cross is small: {bar:?}, {cross:?}");
    assert_eq!((window_while_running, window_after_failure), (Some(OUTPUT), Some(ERROR_LIST)));
    assert_eq!(shell.status_bar(), "Cancelling build...");
}

/// Covers BUILD-054: the narrower the window gets, the sooner the items of other features leave, then the progress bar, and the cross last, in whichever part
/// of the status bar the others stand.
#[test]
fn render_when_the_window_gets_narrower_should_leave_the_cross_out_last() {
    for side in [StatusBarSide::Running, StatusBarSide::Right] {
        // Arrange
        let mut shell = BuildShell::new().expect("the shell can be set up");
        let other = StatusBarGroup {
            id: OTHER_ITEM,
            side,
            place: GroupPlace::new(100),
            items: Rc::new(|_| vec![StatusBarItem::new("feature/cart-total").with_id(OTHER_ITEM).with_priority(99)]),
        };
        shell.context.update(|app| register_status_bar_group(app, other)).expect("the id is new");
        let window = shell.open_window();
        let _build = start_building(&shell).expect("the build starts");
        let mut leaving: Vec<String> = Vec::new();

        // Act
        for steps in (2_u16..=60).rev() {
            window.simulate_resize(size(px(f32::from(steps) * 12.0), px(600.0)));
            window.run_until_parked();
            let left_out = items(&shell).into_iter().filter(|item| item.get("isLeftOut") == Some(&json!(true)));
            let names = left_out.filter_map(|item| item.get("id").or_else(|| item.get("command")).and_then(Value::as_str).map(str::to_owned));
            for name in names {
                if !leaving.contains(&name) {
                    leaving.push(name);
                }
            }
        }

        // Assert
        assert_eq!(leaving, [OTHER_ITEM, "build.progress", CANCEL], "{side:?}");
    }
}
