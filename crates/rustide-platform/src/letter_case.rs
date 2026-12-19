//! Whether the letter case of file names makes a difference.

use crate::path_destination::DISKS_USUALLY_IGNORE_CASE;

/// Returns whether two file names that differ in their letter case only usually name the same file on this operating system: on Windows and macOS. A single
/// disk or folder may be set up the other way, so this is for saying early what will not work, never for deciding whether a file exists.
pub const fn ignores_letter_case() -> bool {
    DISKS_USUALLY_IGNORE_CASE
}

#[cfg(test)]
#[path = "../tests/unit/letter_case.rs"]
mod tests;
