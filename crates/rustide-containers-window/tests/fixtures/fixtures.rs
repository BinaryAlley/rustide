//! Test doubles for the container engine. No test runs a real engine or its client.

mod fake_engine_program;

pub use fake_engine_program::{FakeEngineAnswer, FakeEngineProgram};
