//! Fixtures for this crate's types, for this crate's tests and, through the `fixtures` feature, other crates' tests.

mod fake_host_program;
mod fake_language_host;
mod fake_solution_load;
mod sample_solution_load;
mod solution_file;

pub use fake_host_program::FakeHostProgram;
pub use fake_language_host::{FakeHostProcess, FakeLanguageHost};
pub use fake_solution_load::FakeSolutionLoad;
pub use sample_solution_load::SampleSolutionLoad;
pub use solution_file::{SolutionFileFixture, SolutionFileOverrides};
