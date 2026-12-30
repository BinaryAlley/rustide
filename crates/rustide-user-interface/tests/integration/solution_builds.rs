//! Integration tests for [`SolutionBuilds`]: what features tell each other about the builds of the open solution.

use std::{cell::Cell, path::PathBuf, rc::Rc, sync::Arc};

use gpui::{AppContext as _, Entity, Subscription, TestAppContext};
use rustide_commands::CommandOrigin;
use rustide_user_interface::{SolutionBuildEvent, SolutionBuilds, SolutionService};
use rustide_workspace::HostLaunchOptions;

/// Keeps what it is told about builds.
struct Listener {
    /// What it was told, in that order.
    heard: Vec<SolutionBuildEvent>,
    /// Keeps it listening.
    subscription: Option<Subscription>,
}

impl Listener {
    /// Creates a listener that listens from now on.
    fn new(context: &TestAppContext) -> Entity<Self> {
        context.update(|app| {
            let builds = SolutionBuilds::global(app);
            app.new(|listener_context| {
                let subscription =
                    listener_context.subscribe(&builds, |listener: &mut Self, _, event: &SolutionBuildEvent, _| listener.heard.push(event.clone()));
                Self { heard: Vec::new(), subscription: Some(subscription) }
            })
        })
    }
}

/// A feature that does not build hears when a build starts and how it ended, with the number that the command that started it returned.
#[test]
fn report_when_a_build_starts_and_ends_should_tell_those_who_listen_in_that_order() {
    // Arrange
    let context = TestAppContext::single();
    let (first, second) = (Listener::new(&context), Listener::new(&context));
    let events = [
        SolutionBuildEvent::Started { number: 1 },
        SolutionBuildEvent::Ended { number: 1, has_succeeded: false, rebuilt_project_paths: Arc::default() },
        SolutionBuildEvent::Started { number: 2 },
        SolutionBuildEvent::Ended { number: 2, has_succeeded: true, rebuilt_project_paths: Arc::default() },
    ];

    // Act
    for event in events.clone() {
        context.update(|app| SolutionBuilds::report(app, event));
    }
    context.run_until_parked();

    // Assert
    assert_eq!(first.read_with(&context, |listener, _| listener.heard.clone()), events);
    assert_eq!(second.read_with(&context, |listener, _| listener.heard.clone()), events);
}

/// Covers TESTEXP-025 of specs/test/test-explorer.md: a feature that keeps something made from the built files hears with the end of a build which projects
/// the build built again, as the feature that builds named them, and none when it named none.
#[test]
fn report_when_a_build_has_ended_should_name_the_projects_that_it_built_again() {
    // Arrange
    let context = TestAppContext::single();
    let listener = Listener::new(&context);
    let rebuilt = [PathBuf::from("/shop/Shop.Core/Shop.Core.csproj"), PathBuf::from("/shop/Shop.Tests/Shop.Tests.csproj")];
    let events = [
        SolutionBuildEvent::Ended { number: 1, has_succeeded: false, rebuilt_project_paths: rebuilt.clone().into() },
        SolutionBuildEvent::Ended { number: 2, has_succeeded: true, rebuilt_project_paths: Arc::default() },
    ];

    // Act
    for event in events {
        context.update(|app| SolutionBuilds::report(app, event));
    }
    context.run_until_parked();

    // Assert
    let named: Vec<Vec<PathBuf>> = listener.read_with(&context, |listening, _| {
        let paths_of = |event: &SolutionBuildEvent| match event {
            SolutionBuildEvent::Started { .. } => None,
            SolutionBuildEvent::Ended { rebuilt_project_paths, .. } => Some(rebuilt_project_paths.to_vec()),
        };
        listening.heard.iter().filter_map(paths_of).collect()
    });
    assert_eq!(named, [rebuilt.to_vec(), Vec::new()]);
}

/// Whoever stops listening is told nothing more, and a report that nobody listens to changes nothing.
#[test]
fn report_when_nobody_listens_any_more_should_tell_nobody() {
    // Arrange
    let context = TestAppContext::single();
    let listener = Listener::new(&context);
    context.update(|app| SolutionBuilds::report(app, SolutionBuildEvent::Started { number: 1 }));
    context.run_until_parked();
    let subscription = context.update(|app| listener.update(app, |stopping, _| stopping.subscription.take()));

    // Act
    drop(subscription);
    context.update(|app| SolutionBuilds::report(app, SolutionBuildEvent::Ended { number: 1, has_succeeded: true, rebuilt_project_paths: Arc::default() }));
    context.run_until_parked();

    // Assert
    assert_eq!(listener.read_with(&context, |stopped, _| stopped.heard.clone()), [SolutionBuildEvent::Started { number: 1 }]);
}

/// A feature that uses the built files holds builds off, and the feature that builds reads why. Each holder has one hold, and the one that held first is
/// named.
#[test]
fn hold_when_features_hold_builds_off_should_name_a_reason_until_all_have_let_go() {
    // Arrange
    let context = TestAppContext::single();
    let held_for = |reading: &TestAppContext| reading.read(SolutionBuilds::held_for);

    // Act
    let at_first = held_for(&context);
    context.update(|app| SolutionBuilds::hold(app, "tests", "Tests are running."));
    let with_one = held_for(&context);
    context.update(|app| SolutionBuilds::hold(app, "profiler", "The program is being measured."));
    context.update(|app| SolutionBuilds::hold(app, "tests", "Tests are being debugged."));
    let with_two = held_for(&context);
    context.update(|app| SolutionBuilds::release(app, "tests"));
    let with_the_other = held_for(&context);
    context.update(|app| SolutionBuilds::release(app, "tests"));
    context.update(|app| SolutionBuilds::release(app, "profiler"));
    let at_last = held_for(&context);

    // Assert
    assert_eq!((at_first, with_one), (None, Some("Tests are running.")));
    assert_eq!(with_two, Some("Tests are being debugged."), "a holder has one hold, which keeps its place");
    assert_eq!((with_the_other, at_last), (Some("The program is being measured."), None));
}

/// Covers COVERAGE-011: work that builds wait for does not hold them off, names a reason until all of it is done, and tells whoever observes the record when
/// that changes.
#[test]
fn delay_when_builds_wait_for_features_should_name_a_reason_until_all_are_done() {
    // Arrange
    let context = TestAppContext::single();
    let delayed_for = |reading: &TestAppContext| reading.read(SolutionBuilds::delayed_for);

    // Act
    let at_first = delayed_for(&context);
    context.update(|app| SolutionBuilds::delay(app, "coverage", "Files are being put back."));
    context.update(|app| SolutionBuilds::delay(app, "packages", "Packages are being unpacked."));
    let (with_two, held) = (delayed_for(&context), context.read(SolutionBuilds::held_for));
    context.update(|app| SolutionBuilds::release(app, "coverage"));
    let after_a_release = delayed_for(&context);
    context.update(|app| SolutionBuilds::end_delay(app, "coverage"));
    let with_the_other = delayed_for(&context);
    context.update(|app| SolutionBuilds::end_delay(app, "packages"));

    // Assert
    assert_eq!((at_first, with_two, held), (None, Some("Files are being put back."), None));
    assert_eq!(after_a_release, with_two, "the end of a hold ends no delay");
    assert_eq!((with_the_other, delayed_for(&context)), (Some("Packages are being unpacked."), None));
}

/// Covers TESTEXP-032 of specs/test/test-explorer.md: a feature that builds as a step of its own work marks that build, for as long as it starts it and no
/// longer, also when a step is inside another one. Nobody who observes the record is told of it.
#[test]
fn as_step_when_a_build_is_started_in_it_should_mark_it_until_the_work_returns() {
    // Arrange
    let context = TestAppContext::single();
    let builds = context.update(SolutionBuilds::global);
    let changes = Rc::new(Cell::new(0_usize));
    let counted = Rc::clone(&changes);
    let _subscription = context.update(|app| app.observe(&builds, move |_, _| counted.set(counted.get() + 1)));

    // Act
    let before = context.read(SolutionBuilds::is_step);
    let (inside, inner, after_the_inner) = context.update(|app| {
        SolutionBuilds::as_step(app, |step_app| {
            let inside = SolutionBuilds::is_step(step_app);
            let inner = SolutionBuilds::as_step(step_app, |inner_app| SolutionBuilds::is_step(inner_app));
            (inside, inner, SolutionBuilds::is_step(step_app))
        })
    });
    context.run_until_parked();
    let after = context.read(SolutionBuilds::is_step);

    // Assert
    assert_eq!((before, inside, inner, after_the_inner, after), (false, true, true, true, false));
    assert_eq!(changes.get(), 0);
}

/// Those who show whether a build can start are told when that changes.
#[test]
fn hold_when_the_first_hold_begins_or_the_last_one_ends_should_tell_the_observers() {
    // Arrange
    let context = TestAppContext::single();
    let builds = context.update(SolutionBuilds::global);
    let changes = Rc::new(Cell::new(0_usize));
    let counted = Rc::clone(&changes);
    let _subscription = context.update(|app| app.observe(&builds, move |_, _| counted.set(counted.get() + 1)));

    // Act
    context.update(|app| SolutionBuilds::hold(app, "tests", "Tests are running."));
    context.run_until_parked();
    let after_the_hold = changes.get();
    context.update(|app| SolutionBuilds::release(app, "tests"));
    context.run_until_parked();

    // Assert
    assert_eq!(after_the_hold, 1);
    assert_eq!(changes.get(), 2);
}

/// Covers NEWPROJ-066: whoever must not change the solution during a build learns whether one runs, and those who observe hear when that changes. A build
/// whose solution was closed runs no more, though nobody tells its end, and the end of an older build says nothing about a newer one.
#[test]
fn is_running_when_builds_start_and_end_or_the_solution_closes_should_say_whether_one_runs() {
    // Arrange
    let context = TestAppContext::single();
    let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
    let service = context.update(|app| app.new(|_| SolutionService::new(options)));
    let report = |event: SolutionBuildEvent| {
        context.update(|app| SolutionBuilds::report(app, event));
        context.read(SolutionBuilds::is_running)
    };
    let ended = |number: u64| SolutionBuildEvent::Ended { number, has_succeeded: false, rebuilt_project_paths: Arc::default() };
    let notices: Rc<Cell<usize>> = Rc::default();
    let counted = Rc::clone(&notices);
    let builds = context.update(SolutionBuilds::global);
    context.update(|app| app.observe(&builds, move |_, _| counted.set(counted.get() + 1)).detach());

    // Act
    let at_first = context.read(SolutionBuilds::is_running);
    let started = report(SolutionBuildEvent::Started { number: 1 });
    let after_end = report(ended(1));
    let notice_count = notices.get();
    report(SolutionBuildEvent::Started { number: 2 });
    let after_older_end = report(ended(1));
    context.update(|app| service.update(app, SolutionService::close));
    let after_closing = context.read(SolutionBuilds::is_running);

    // Assert
    assert_eq!((at_first, started, after_end), (false, true, false));
    assert_eq!(notice_count, 2);
    assert_eq!((after_older_end, after_closing), (true, false));
}

/// Covers COVERAGE-041: a feature learns from when the sources of a build are, for that build only and until a later one goes on.
#[test]
fn went_on_at_when_a_build_goes_on_should_be_known_for_that_build_only() {
    // Arrange
    let context = TestAppContext::single();
    let known = |reading: &TestAppContext| reading.read(|app| [1, 2].map(|number| SolutionBuilds::went_on_at(app, number).is_some()));

    // Act
    let at_first = known(&context);
    context.update(|app| SolutionBuilds::go_on_for(app, 1, CommandOrigin::User));
    let after_first = known(&context);
    context.update(|app| SolutionBuilds::go_on_for(app, 2, CommandOrigin::User));
    let after_second = known(&context);

    // Assert
    assert_eq!((at_first, after_first, after_second), ([false, false], [true, false], [false, true]));
}

/// Covers BUILD-074: a feature that goes on after a build hears on whose behalf that went on, for that build only and until a later one goes on.
#[test]
fn origin_of_when_a_build_goes_on_should_name_the_one_for_whom_it_does() {
    // Arrange
    let context = TestAppContext::single();
    let agent = CommandOrigin::Agent(None);
    let origins = |reading: &TestAppContext| reading.read(|app| [1, 2].map(|number| SolutionBuilds::origin_of(app, number)));

    // Act
    let at_first = origins(&context);
    context.update(|app| SolutionBuilds::go_on_for(app, 1, agent));
    context.update(|app| SolutionBuilds::report(app, SolutionBuildEvent::Ended { number: 1, has_succeeded: true, rebuilt_project_paths: Arc::default() }));
    let after_one = origins(&context);
    context.update(|app| SolutionBuilds::go_on_for(app, 2, CommandOrigin::User));
    let after_two = origins(&context);

    // Assert
    assert_eq!((at_first, after_one, after_two), ([None, None], [Some(agent), None], [None, Some(CommandOrigin::User)]));
}
