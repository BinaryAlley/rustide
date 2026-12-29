//! Fixtures for this crate's types, for this crate's tests and, through the `fixtures` feature, other crates' tests.

mod copied_document;
mod error_list_entry;
mod fake_dump;
mod fake_host_program;
mod fake_language_host;
mod fake_memory_profiler;
mod fake_solution_load;
mod fake_test_host_program;
#[cfg(test)]
mod heap_with_contents;
mod one_project_load;
mod plain_breakpoints;
mod recovery_folder;
mod sample_clearance;
mod sample_solution_folder;
mod sample_solution_load;
mod solution_file;
mod solution_on_disk;

pub use copied_document::{CopiedDocumentFixture, CopiedDocumentOverrides};
pub use error_list_entry::{ErrorListEntryFixture, ErrorListEntryOverrides};
pub use fake_dump::FakeDump;
pub use fake_host_program::FakeHostProgram;
#[cfg(test)]
pub(crate) use fake_host_program::project_of;
pub use fake_language_host::{FakeHostProcess, FakeLanguageHost};
pub use fake_memory_profiler::FakeMemoryProfiler;
pub use fake_solution_load::FakeSolutionLoad;
pub use fake_test_host_program::FakeTestHostProgram;
#[cfg(test)]
pub(crate) use heap_with_contents::{heap_with_contents, objects_and_links, told_contents};
pub use one_project_load::one_project_load;
pub use plain_breakpoints::plain_breakpoints;
pub use recovery_folder::RecoveryFolder;
pub use sample_clearance::persons_clearance;
pub use sample_solution_folder::SampleSolutionFolder;
pub use sample_solution_load::SampleSolutionLoad;
pub use solution_file::{SolutionFileFixture, SolutionFileOverrides};
pub use solution_on_disk::SolutionOnDisk;
