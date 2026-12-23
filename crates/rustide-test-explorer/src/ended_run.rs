//! The [`EndedRun`] and [`RunEnding`] types.

use std::time::Duration;

use serde_json::{Value, json};

use crate::{left_out_tests::LeftOutTests, run_tally::RunTally};

/// How a run ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RunEnding {
    /// The host said that every test that was to run has run.
    Finished,
    /// The host calls the run complete, but tests have no result or could not be run (TESTEXP-036, TESTEXP-128).
    Incomplete(LeftOutTests),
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
    /// Returns how a run ended that its host calls complete: it was to run `test_count` tests as far as the host said so, came as far as `tally` says, and
    /// left out `left_out`. Tests that the host counted and that have no result count as such also when the list does not know them (TESTEXP-036).
    pub(crate) fn of_completed(left_out: LeftOutTests, tally: &RunTally, test_count: Option<u32>) -> Self {
        let with_result = tally.finished_count().saturating_sub(left_out.no_result_count);
        let owed_count = test_count.map_or(0, |count| usize::try_from(count).unwrap_or(usize::MAX)).saturating_sub(with_result);
        let whole = LeftOutTests { no_result_count: left_out.no_result_count.max(owed_count), ..left_out };
        if whole.is_empty() { Self::Finished } else { Self::Incomplete(whole) }
    }

    /// Returns the name of the ending in the states that agents read.
    pub(crate) const fn name(&self) -> &'static str {
        match self {
            Self::Finished => "finished",
            Self::Incomplete(_) => "incomplete",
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
    /// Returns how many tests the run was to run: what the host said, or else the tests that the run covered, and never less than have a result.
    fn test_count(&self) -> usize {
        self.test_count.map_or(self.tally.test_count, |count| usize::try_from(count).unwrap_or(usize::MAX)).max(self.tally.finished_count())
    }

    /// Returns what the status line says of the run, in our own words (TESTEXP-004).
    pub(crate) fn text(&self) -> String {
        let tally = &self.tally;
        let finished = tally.finished_count();
        match &self.ending {
            RunEnding::Finished => self.finished_text(),
            RunEnding::Incomplete(left_out) if left_out.no_result_count == 0 && finished == 0 => left_out.nothing_ran_text(),
            RunEnding::Incomplete(left_out) => {
                let numbers = if left_out.no_result_count == 0 {
                    self.finished_text()
                } else {
                    format!("Incomplete: no result came for {} of {} ({})", left_out.no_result_count, tests_text(self.test_count()), self.outcomes_text())
                };
                let reasons = left_out.reasons();
                if reasons.is_empty() { numbers } else { format!("{numbers}. {}", reasons.join(" ")) }
            }
            RunEnding::Cancelled => format!("Cancelled: {finished} of {} finished", tests_text(self.test_count())),
            RunEnding::BuildFailed => "No tests were run, because the build did not succeed.".to_owned(),
            RunEnding::Failed => "The tests could not be run. The Tests output says why.".to_owned(),
            RunEnding::BrokenOff(reason) => reason.clone(),
            RunEnding::NoTests => "No tests were run: none of the tests that were to run is in the list.".to_owned(),
        }
    }

    /// Returns what the status line says of a run whose tests have all run.
    fn finished_text(&self) -> String {
        format!("Finished: {} in {:.1} s ({})", tests_text(self.tally.finished_count()), self.duration.as_secs_f64(), self.outcomes_text())
    }

    /// Returns how many tests of the run ended in each way.
    fn outcomes_text(&self) -> String {
        format!("{} passed, {} failed, {} skipped", self.tally.passed_count, self.tally.failed_count, self.tally.skipped_count)
    }

    /// Returns the run as the state `test-explorer.run` tells of it (TESTEXP-112). One that is incomplete also says what it left out (TESTEXP-128).
    pub(crate) fn state(&self) -> Value {
        let tally = &self.tally;
        let mut state = json!({
            "number": self.number,
            "ending": self.ending.name(),
            "message": self.text(),
            "testCount": self.test_count(),
            "finishedCount": tally.finished_count(),
            "passedCount": tally.passed_count,
            "failedCount": tally.failed_count,
            "skippedCount": tally.skipped_count,
            "durationMilliseconds": u64::try_from(self.duration.as_millis()).unwrap_or(u64::MAX),
        });
        if let (RunEnding::Incomplete(left_out), Some(fields)) = (&self.ending, state.as_object_mut()) {
            fields.insert("noResultCount".to_owned(), json!(left_out.no_result_count));
            fields.insert("missingCount".to_owned(), json!(left_out.missing_count));
            fields.insert("notBuiltCount".to_owned(), json!(left_out.not_built_count));
            fields.insert("notBuiltProjectCount".to_owned(), json!(left_out.not_built_project_count));
        }
        state
    }
}

/// Returns `count` with the word for tests, such as "1 test" and "8 tests".
fn tests_text(count: usize) -> String {
    if count == 1 { "1 test".to_owned() } else { format!("{count} tests") }
}

#[cfg(test)]
#[path = "../tests/unit/ended_run.rs"]
mod tests;
