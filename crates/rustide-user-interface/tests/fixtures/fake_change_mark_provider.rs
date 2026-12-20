//! The [`FakeChangeMarkProvider`] type.

use std::{
    fmt,
    path::{Path, PathBuf},
    sync::Arc,
};

use parking_lot::Mutex;
use rustide_text::{TextSnapshot, TextVersion};

use crate::{ChangeMarkProvider, ChangeMarksReading};

/// The answer of a [`FakeChangeMarkProvider`] for a call, which is given the path and the text asked about.
type Answer = Box<dyn Fn(&Path, &TextSnapshot) -> ChangeMarksReading + Send + Sync>;

/// A provider of change marks whose answers a test sets, and which records every call it receives.
#[derive(Clone)]
pub struct FakeChangeMarkProvider {
    /// What every call answers.
    answer: Arc<Mutex<Answer>>,
    /// The calls received, as their path and the version of the text.
    calls: Arc<Mutex<Vec<(PathBuf, TextVersion)>>>,
}

impl Default for FakeChangeMarkProvider {
    fn default() -> Self {
        let reading = ChangeMarksReading::NoCommittedVersion;
        let answer: Answer = Box::new(move |_, _| reading.clone());
        Self { answer: Arc::new(Mutex::new(answer)), calls: Arc::new(Mutex::new(Vec::new())) }
    }
}

impl FakeChangeMarkProvider {
    /// Makes every call answer with `reading` from now on.
    pub fn set_reading(&self, reading: ChangeMarksReading) {
        self.set_answer(move |_, _| reading.clone());
    }

    /// Makes every call answer as `answer` says, given the path and the text asked about.
    pub fn set_answer(&self, answer: impl Fn(&Path, &TextSnapshot) -> ChangeMarksReading + Send + Sync + 'static) {
        *self.answer.lock() = Box::new(answer);
    }

    /// Returns the calls received, as the path asked about and the version of its text.
    pub fn calls(&self) -> Vec<(PathBuf, TextVersion)> {
        self.calls.lock().clone()
    }
}

impl fmt::Debug for FakeChangeMarkProvider {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("FakeChangeMarkProvider").finish_non_exhaustive()
    }
}

impl ChangeMarkProvider for FakeChangeMarkProvider {
    fn change_marks(&self, path: &Path, snapshot: &TextSnapshot) -> ChangeMarksReading {
        self.calls.lock().push((path.to_path_buf(), snapshot.version()));
        (self.answer.lock())(path, snapshot)
    }
}
