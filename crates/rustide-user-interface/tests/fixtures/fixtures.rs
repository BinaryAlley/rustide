//! Fixtures for this crate's types, for this crate's tests and, through the `fixtures` feature, other crates' tests.

mod fake_change_mark_provider;
mod other_threads;

pub use fake_change_mark_provider::FakeChangeMarkProvider;
pub use other_threads::expect_other_threads;
