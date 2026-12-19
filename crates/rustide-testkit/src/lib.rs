//! Test support: pinned-or-random overrides and a deterministic, bounded random source for fixtures, and links between folders.

mod deterministic_random;
mod folder_link;
mod override_value;

pub use deterministic_random::DeterministicRandom;
pub use folder_link::link_folder;
pub use override_value::Override;
