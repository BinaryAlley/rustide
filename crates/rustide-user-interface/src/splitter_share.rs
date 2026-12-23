//! The share of a room that a splitter gives to what is before it, as a command takes it and as a state shows it.

use rustide_commands::CommandArguments;

use crate::dock_layout::MINIMUM_SHARE;

/// Returns the argument `share` of a command that moves a splitter, kept between 0.05 and 0.95.
///
/// # Errors
///
/// Returns what is wrong when it is left out or no number.
pub fn share_argument(arguments: &CommandArguments) -> Result<f32, String> {
    let share = arguments.get("share").unwrap_or_default().parse::<f32>().ok().filter(|share| share.is_finite());
    share.map(|share| share.clamp(MINIMUM_SHARE, 1.0 - MINIMUM_SHARE)).ok_or_else(|| "share must be a number between 0.05 and 0.95".to_owned())
}

/// Returns `share` with the fewest digits that still give the same share, so that 0.77 is not 0.7699999809 in a file or a state.
pub fn share_number(share: f32) -> f64 {
    share.to_string().parse().unwrap_or_else(|_| f64::from(share))
}

#[cfg(test)]
#[path = "../tests/unit/splitter_share.rs"]
mod tests;
