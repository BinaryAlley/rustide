//! The [`EndedRun`] and [`RunEnding`] types.

use std::time::Duration;

use serde_json::{Value, json};

use crate::run_tally::RunTally;

/// How a run ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RunEnding {
    /// The host said that every test that was to run has run.
    Finished,
    /// It was cancelled.
    Cancelled,
    /// The build before it did not succeed, so no test ran (TESTEXP-032).
    BuildFailed,
    /// The host could not run the tests at all. Its output says why.
    Failed,
    /// The test process stopped by itself or could not be understood (TESTEXP-039). The text says which, in our own words.
    BrokenOff(String),
    /// None of the tests that were to run is in the list.
    NoTests,
}

impl RunEnding {
    /// Returns the name of the ending in the states that agents read.
    pub(crate) const fn name(&self) -> &'static str {
        match self {
            Self::Finished => "finished",
            Self::Cancelled => "cancelled",
            Self::BuildFailed => "buildFailed",
            Self::Failed => "failed",
            Self::BrokenOff(_) => "brokenOff",
            Self::NoTests => "noTests",
        }
    }
}

/// A run that has ended, as the status line and the state `test-explorer.run` tell of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct EndedRun {
    /// The number of the run.
    pub(crate) number: u64,
    /// How it ended.
    pub(crate) ending: RunEnding,
    /// How far it got, as the rows of the list show it.
    pub(crate) tally: RunTally,
    /// How many tests the host said it would run, if it got to say so.
    pub(crate) test_count: Option<u32>,
    /// How long finding and running the tests took, without the build.
    pub(crate) duration: Duration,
}

impl EndedRun {
    /// Returns how many tests the run was to run: what the host said, or else the tests that the run covered.
    fn test_count(&self) -> usize {
        self.test_count.map_or(self.tally.test_count, |count| usize::try_from(count).unwrap_or(usize::MAX))
    }

    /// Returns what the status line says of the run, in our own words (TESTEXP-004).
    pub(crate) fn text(&self) -> String {
        let tally = &self.tally;
        let finished = tally.finished_count();
        match &self.ending {
            RunEnding::Finished => format!(
                "Finished: {} in {:.1} s ({} passed, {} failed, {} skipped)",
                tests_text(finished),
                self.duration.as_secs_f64(),
                tally.passed_count,
                tally.failed_count,
                tally.skipped_count
            ),
            RunEnding::Cancelled => format!("Cancelled: {finished} of {} finished", tests_text(self.test_count())),
            RunEnding::BuildFailed => "No tests were run, because the build did not succeed.".to_owned(),
            RunEnding::Failed => "The tests could not be run. The Tests output says why.".to_owned(),
            RunEnding::BrokenOff(reason) => reason.clone(),
            RunEnding::NoTests => "No tests were run: none of the tests that were to run is in the list.".to_owned(),
        }
    }

    /// Returns the run as the state `test-explorer.run` tells of it (TESTEXP-112).
    pub(crate) fn state(&self) -> Value {
        let tally = &self.tally;
        json!({
            "number": self.number,
            "ending": self.ending.name(),
            "message": self.text(),
            "testCount": self.test_count(),
            "finishedCount": tally.finished_count(),
            "passedCount": tally.passed_count,
            "failedCount": tally.failed_count,
            "skippedCount": tally.skipped_count,
            "durationMilliseconds": u64::try_from(self.duration.as_millis()).unwrap_or(u64::MAX),
        })
    }
}

/// Returns `count` with the word for tests, such as "1 test" and "8 tests".
fn tests_text(count: usize) -> String {
    if count == 1 { "1 test".to_owned() } else { format!("{count} tests") }
}

#[cfg(test)]
#[path = "../tests/unit/ended_run.rs"]
mod tests;
