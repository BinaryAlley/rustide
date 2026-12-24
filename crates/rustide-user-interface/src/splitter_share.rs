//! The share of a room that a splitter gives to what is before it, as a command takes it and as a state shows it.

use rustide_commands::CommandArguments;

use crate::dock_layout::MINIMUM_SHARE;

/// Returns the argument `share` of a command that moves a splitter within a window, kept between 0.05 and 0.95.
///
/// # Errors
///
/// Returns what is wrong when it is left out or no number.
pub fn share_argument(arguments: &CommandArguments) -> Result<f32, String> {
    share_argument_from(arguments, MINIMUM_SHARE)
}

/// Returns the argument `share` of a command that moves a splitter, kept so that `least` is left on either side.
///
/// # Errors
///
/// Returns what is wrong when it is left out or no number.
pub(crate) fn share_argument_from(arguments: &CommandArguments, least: f32) -> Result<f32, String> {
    let greatest = 1.0 - least;
    let share = arguments.get("share").unwrap_or_default().parse::<f32>().ok().filter(|share| share.is_finite());
    share.map(|share| share.clamp(least, greatest)).ok_or_else(|| format!("share must be a number between {least} and {greatest}"))
}

/// Returns `share` with the fewest digits that still give the same share, so that 0.77 is not 0.7699999809 in a file or a state.
pub fn share_number(share: f32) -> f64 {
    share.to_string().parse().unwrap_or_else(|_| f64::from(share))
}

#[cfg(test)]
#[path = "../tests/unit/splitter_share.rs"]
mod tests;
