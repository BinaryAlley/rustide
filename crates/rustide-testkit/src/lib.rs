//! Test support: pinned-or-random overrides and a deterministic, bounded random source for fixtures.

mod deterministic_random;
mod override_value;

pub use deterministic_random::DeterministicRandom;
pub use override_value::Override;
