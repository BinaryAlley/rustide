//! What stands beside the lines of a ruler for session times (DIAGTOOLS-023).

use crate::session_time::SessionTime;

/// The milliseconds of a second.
const SECOND: u64 = 1_000;

/// The milliseconds of a minute.
const MINUTE: u64 = 60 * SECOND;

/// Returns what stands beside a line of the ruler at `time`, when the labels are `distance` milliseconds apart (DIAGTOOLS-023).
pub fn ruler_label(time: SessionTime, distance: f64) -> String {
    // The unit of the last digit that a label needs, in milliseconds.
    let units = [(1_000.0, SECOND), (100.0, 100), (10.0, 10)];
    let unit = units.into_iter().find(|(least, _)| distance >= *least).map_or(1, |(_, unit)| unit);
    let rounded = (time.whole_milliseconds().saturating_add(unit / 2) / unit).saturating_mul(unit);
    let fraction = match unit {
        SECOND => String::new(),
        _ => format!(".{:03}", rounded % SECOND).trim_end_matches('0').trim_end_matches('.').to_owned(),
    };
    if rounded < MINUTE { format!("{}{fraction}s", rounded / SECOND) } else { format!("{}{fraction}min", minutes_text(rounded)) }
}

/// Returns the whole minutes and seconds of `milliseconds`, such as `1:05`.
pub fn minutes_text(milliseconds: u64) -> String {
    format!("{}:{:02}", milliseconds / MINUTE, milliseconds % MINUTE / SECOND)
}

#[cfg(test)]
#[path = "../tests/unit/ruler_label.rs"]
mod tests;
