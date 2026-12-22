//! Fixtures for this crate's types, for this crate's tests and, through the `fixtures` feature, other crates' tests.

mod fake_debug_adapter;

pub use fake_debug_adapter::{FakeAdapterProcess, FakeDebugAdapter, ReceivedMessage};
