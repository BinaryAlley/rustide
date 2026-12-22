//! Test doubles for the container engine and samples of what its client prints. No test runs a real engine or its client.

mod fake_engine_program;
mod sample_engine_output;

pub use fake_engine_program::{FakeEngineAnswer, FakeEngineProgram};
pub use sample_engine_output::{container_description, container_id, container_line, history_line, image_description, image_id, image_line, log_line};
