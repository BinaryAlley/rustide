//! Fixtures for this crate's types, for this crate's tests and, through the `fixtures` feature, other crates' tests.

mod completion_list;
mod fake_structure_provider;

pub use completion_list::{CompletionListFixture, CompletionListOverrides};
pub use fake_structure_provider::FakeStructureProvider;
