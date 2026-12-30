//! The [`CodeCoverageOptions`] type.

use std::{
    env,
    path::{Path, PathBuf},
};

/// The environment variable that names the folder of the collector, for runs from the source tree.
const COLLECTOR_PATH_VARIABLE: &str = "RUSTIDE_COVERAGE_COLLECTOR_PATH";

/// The folder beside the running program that holds the collector.
const COLLECTOR_FOLDER: &str = "coverlet";

/// The folder in Rustide's own folder in which each run of tests has one.
const RUNS_FOLDER: &str = "code-coverage";

/// Where code coverage finds what it needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeCoverageOptions {
    /// The folder of the collector that comes with Rustide, or `None` when nobody can say where it is.
    pub(crate) collector_folder: Option<PathBuf>,
    /// The folder in which each run of tests has one for its results and for what is to be put back.
    pub(crate) runs_folder: PathBuf,
}

impl CodeCoverageOptions {
    /// Creates options with the collector in `collector_folder` and the runs in `runs_folder`, which is created when it is needed.
    pub const fn new(collector_folder: Option<PathBuf>, runs_folder: PathBuf) -> Self {
        Self { collector_folder, runs_folder }
    }

    /// Returns the options for this process: the collector from `RUSTIDE_COVERAGE_COLLECTOR_PATH`, or else from `coverlet` next to the running program, and the
    /// runs in `state_folder`, Rustide's own folder of the user.
    pub fn from_environment(state_folder: &Path) -> Self {
        let named = env::var_os(COLLECTOR_PATH_VARIABLE).map(PathBuf::from).filter(|path| path.is_absolute());
        let beside = || Some(env::current_exe().ok()?.with_file_name(COLLECTOR_FOLDER));
        Self::new(named.or_else(beside), state_folder.join(RUNS_FOLDER))
    }
}
