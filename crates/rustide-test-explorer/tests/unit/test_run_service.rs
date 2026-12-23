//! Unit tests for [`TestRunService`]: what it does on the user interface thread for what a host says while many tests run (AGENTS.md rules 24 and 46).

use std::{cell::Cell, path::PathBuf, rc::Rc};

use async_channel::Sender;
use gpui::{AppContext as _, Entity, Subscription, TestAppContext};
use rustide_host_protocol::{TestOutcome, TestResult, TestResultsNotification};
use rustide_user_interface::SolutionService;
use rustide_workspace::{HostLaunchOptions, WorkspaceError};

use super::{ActiveWork, REQUEST_ID, RunPhase, TestRunService};
use crate::{
    TestExplorerOptions, TestExplorerService,
    test_host_run::{TestHostEnding, TestHostEvent},
};

/// The serial of the work that goes on in these tests.
const SERIAL: u64 = 1;

/// The number of the run that goes on in these tests.
const RUN_NUMBER: u64 = 1;

/// A service in whose run the tests are running, without a host: the test says what the host would.
struct RunningService {
    /// The application.
    context: TestAppContext,
    /// The service.
    service: Entity<TestRunService>,
    /// Takes what the host would say.
    events: Sender<TestHostEvent>,
    /// How often the service told its observers that it changed.
    change_count: Rc<Cell<usize>>,
    /// Counts the changes.
    _counting: Subscription,
}

impl RunningService {
    /// Creates the service, which follows what is said in [`RunningService::events`] as soon as the application works.
    fn new() -> Self {
        let context = TestAppContext::single();
        let (events, received) = async_channel::unbounded();
        let change_count: Rc<Cell<usize>> = Rc::default();
        let counted = Rc::clone(&change_count);
        let (service, counting) = context.update(|app| {
            let no_host = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
            let solution = app.new(|_| SolutionService::new(no_host));
            let tests = TestExplorerService::global(app);
            let options = TestExplorerOptions::with_connection(|| Err(WorkspaceError::HostStartFailed { reason: "no host is started here".to_owned() }));
            let service = app.new(|context| TestRunService::new(&solution, &tests, options, context));
            let counting = app.observe(&service, move |_, _| counted.set(counted.get().saturating_add(1)));
            service.update(app, |running, context| {
                let mut work = ActiveWork::new(SERIAL, Some(RUN_NUMBER), RunPhase::Running);
                work.following = Some(context.spawn(async move |following, task_context| {
                    TestRunService::take_events(&following, SERIAL, &received, task_context).await;
                }));
                running.active = Some(work);
            });
            (service, counting)
        });
        Self { context, service, events, change_count, _counting: counting }
    }

    /// Lets the host say each of `said`, all before the application works again, and returns how often the service told its observers of a change for it.
    ///
    /// # Panics
    ///
    /// Panics when nobody listens to the host, which makes the test fail.
    #[expect(clippy::expect_used, reason = "a host that nobody listens to must fail the test that plays it")]
    fn say(&self, said: Vec<TestHostEvent>) -> usize {
        let before = self.change_count.get();
        for event in said {
            self.events.try_send(event).expect("the host is listened to");
        }
        self.context.run_until_parked();
        self.change_count.get().saturating_sub(before)
    }
}

/// Returns what a host says when the test `number` has passed.
fn passed(number: usize) -> TestHostEvent {
    let result = TestResult {
        test_identifier: format!("test {number}"),
        outcome: TestOutcome::Passed,
        duration_microseconds: 10,
        message: None,
        stack_trace: None,
        standard_output: None,
        is_text_cut: false,
    };
    TestHostEvent::Results(TestResultsNotification { request_id: REQUEST_ID, started_test_identifiers: Vec::new(), results: vec![result] })
}

/// Covers AGENTS.md rules 24 and 46: results that wait together are taken over together, so that a burst of them costs the user interface thread as much as
/// one, and the warnings and errors among them are counted all the same.
#[test]
fn take_events_when_many_wait_should_take_them_over_together() {
    // Arrange
    let running = RunningService::new();
    let one = running.say(vec![passed(0)]);
    let mut burst: Vec<TestHostEvent> = (1..40).map(passed).collect();
    burst.insert(7, TestHostEvent::Outputs { warning_count: 2, error_count: 1 });
    burst.push(TestHostEvent::Outputs { warning_count: 1, error_count: 0 });

    // Act
    let many = running.say(burst);

    // Assert
    assert!(one > 0, "a result alone is told");
    assert_eq!(many, one, "a burst is told more often than one result");
    assert_eq!(running.service.read_with(&running.context, |service, _| (service.warning_count, service.error_count)), (3, 1));
}

/// Covers TESTEXP-039: what waits together with the end of the host is taken over before the run ends.
#[test]
fn take_events_when_the_end_waits_with_other_events_should_take_those_over_first() {
    // Arrange
    let running = RunningService::new();
    let ending = TestHostEnding::Broken("The host is gone.".to_owned());

    // Act
    running.say(vec![TestHostEvent::Outputs { warning_count: 0, error_count: 1 }, TestHostEvent::Ended(ending)]);

    // Assert
    let (is_running, error_count) = running.service.read_with(&running.context, |service, _| (service.is_running(), service.error_count));
    assert_eq!((is_running, error_count), (false, 1));
}
