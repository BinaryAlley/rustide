//! The names that a program has chosen: its own, and those of its types and fields (MEMPROF-148).

use std::char::REPLACEMENT_CHARACTER;

use rustide_text::disguises;

/// The most characters of a name.
const MAXIMUM_LENGTH: usize = 4_096;

/// Returns `name`, which a program chose, as it is shown and told: with U+FFFD for each character that would make it look like another one, line breaks among
/// them, and without what is behind the first 4,096 characters.
///
/// A name goes through this once, where it enters the profiler, so that nobody behind that has to think of it.
pub fn shown_program_name(name: &str) -> String {
    name.chars().take(MAXIMUM_LENGTH).map(|character| if disguises(character) { REPLACEMENT_CHARACTER } else { character }).collect()
}

#[cfg(test)]
#[path = "../tests/unit/program_names.rs"]
mod tests;
