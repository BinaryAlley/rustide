//! The [`LeftOutTests`] type.

/// What a run that its host calls complete left out: tests that were to run and have no result, and tests that could not be run (TESTEXP-036, TESTEXP-128).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct LeftOutTests {
    /// How many tests were to run and got no result. They have failed.
    pub(crate) no_result_count: usize,
    /// How many chosen tests the host did not find again.
    pub(crate) missing_count: usize,
    /// How many tests of the list were not run because their project is not built.
    pub(crate) not_built_count: usize,
    /// How many projects are not built of whose tests the list knows none.
    pub(crate) not_built_project_count: usize,
}

impl LeftOutTests {
    /// Returns whether the run left nothing out.
    pub(crate) fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Returns a sentence for each reason for which tests were not run, in our own words.
    pub(crate) fn reasons(&self) -> Vec<String> {
        let mut reasons = Vec::new();
        match self.missing_count {
            0 => {}
            1 => reasons.push("1 test was not run, because it could not be found any more.".to_owned()),
            count => reasons.push(format!("{count} tests were not run, because they could not be found any more.")),
        }
        match self.not_built_count {
            0 => {}
            1 => reasons.push("1 test was not run, because its project is not built.".to_owned()),
            count => reasons.push(format!("{count} tests were not run, because their project is not built.")),
        }
        match self.not_built_project_count {
            0 => {}
            1 => reasons.push("The tests of 1 project were not run, because it is not built.".to_owned()),
            count => reasons.push(format!("The tests of {count} projects were not run, because they are not built.")),
        }
        reasons
    }

    /// Returns the sentence for a run in which these reasons left no test to run.
    pub(crate) fn nothing_ran_text(&self) -> String {
        match (self.missing_count > 0, self.not_built_count > 0 || self.not_built_project_count > 0) {
            (true, false) => "No tests were run, because the chosen tests could not be found any more.".to_owned(),
            (false, true) => "No tests were run, because their project is not built.".to_owned(),
            (true, true) | (false, false) => format!("No tests were run. {}", self.reasons().join(" ")),
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/left_out_tests.rs"]
mod tests;
