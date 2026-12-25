//! The [`StartedHosts`] type.

use std::sync::{Arc, Weak};

use async_channel::{Receiver, Sender};
use rustide_workspace::EvaluationClearance;

use crate::{
    test_explorer_options::TestHostConnector,
    test_host_run::{TestHostEvent, TestHostOutput, TestHostRequest, TestHostRun},
};

/// Every host that was started for tests and may still be there, also one whose work was given up long ago, so that none stays behind when Rustide exits
/// (TESTEXP-039).
#[derive(Debug)]
pub(crate) struct StartedHosts {
    /// The work of each host. One that is over has nothing to end any more.
    runs: Vec<Weak<TestHostRun>>,
    /// Is cloned for each host, which holds it until its process is gone. Without it no host is started any more.
    presence: Option<Sender<()>>,
    /// Is closed when no host may be started any more and all are gone.
    all_gone: Receiver<()>,
}

impl StartedHosts {
    /// Starts a host as [`TestHostRun::start`] does, or returns `None` when no host may be started any more.
    pub(crate) fn start(
        &mut self,
        request: TestHostRequest,
        clearance: EvaluationClearance,
        connect: TestHostConnector,
        output: TestHostOutput,
    ) -> Option<(Arc<TestHostRun>, Receiver<TestHostEvent>)> {
        let presence = self.presence.clone()?;
        let (run, events) = TestHostRun::start((request, clearance), connect, output, presence);
        self.runs.retain(|earlier| earlier.strong_count() > 0);
        self.runs.push(Arc::downgrade(&run));
        Some((run, events))
    }

    /// Returns whether [`Self::end_all`] was called, after which no host is started any more.
    pub(crate) const fn is_ending(&self) -> bool {
        self.presence.is_none()
    }

    /// Ends every host by force, without waiting for that, and starts none from now on. Returns what is closed once all of them are gone: at once when none
    /// was there, and otherwise also after a host that is only being started has come and was ended.
    pub(crate) fn end_all(&mut self) -> Receiver<()> {
        self.presence = None;
        for run in self.runs.drain(..).filter_map(|earlier| earlier.upgrade()) {
            run.give_up();
        }
        self.all_gone.clone()
    }
}

impl Default for StartedHosts {
    fn default() -> Self {
        let (presence, all_gone) = async_channel::bounded(1);
        Self { runs: Vec::new(), presence: Some(presence), all_gone }
    }
}
