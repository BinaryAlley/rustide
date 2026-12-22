//! The [`TestReport`] type.

use std::path::PathBuf;

use crate::TestState;

/// What a run says of one test.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestReport {
    /// The project of the test, by the path of its project file.
    pub project_path: PathBuf,
    /// The framework the project was built for.
    pub target_framework: String,
    /// What names the test within its project and framework ([`crate::TestItem::identifier`]).
    pub test_identifier: String,
    /// How the test ended. [`TestState::NotRun`] takes its result away.
    pub state: TestState,
    /// How long the test took, in microseconds.
    pub duration_microseconds: u64,
    /// The message of a failed test, or the reason of a skipped one, as the test framework wrote it.
    pub message: Option<String>,
    /// The stack trace of a failed test, as the test framework wrote it.
    pub stack_trace: Option<String>,
    /// What the test wrote, if anything.
    pub standard_output: Option<String>,
    /// Whether the result is older than the last build of the project, so that it is drawn as outdated (TESTEXP-025).
    pub is_outdated: bool,
}
