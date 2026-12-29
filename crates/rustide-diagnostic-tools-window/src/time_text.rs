//! How session times and durations are written, which differs from place to place as observed.

use rustide_user_interface::{SessionTime, TimeSpan, group_digits, minutes_text};

/// The milliseconds of a second.
const SECOND: u64 = 1_000;

/// The milliseconds of a minute.
const MINUTE: u64 = 60 * SECOND;

/// Returns the line over the ruler, for a session that has come to `now` with `selection` selected (DIAGTOOLS-015).
pub(crate) fn session_text(now: SessionTime, selection: Option<TimeSpan>) -> String {
    let milliseconds = now.whole_milliseconds();
    let length = match milliseconds / SECOND {
        1 => "1 second".to_owned(),
        seconds if milliseconds < MINUTE => format!("{seconds} seconds"),
        _ => format!("{} minutes", minutes_text(milliseconds)),
    };
    let selected = selection.map_or_else(String::new, |stretch| format!(" ({} selected)", selected_length(stretch)));
    format!("Diagnostics session: {length}{selected}")
}

/// Returns `time` as the tab Events writes it (DIAGTOOLS-070).
pub(crate) fn list_time(time: SessionTime) -> String {
    format!("{:.2}s", seconds(time))
}

/// Returns `time` as the box of a graph writes it (DIAGTOOLS-047).
pub(crate) fn exact_time(time: SessionTime) -> String {
    format!("{:.3}s", seconds(time))
}

/// Returns `time` as the box of a bar writes it (DIAGTOOLS-051).
pub(crate) fn long_time(time: SessionTime) -> String {
    format!("{:.2} seconds", seconds(time))
}

/// Returns a duration of `milliseconds` as the tab Events writes it (DIAGTOOLS-070).
pub(crate) fn list_duration(milliseconds: f64) -> String {
    format!("{}ms", grouped(milliseconds))
}

/// Returns a duration of `milliseconds` as the box of a bar writes it (DIAGTOOLS-051).
pub(crate) fn long_duration(milliseconds: f64) -> String {
    format!("{} milliseconds elapsed", grouped(milliseconds))
}

/// Returns `number` rounded to a whole one, with a comma before each three digits.
pub(crate) fn grouped(number: f64) -> String {
    group_digits(&format!("{:.0}", number.max(0.0)))
}

/// Returns how long `stretch` is, in the unit that fits.
fn selected_length(stretch: TimeSpan) -> String {
    let length = SessionTime::from_milliseconds(stretch.length());
    match length.whole_milliseconds() {
        milliseconds if milliseconds < SECOND => format!("{milliseconds} ms"),
        milliseconds if milliseconds < MINUTE => format!("{:.3} s", seconds(length)),
        milliseconds => format!("{} min", minutes_text(milliseconds)),
    }
}

/// Returns how many seconds `time` is after the beginning.
fn seconds(time: SessionTime) -> f64 {
    time.milliseconds() / 1_000.0
}

#[cfg(test)]
#[path = "../tests/unit/time_text.rs"]
mod tests;
