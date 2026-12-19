//! Git in Rustide: reads the state of the solution's repository with the installed Git program (ADR 0005) and keeps it up to date.
//!
//! [`RepositoryReader`] is where the rest of the crate meets Git. Everything that shows something about the repository takes it from one
//! [`RepositorySnapshot`], so all parts show the same state (GITBASE-010).

mod changed_file;
mod git_commands;
mod git_message;
mod git_program;
mod git_service;
mod git_service_options;
mod git_version;
mod ongoing_operation;
mod operation_files;
mod repository_path;
mod repository_read;
mod repository_reader;
mod repository_reading;
mod repository_snapshot;
mod repository_state;
mod repository_status;
mod running_program;

#[cfg(any(test, feature = "fixtures"))]
#[path = "../tests/fixtures/fixtures.rs"]
pub mod fixtures;

pub use changed_file::{ChangeKind, ChangeSection, ChangedFile, ConflictKind};
pub use git_message::GitMessage;
pub use git_program::GitProgram;
pub use git_service::GitService;
pub use git_service_options::GitServiceOptions;
pub use git_version::GitVersion;
pub use ongoing_operation::{OngoingOperation, OngoingOperationKind, OperationStep};
pub use repository_path::RepositoryPath;
pub use repository_reader::{RepositoryReader, RunningRead};
pub use repository_reading::RepositoryReading;
pub use repository_snapshot::{CommitCounts, FollowedBranch, RepositorySnapshot};
