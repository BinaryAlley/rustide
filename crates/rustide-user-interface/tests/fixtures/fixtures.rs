//! Fixtures for this crate's types, for this crate's tests and, through the `fixtures` feature, other crates' tests.

mod column_drags;
mod fake_change_mark_provider;
mod other_threads;

pub use column_drags::{drag_column_line, drag_heading_before};
pub use fake_change_mark_provider::FakeChangeMarkProvider;
pub use other_threads::expect_other_threads;
