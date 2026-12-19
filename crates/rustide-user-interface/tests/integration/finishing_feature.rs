//! [`FinishingFeature`]: a feature that has something to finish before Rustide ends, and finishes it when a test says so.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

use gpui::{App, Task, TestAppContext};
use rustide_user_interface::{ExitProgress, ExitWork, RegistrationError, exit_progress, exit_rustide, register_exit_work};

/// How something that had to be finished ended.
type Outcome = Result<(), String>;

/// A registered feature and what it was asked.
pub(crate) struct FinishingFeature {
    /// How many times it was asked to finish.
    begun_count: Rc<Cell<usize>>,
    /// How it ended, once it has.
    ended: Rc<RefCell<Option<Outcome>>>,
    /// Lets it end. While this is open and empty, the feature goes on.
    gate: async_channel::Sender<Outcome>,
}

impl FinishingFeature {
    /// Registers the feature `name` in `context`, which may take `limit`.
    ///
    /// # Errors
    ///
    /// Returns why it could not be registered.
    pub(crate) fn register(context: &TestAppContext, name: &'static str, limit: Duration) -> Result<Self, RegistrationError> {
        let (gate, opened) = async_channel::unbounded::<Outcome>();
        let begun_count: Rc<Cell<usize>> = Rc::default();
        let ended: Rc<RefCell<Option<Outcome>>> = Rc::default();
        let (asked_count, recorded) = (Rc::clone(&begun_count), Rc::clone(&ended));
        let finish = Rc::new(move |app: &mut App| -> Task<Outcome> {
            asked_count.set(asked_count.get() + 1);
            let (opened, recorded) = (opened.clone(), Rc::clone(&recorded));
            app.spawn(async move |_| {
                let outcome = opened.recv().await.map_err(|error| error.to_string()).and_then(|outcome| outcome);
                *recorded.borrow_mut() = Some(outcome.clone());
                outcome
            })
        });
        context.update(|app| register_exit_work(app, ExitWork { name, limit, finish })).map(|()| Self { begun_count, ended, gate })
    }

    /// Returns how many times the feature was asked to finish.
    pub(crate) fn begun_count(&self) -> usize {
        self.begun_count.get()
    }

    /// Returns how the feature ended, or `None` while it has not.
    pub(crate) fn ended(&self) -> Option<Outcome> {
        self.ended.borrow().clone()
    }

    /// Lets the feature end with `outcome`, and lets `context` take that over.
    pub(crate) fn end(&self, context: &TestAppContext, outcome: Outcome) {
        // Nobody listens any more when Rustide no longer waits for the feature, which is what some tests want to see.
        let _sent = self.gate.try_send(outcome);
        context.run_until_parked();
    }
}

/// Exits Rustide the way every way out ends, and lets what that starts settle. No time passes.
pub(crate) fn exit(context: &TestAppContext) {
    context.update(exit_rustide);
    context.run_until_parked();
}

/// Returns how far exiting is.
pub(crate) fn progress(context: &TestAppContext) -> ExitProgress {
    context.read(exit_progress)
}

/// Lets `seconds` pass.
pub(crate) fn pass(context: &TestAppContext, seconds: u64) {
    context.executor().advance_clock(Duration::from_secs(seconds));
    context.run_until_parked();
}
