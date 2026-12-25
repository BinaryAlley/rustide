//! How session times and durations are written, which differs from place to place as observed.

use crate::{session_time::SessionTime, time_span::TimeSpan};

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
        _ => format!("{} minutes", minutes(milliseconds)),
    };
    let selected = selection.map_or_else(String::new, |stretch| format!(" ({} selected)", selected_length(stretch)));
    format!("Diagnostics session: {length}{selected}")
}

/// Returns what stands beside a line of the ruler at `time`, when the labels are `distance` milliseconds apart (DIAGTOOLS-023).
pub(crate) fn ruler_label(time: SessionTime, distance: f64) -> String {
    // The unit of the last digit that a label needs, in milliseconds.
    let units = [(1_000.0, SECOND), (100.0, 100), (10.0, 10)];
    let unit = units.into_iter().find(|(least, _)| distance >= *least).map_or(1, |(_, unit)| unit);
    let rounded = (time.whole_milliseconds().saturating_add(unit / 2) / unit).saturating_mul(unit);
    let fraction = match unit {
        SECOND => String::new(),
        _ => format!(".{:03}", rounded % SECOND).trim_end_matches('0').trim_end_matches('.').to_owned(),
    };
    if rounded < MINUTE { format!("{}{fraction}s", rounded / SECOND) } else { format!("{}{fraction}min", minutes(rounded)) }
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
    let digits = format!("{:.0}", number.max(0.0));
    let mut text = String::with_capacity(digits.len().saturating_mul(2));
    for (place, digit) in digits.chars().enumerate() {
        if place > 0 && digits.len().saturating_sub(place).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

/// Returns how long `stretch` is, in the unit that fits.
fn selected_length(stretch: TimeSpan) -> String {
    let length = SessionTime::from_milliseconds(stretch.length());
    match length.whole_milliseconds() {
        milliseconds if milliseconds < SECOND => format!("{milliseconds} ms"),
        milliseconds if milliseconds < MINUTE => format!("{:.3} s", seconds(length)),
        milliseconds => format!("{} min", minutes(milliseconds)),
    }
}

/// Returns the whole minutes and seconds of `milliseconds`, such as `1:05`.
fn minutes(milliseconds: u64) -> String {
    format!("{}:{:02}", milliseconds / MINUTE, milliseconds % MINUTE / SECOND)
}

/// Returns how many seconds `time` is after the beginning.
fn seconds(time: SessionTime) -> f64 {
    time.milliseconds() / 1_000.0
}

#[cfg(test)]
#[path = "../tests/unit/time_text.rs"]
mod tests;
