//! What a run of tests does for the features that take part in it through [`TestRuns`] (TESTEXP-100): [`ask_participants`] and [`tell_participants`].

use std::time::Duration;

use gpui::{App, AppContext as _, BackgroundExecutor, FutureExt as _, Task};
use rustide_host_protocol::TestCollector;
use rustide_user_interface::{TestRunEnd, TestRunPlan, TestRuns};

/// What the features that take part in a run have said in time.
#[derive(Debug, Default)]
pub(crate) struct Answers<T> {
    /// What they said.
    pub(crate) said: Vec<T>,
    /// The names of those that did not answer in time.
    pub(crate) late: Vec<&'static str>,
}

/// Asks the features that take part in the run `plan` for their collectors, or returns `None` when there is no such feature.
pub(crate) fn ask_participants(plan: &TestRunPlan, app: &mut App) -> Option<impl Future<Output = Answers<Vec<TestCollector>>> + use<>> {
    let asked = TestRuns::prepare(app, plan);
    (!asked.is_empty()).then(|| answers(asked, TestRuns::PREPARE_LIMIT, app.background_executor()))
}

/// Tells the features that take part in a run how it ended, and waits until they are done.
pub(crate) fn tell_participants(end: &TestRunEnd, app: &mut App) -> impl Future<Output = Answers<()>> + use<> {
    let mut told = Vec::new();
    for (name, task) in TestRuns::finish(app, end) {
        // A feature that is late still puts back what it changed: only the run no longer waits for it.
        let (done, is_done) = async_channel::bounded::<()>(1);
        app.spawn(async move |_| {
            task.await;
            drop(done);
        })
        .detach();
        told.push((
            name,
            app.background_spawn(async move {
                let _closed = is_done.recv().await;
            }),
        ));
    }
    answers(told, TestRuns::FINISH_LIMIT, app.background_executor())
}

/// Waits for each of `asked`, which work at the same time, for `limit` altogether.
fn answers<T: 'static>(asked: Vec<(&'static str, Task<T>)>, limit: Duration, executor: &BackgroundExecutor) -> impl Future<Output = Answers<T>> + use<T> {
    // Each limit begins now, not when the answer before has come.
    let waiting: Vec<_> = asked.into_iter().map(|(name, task)| (name, task.with_timeout(limit, executor))).collect();
    async move {
        let mut answers = Answers { said: Vec::new(), late: Vec::new() };
        for (name, answer) in waiting {
            match answer.await {
                Ok(said) => answers.said.push(said),
                Err(_) => answers.late.push(name),
            }
        }
        answers
    }
}
